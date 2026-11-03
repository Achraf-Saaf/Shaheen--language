// ═══════════════════════════════════════════════════════════════════════
// DX-2.2 / DX-2.3 — Compiler → ToolingDiagnostic adapter (lint channel).
//
// Runs the REAL compiler pipeline on a source string and converts every
// result into the stable `ToolingDiagnostic` contract:
//
//   parser errors     → real positions (byte offset → UTF-16)   → E-SYNTAX …
//   legacy semantic   → STABLE codes from the mature gate
//   arena semantic    → EXACT node spans (byte-based → UTF-16)   → E-UNKNOWN-NAME …
//   arena Ownership   → EXACT node spans (byte-based → UTF-16)   → E-USE-AFTER-MOVE …
//
// Stage order is preserved: parser, semantic, ownership. The LSP layer maps
// these straight onto `lsp_types::Diagnostic` WITHOUT re-deriving columns.
//
// The `code` field is the ONLY thing tooling uses to classify an error; the
// Arabic `message` is for humans. Codes are stable and text-independent.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use crate::ast_arena::get_node_span;
use crate::convert::{convert_program_with_resolver, SourceSpanResolver};
use crate::diagnostic::{error_codes, Diagnostic, DiagnosticCategory, Severity};
use crate::intern::{Arena, InternPool, Span, SpanTable, SymbolId};
use crate::lsp::analysis::{ToolingDiagnostic, ToolingRange};
use crate::lsp::unicode::Utf16Converter;
use crate::ownership_context::OwnershipDiagnostic;
use crate::ownership_pass::OwnershipPass;
use crate::semantic::SemanticAnalyzer;
use crate::semantic_arena::SemanticArena;
use crate::source_manager::{FileId, SourceManager, SourceSpan};

/// Analyze `source` for tooling purposes.
///
/// Never panics and never returns `Err`: the LSP layer always gets a vector it
/// can publish verbatim (empty ⇒ source is valid ⇒ clear stale diagnostics).
pub fn analyze(source: &str, uri: &str) -> Vec<ToolingDiagnostic> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            analyze_inner(&source_owned, &uri_owned)
        }))
        .unwrap_or_default()
    })
}

/// Resolver that turns arena byte spans into 1-based line/byte-column tuples.
struct ManagerResolver<'a> {
    sm: &'a SourceManager,
}

impl SourceSpanResolver for ManagerResolver<'_> {
    fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
        let file = self.sm.get(span.file)?;
        let sl = file.line_col(span.start)?;
        let el = file.line_col(span.end).unwrap_or(sl);
        Some((
            sl.line as usize,
            sl.column as usize,
            el.line as usize,
            el.column as usize,
        ))
    }
}

