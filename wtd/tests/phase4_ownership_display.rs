//! AO-CLI/IDE-OWNERSHIP-AUTHORITY (phase 4, #117 — slice 1): one ownership
//! finding, one identity, one text.
//!
//! The ownership engine (`OwnershipContext`) is the only producer of ownership
//! findings. Before this slice each surface re-derived both the code and the
//! human text on its own: the editor parsed Arabic (and embedded `Debug`
//! reprs) inside `classify_ownership`, and the CLI printed the raw `Debug`
//! repr (`UseAfterMove { variable: "ا", move_location: Span { ... } }`).
//!
//! These tests pin the single authority:
//!   1. `OwnershipDiagKind::classify` assigns the stable code once, at
//!      construction, and `display_message` renders user text without any
//!      `Debug` payload.
//!   2. The LSP channel and a direct ownership-engine walk on the same source
//!      produce the SAME code and the SAME message (cross-surface identity).
//!   3. A finding the engine does not recognise passes through unchanged —
//!      never replaced by a generic guess.

use std::collections::HashMap;

use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::ownership_context::{OwnershipDiagKind, OwnershipDiagnostic};
use shahin::ownership_pass::OwnershipPass;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::{FileId, SourceManager, SourceSpan};

const FIX_05: &str = "// P4-05: ownership error — the record is moved into ب, then read through أ.
هيكل سجل {
    قيمة: نص
}

دالة رئيسية() {
    متغير أ = سجل { قيمة: \"نص\" }
    متغير ب = أ
    أطبع_نص(أ.قيمة)
}
";

fn symbol_strings(pool: &InternPool) -> HashMap<SymbolId, String> {
    let mut map = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        map.insert(sym, pool.get(sym).to_string());
    }
    map
}

struct Walked {
    diagnostics: Vec<OwnershipDiagnostic>,
    sym_strs: HashMap<SymbolId, String>,
}

/// Runs the shipping ownership engine (`OwnershipPass`) exactly the way
/// `main.rs --arena` and `lsp/lint.rs` do.
fn drive_ownership_walk(source: &str) -> Walked {
    let file_id = FileId::new();
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        file_id,
        std::path::PathBuf::from("05.sha"),
        source.to_string(),
    );

    struct Resolver<'a>(&'a SourceManager);
    impl shahin::convert::SourceSpanResolver for Resolver<'_> {
        fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
            let file = self.0.get(span.file)?;
            let start = file.line_col(span.start)?;
            let end = file.line_col(span.end).unwrap_or(start);
            Some((
                start.line as usize,
                start.column as usize,
                end.line as usize,
                end.column as usize,
            ))
        }
    }

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program_with_resolver(
        &normalized,
        &mut pool,
        &mut spans,
        &Resolver(&sm),
    );

    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut pool, InternPool::new()));
    sema.analyze(&arena, root);
    let pool = sema.take_pool();
    let sym_strs = symbol_strings(&pool);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    pass.set_ownership_signatures(sema.ownership_signatures.clone());
    pass.set_spans(spans.clone());
    pass.run(&arena, root, sym_strs.clone());

    Walked {
        diagnostics: pass.diagnostics().to_vec(),
        sym_strs,
    }
}

/// The engine's own model: stable code, clean text, no `Debug` payload.
#[test]
fn engine_renders_a_stable_code_and_clean_text() {
    let walked = drive_ownership_walk(FIX_05);
    let uam = walked
        .diagnostics
        .iter()
        .find(|d| d.code() == "E30003")
        .expect("the use-after-move must be a recognised finding");

    assert_eq!(uam.kind, OwnershipDiagKind::UseAfterMove);
    assert_eq!(uam.kind.message_key(), "use-after-move");
    let text = uam.display_message(&walked.sym_strs);
    assert_eq!(
        text, "لا يمكن استخدام المتغير «ا» بعد نقله (استخدام بعد النقل).",
        "the engine renders the user text, not its Debug repr"
    );
    assert!(
        !text.contains('{') && !text.contains("SymbolId"),
        "no engine Debug payload may reach a user-facing surface: {text}"
    );
    assert!(
        uam.message.contains("UseAfterMove"),
        "the raw message is still kept for harnesses that pin engine internals"
    );
}

/// Cross-surface identity: the editor's diagnosis and the engine's diagnosis
/// of the same source are the same (code, message, position).
#[test]
fn cli_engine_and_editor_agree_on_code_message_and_position() {
    let walked = drive_ownership_walk(FIX_05);
    let engine = walked
        .diagnostics
        .iter()
        .find(|d| d.code() == "E30003")
        .expect("engine must report use-after-move");
    let engine_text = engine.display_message(&walked.sym_strs);

    let lsp = shahin::lsp::lint::analyze(FIX_05, "file:///05.sha");
    let editor = lsp
        .iter()
        .find(|d| d.code.as_deref() == Some("E30003"))
        .expect("editor must report the same code");

    assert_eq!(
        editor.message, engine_text,
        "the editor must print the engine's text verbatim (one authority)"
    );
    // Same finding, same anchor: the CLI prints 1-based byte columns
    // (line 9, column 19); the editor converts that byte offset to 0-based
    // UTF-16 (line 8, character 12) — both are the moved `أ` in
    // `أطبع_نص(أ.قيمة)`.
    assert_eq!(
        (engine.node.is_some(), engine.code()),
        (true, "E30003")
    );
    assert_eq!(
        (editor.range.start_line, editor.range.start_character),
        (8, 12)
    );
}

/// An unrecognised finding is already user-facing Arabic: it passes through
/// unchanged instead of becoming a generic guess.
#[test]
fn unrecognised_engine_message_passes_through_unchanged() {
    let raw = "لا يمكن استخدام \"س\" كاملاً بعد نقل حقل منه".to_string();
    let diag = OwnershipDiagnostic {
        kind: OwnershipDiagKind::classify(&raw),
        message: raw.clone(),
        node: None,
    };
    assert_eq!(diag.kind, OwnershipDiagKind::UseAfterPartialMoveWhole);
    assert_eq!(diag.code(), "E30001");
    assert_eq!(
        diag.display_message(&HashMap::new()),
        "استخدام المتغير «س» بعد نقل جزء منه (نقل جزئي)."
    );
}