fn analyze_inner(source: &str, uri: &str) -> Vec<ToolingDiagnostic> {
    let mut sm = SourceManager::new();
    let file_id = FileId::new();
    sm.add_file_with_id(file_id, std::path::PathBuf::from(uri), source.to_string());

    let mut session = crate::compiler_session::CompilerSession::default();
    let mut parser =
        crate::parser::Parser::new(crate::lexer::Lexer::new(source), &mut session, file_id);
    let program = parser.parse_program();

    let converter = Utf16Converter::new(source);
    let mut diags: Vec<ToolingDiagnostic> = Vec::new();

    // ── Stage 1: parser errors (real byte positions) ──────────────────────
    if !parser.errors().is_empty() {
        for (i, msg) in parser.errors().iter().enumerate() {
            let loc = parser
                .error_locations()
                .get(i)
                .copied()
                .unwrap_or((0, 1, 1));
            let (line0, col0) = converter.byte_offset_to_utf16_pos(loc.0);
            let range = ToolingRange::new(line0, col0, line0, col0 + 1);
            diags.push(
                ToolingDiagnostic::error(msg.clone())
                    .with_range(range)
                    .with_code("E-SYNTAX")
                    .with_source(uri.to_string()),
            );
        }
        return diags;
    }

    // ── Stage 2: semantic ─────────────────────────────────────────────────
    // The arena semantic channel is the PRIMARY source: it carries exact
    // byte-accurate positions (converted to UTF-16) and stable codes. The
    // legacy semantic gate only SUPPLEMENTS errors the arena did not report,
    // matched by normalized message so a mis-estimated legacy position never
    // produces a duplicate (or bogus) diagnostic ahead of the exact one.
    let normalized = crate::normalizer::normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let resolver = ManagerResolver { sm: &sm };
    let (arena, root) =
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &resolver);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    // Positioned arena diagnostics, in arena order (exact spans). Multiple
    // arena nodes can share one underlying error (e.g. a type mismatch is
    // reported on the operands), so collapse duplicates per (code, line).
    let mut arena_semantic: Vec<(String, String, ToolingRange)> = Vec::new();
    let mut seen_semantic: Vec<(String, u32)> = Vec::new();
    for d in sema.diagnostics.iter() {
        let node = match d.node {
            Some(n) => n,
            None => continue,
        };
        let sp = spans.get(get_node_span(arena.get(node)));
        if sp.start_line == 0 && sp.start_column == 0 {
            continue;
        }
        let range = byte_span_to_range(sp, &converter);
        let code = arena_code(&d.message);
        if seen_semantic.contains(&(code.clone(), range.start_line)) {
            continue;
        }
        seen_semantic.push((code.clone(), range.start_line));
        arena_semantic.push((code, normalize_message(&d.message), range));
        diags.push(
            ToolingDiagnostic::error(d.message.clone())
                .with_range(range)
                .with_code(arena_code(&d.message))
                .with_source(uri.to_string()),
        );
    }

    // Legacy supplements: only errors the arena channel did not report.
    // Match by normalized message OR by (code, line): the two channels often
    // word the same error differently (e.g. arena: `العملية '+' تتطلب…`,
    // legacy: `تضارب في الأنواع…`), so neither signal alone is reliable.
    for d in analyzer.diagnostics().diagnostics() {
        if d.category == DiagnosticCategory::Ownership || d.severity != Severity::Error {
            continue;
        }
        let key = normalize_message(&d.message);
        let code = stable_semantic_code(d);
        let legacy_line0 = d
            .primary_span
            .map(|s| s.start.line.saturating_sub(1) as u32)
            .unwrap_or(0);
        let matched = arena_semantic
            .iter()
            .position(|(c, k, r)| *k == key || (*c == code && r.start_line == legacy_line0));
        if let Some(pos) = matched {
            arena_semantic.remove(pos);
            continue;
        }
        if let Some(range) = legacy_span_range(d, &converter) {
            diags.push(legacy_diag_to_tooling(d, uri, range));
        }
    }

    // ── Stage 3: OwnershipPass (certified channel, exact spans) ───────────
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    // AO-OWNERSHIP-SIGNATURE-AXIS-01: the same call axis the CLI uses.
    pass.set_ownership_signatures(sema.ownership_signatures.clone());
    pass.set_spans(spans.clone());

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        sym_strs.insert(sym, pool.get(sym).to_string());
    }
    pass.run(&arena, root, sym_strs.clone());

    for od in pass.diagnostics() {
        if let Some(td) = ownership_diag_to_tooling(od, &arena, &spans, &sym_strs, uri, &converter)
        {
            diags.push(td);
        }
    }

    // Preserve source order (top-to-bottom) for the LSP channel.
    diags.sort_by_key(|d| (d.range.start_line, d.range.start_character));

    diags
}

// ── Semantic stage helpers ───────────────────────────────────────────────

/// Canonical key used to dedupe the legacy semantic gate against the arena
/// channel. Ignores word order, punctuation and the Arabic definite article,
/// so `المتغير 'abc' غير معرّف` and `متغير غير معرّف: abc` collapse to the
/// same key even though the legacy gate cannot compute exact positions.
fn normalize_message(msg: &str) -> String {
    let mut s: String = msg.chars().filter(|c| c.is_alphanumeric()).collect();
    s = s.to_lowercase();
    if let Some(rest) = s.strip_prefix("ال") {
        s = rest.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    chars.sort_unstable();
    chars.into_iter().collect()
}

fn legacy_diag_to_tooling(d: &Diagnostic, uri: &str, range: ToolingRange) -> ToolingDiagnostic {
    ToolingDiagnostic::error(d.message.clone())
        .with_range(range)
        .with_code(stable_semantic_code(d))
        .with_source(uri.to_string())
}

fn legacy_span_range(d: &Diagnostic, conv: &Utf16Converter) -> Option<ToolingRange> {
    let span = d.primary_span?;
    let s_line0 = span.start.line.saturating_sub(1) as u32;
    let s_char = conv.char_col_to_utf16(span.start.line as u32, span.start.column as u32);
    let e_line = if span.end.line == 0 {
        span.start.line
    } else {
        span.end.line
    };
    let e_col = if span.end.column == 0 {
        span.start.column
    } else {
        span.end.column
    };
    let e_line0 = e_line.saturating_sub(1) as u32;
    let e_char = conv.char_col_to_utf16(e_line as u32, e_col as u32);
    let (el0, ec0) = normalize_end(s_line0, s_char, e_line0, e_char);
    Some(ToolingRange::new(s_line0, s_char, el0, ec0))
}

/// Exact tooling range of an arena byte span (1-based line / byte columns).
fn byte_span_to_range(sp: &Span, conv: &Utf16Converter) -> ToolingRange {
    if sp.start_line == 0 && sp.start_column == 0 {
        return ToolingRange::new(0, 0, 0, 1);
    }
    let s_line0 = sp.start_line.saturating_sub(1) as u32;
    let s_char = conv.byte_col_to_utf16(sp.start_line as u32, sp.start_column as u32);
    let e_line = if sp.end_line == 0 {
        sp.start_line
    } else {
        sp.end_line
    };
    let e_col = if sp.end_column == 0 {
        sp.start_column + 1
    } else {
        sp.end_column
    };
    let e_line0 = e_line.saturating_sub(1) as u32;
    let e_char = conv.byte_col_to_utf16(e_line as u32, e_col as u32);
    let (el0, ec0) = normalize_end(s_line0, s_char, e_line0, e_char);
    ToolingRange::new(s_line0, s_char, el0, ec0)
}

fn normalize_end(sl0: u32, sc0: u32, el0: u32, ec0: u32) -> (u32, u32) {
    if el0 < sl0 || (el0 == sl0 && ec0 <= sc0) {
        (sl0, sc0 + 1)
    } else {
        (el0, ec0)
    }
}

fn stable_semantic_code(d: &Diagnostic) -> String {
    if d.code == error_codes::SEM_UNDEFINED_VARIABLE {
        return "E-UNKNOWN-NAME".into();
    }
    if d.code == error_codes::SEM_TYPE_MISMATCH
        || d.code == error_codes::SEM_INVALID_OPERATION
        || d.code == error_codes::SEM_INVALID_ARGUMENT
    {
        return "E-TYPE".into();
    }
    if d.code == error_codes::SEM_RETURN_OUTSIDE_FUNCTION {
        return "E-INVALID-RETURN".into();
    }
    match d.code.category {
        DiagnosticCategory::Parser => "E-SYNTAX".into(),
        DiagnosticCategory::Ownership => "E-OWNERSHIP".into(),
        _ => "E-SEMANTIC".into(),
    }
}

/// Stable code for an arena message (the compiler classifying its own bounded
/// message set — never the IDE parsing Arabic).
fn arena_code(message: &str) -> String {
    if message.contains("غير معرّف") {
        return "E-UNKNOWN-NAME".into();
    }
    if message.contains("تتطلب")
        || message.contains("لا يتطابق")
        || message.contains("أنواع")
        || message.contains("غير صالحة")
        || message.contains("غير صالح")
    {
        return "E-TYPE".into();
    }
    if message.contains("اقتراض") || message.contains("استعارة") {
        return "E-BORROW-CONFLICT".into();
    }
    if message.contains("نقل") || message.contains("ملكية") {
        return "E-OWNERSHIP".into();
    }
    "E-SEMANTIC".into()
}

// ── Arena ownership diagnostics ──────────────────────────────────────────

fn ownership_diag_to_tooling(
    od: &OwnershipDiagnostic,
    arena: &Arena<crate::ast_arena::Node>,
    spans: &SpanTable,
    sym_strs: &HashMap<SymbolId, String>,
    uri: &str,
    conv: &Utf16Converter,
) -> Option<ToolingDiagnostic> {
    let (code, message) = classify_ownership(&od.message, sym_strs);
    let range = match od.node {
        Some(node) => byte_span_to_range(spans.get(get_node_span(arena.get(node))), conv),
        None => ToolingRange::new(0, 0, 0, 1),
    };
    Some(
        ToolingDiagnostic::error(message)
            .with_range(range)
            .with_code(code)
            .with_source(uri.to_string()),
    )
}

fn classify_ownership(message: &str, sym_strs: &HashMap<SymbolId, String>) -> (String, String) {
    let code = ownership_code(message);
    let var = extract_ownership_variable(message, sym_strs);
    let clean = match code {
        "E-USE-AFTER-MOVE" => {
            format!(
                "لا يمكن استخدام المتغير «{v}» بعد نقله (استخدام بعد النقل).",
                v = var
            )
        }
        "E-USE-AFTER-PARTIAL-MOVE" => {
            format!("استخدام المتغير «{v}» بعد نقل جزء منه (نقل جزئي).", v = var)
        }
        "E-BORROW-CONFLICT" => format!(
            "تعارض في الاقتراض على المتغير «{v}»: لا يمكن اقتراضه أو تعديله في نفس الوقت.",
            v = var
        ),
        "E-DANGLING-REFERENCE" => format!(
            "مرجع معلّق يتعلق بالمتغير «{v}»: يشير إلى قيمة لم تعد موجودة.",
            v = var
        ),
        "E-UNKNOWN-NAME" => format!("المتغير «{v}» غير معرّف في هذا النطاق.", v = var),
        _ => format!("خطأ ملكية يتعلق بالمتغير «{v}».", v = var),
    };
    (code.to_string(), clean)
}

/// Classify an ownership diagnostic from its message. The message is produced
/// by `ownership_context` as `<Arabic prefix>: <VariantName> { ... }`, so we
/// match the variant name embedded anywhere in the message.
fn ownership_code(message: &str) -> &'static str {
    const BORROW_CONFLICTS: &[&str] = &[
        "BorrowConflict",
        "MutBorrowWhileSharedBorrow",
        "SharedBorrowWhileMutBorrow",
        "MutateWhileBorrowed",
        "UseWhileBorrowed",
        "MoveWhileBorrowed",
        "DropWhileBorrowed",
        "CannotMutateWhileBorrowed",
        "UseOfMovedValue",
    ];
    if message.contains("UseAfterMove") {
        "E-USE-AFTER-MOVE"
    } else if message.contains("UseAfterPartialMove") {
        "E-USE-AFTER-PARTIAL-MOVE"
    } else if BORROW_CONFLICTS.iter().any(|v| message.contains(v)) {
        "E-BORROW-CONFLICT"
    } else if message.contains("DanglingReference")
        || message.contains("ReturnReferenceToLocal")
        || message.contains("UseOfDanglingReference")
    {
        "E-DANGLING-REFERENCE"
    } else if message.contains("UseOfUndeclaredVariable") {
        "E-UNKNOWN-NAME"
    } else {
        "E-OWNERSHIP"
    }
}

/// Pull the variable name out of a Debug repr like
/// `MutateWhileBorrowed { variable: "س", ... }` (raw name) or
/// `UseAfterMove { variable: SymbolId(3), ... }` (id into `sym_strs`).
fn extract_ownership_variable(message: &str, sym_strs: &HashMap<SymbolId, String>) -> String {
    let marker = "variable: ";
    if let Some(rel) = message.find(marker) {
        let rest = &message[rel + marker.len()..];
        if rest.starts_with('"') {
            let close = rest[1..].find('"');
            if let Some(end) = close {
                return rest[1..1 + end].to_string();
            }
        }
    }
    extract_symbol_name(message)
        .and_then(|n| sym_strs.get(&SymbolId(n)).cloned())
        .unwrap_or_else(|| "غير محدد".to_string())
}

/// Pull a symbol id out of a Debug repr like
/// `UseAfterMove { variable: SymbolId(3), ... }`.
fn extract_symbol_name(message: &str) -> Option<usize> {
    let marker = "SymbolId(";
    let mut start = 0;
    while let Some(rel) = message[start..].find(marker) {
        let idx = start + rel;
        let rest = &message[idx + marker.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return digits.parse::<usize>().ok();
        }
        start = idx + marker.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DX-2 regression: one invalid binary expression must yield exactly one
    /// diagnostic, owned by the arena channel, carrying its exact UTF-16 span.
    ///
    /// Before the fix the arena message (`العملية '+' غير صالحة …`) fell back to
    /// `E-SEMANTIC`; the legacy channel then added a second `E-TYPE` with the
    /// bogus fallback range `0..1`. Two codes for one expression is the defect
    /// `tests/dx2_lsp_gates.rs::type_mismatch_code` caught.
    #[test]
    fn one_type_mismatch_yields_one_diagnostic_at_the_expression() {
        let diags = analyze("متغير س = 5 + \"مرحبا\"", "file:///test.sh");
        let seen: Vec<(&Option<String>, &String)> =
            diags.iter().map(|d| (&d.code, &d.message)).collect();
        assert_eq!(diags.len(), 1, "expected one diagnostic, got {seen:?}");

        let d = &diags[0];
        assert_eq!(d.code.as_deref(), Some("E-TYPE"));
        assert_eq!(d.range.start_line, 0);
        assert_eq!(
            d.range.start_character, 10,
            "the span must start at `5`, not at the file start"
        );
        assert_eq!(
            d.range.end_character, 21,
            "the span must cover `5 + \"مرحبا\"`"
        );
    }
}
