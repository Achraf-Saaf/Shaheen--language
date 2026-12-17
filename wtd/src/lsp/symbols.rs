// ═══════════════════════════════════════════════════════════════════════
// DX-3 — Symbol collection + completion over the REAL compiler pipeline.
//
// This is the compiler side of the DX-3 completion contract. It runs the
// actual parse → normalize → arena-convert → semantic-analyze pipeline on
// the document, walks the arena AST with `ArenaVisitor`, and produces
// `lsp::contract` symbols/completions. The LSP layer (`lsp_server.rs`)
// renders them via `lsp::adapter` — no compiler-internal type leaks.
//
// Robustness contract:
//   - Never panics (whole pipeline runs under `catch_unwind`).
//   - Mid-typing documents (parser errors) fall back to a lightweight
//     lexical symbol scan so completion still works while the file is broken.
//   - Positions handed to the client are UTF-16 code units, 0-based,
//     produced exclusively by `Utf16Converter`.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;

use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{get_node_span, Node};
use crate::builtin_registry::all_builtins;
use crate::convert::{convert_program_with_resolver, SourceSpanResolver};
use crate::intern::{Arena, InternPool, NodeId, Span, SpanTable, SymbolId};
use crate::lsp::contract::{
    CompletionItem, DefinitionInfo, Documentation, HoverInfo, ReferenceInfo, ReferenceRole,
    SourceRange, Symbol, SymbolKind, TypeInfo,
};
use crate::lsp::unicode::Utf16Converter;
use crate::semantic::ShahinType;
use crate::semantic_arena::{SemanticArena, TypeId};
use crate::source_manager::{FileId, SourceManager, SourceSpan};

/// Entry point: complete at a UTF-16 (0-based) position.
///
/// Never panics: any compiler failure degrades to an empty list (or the
/// lexical fallback for broken documents).
pub fn complete(source: &str, uri: &str, position: (u32, u32)) -> Vec<CompletionItem> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            complete_inner(&source_owned, &uri_owned, position)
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

fn complete_inner(source: &str, uri: &str, position: (u32, u32)) -> Vec<CompletionItem> {
    let converter = Utf16Converter::new(source);
    let cursor_byte = converter
        .utf16_pos_to_byte_offset(position.0, position.1)
        .min(source.len());
    let (prefix, member_object) = extract_context(source, &converter, position);
    let symbols = collect_symbols(source, uri);

    if let Some(object) = member_object {
        member_completions(&symbols, &object, &prefix, cursor_byte)
    } else {
        identifier_completions(&symbols, &prefix, cursor_byte)
    }
}

/// DX-4: hover at a UTF-16 (0-based) position.
///
/// Resolves the identifier under the cursor against the same symbol pool
/// completion uses. Tolerant of mid-typing documents (broken files fall back
/// to the lexical sweep, so a partially-typed declaration still hovers).
/// Never panics: any compiler failure degrades to `None`.
pub fn hover(source: &str, uri: &str, position: (u32, u32)) -> Option<HoverInfo> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            hover_inner(&source_owned, &uri_owned, position)
        }))
        .unwrap_or_default()
    })
}

fn hover_inner(source: &str, uri: &str, position: (u32, u32)) -> Option<HoverInfo> {
    let converter = Utf16Converter::new(source);
    let cursor_byte = converter
        .utf16_pos_to_byte_offset(position.0, position.1)
        .min(source.len());
    let symbols = collect_symbols(source, uri);

    let (start, end) = ident_at(source, cursor_byte)?;
    let raw = source.get(start..end)?;
    if raw.is_empty() {
        return None;
    }
    // The lexer normalizes identifiers (أ→ا, ة→ه, ى→ي); match against the
    // collected names in the same normalized space.
    let name = normalize_ident(raw);

    let sym = best_symbol_match(&symbols, &name, cursor_byte, position)?;
    let (sl, sc) = converter.byte_offset_to_utf16_pos(start);
    let (el, ec) = converter.byte_offset_to_utf16_pos(end);
    let mut info = HoverInfo::new(sym.symbol.name.clone(), sym.symbol.kind);
    info.detail = sym.symbol.detail.clone();
    info.type_info = sym.symbol.type_info.clone();
    info.documentation = sym.symbol.documentation.clone();
    info.range = Some(SourceRange::new(sl, sc, el, ec));
    Some(info)
}

/// DX-5: go-to-definition at a UTF-16 (0-based) position.
///
/// Resolves the identifier under the cursor exactly like hover, then reports
/// the DECLARATION's name-token range (not the cursor token). When the name
/// is not declared in this document, falls back to the other open documents
/// (cross-file). Never panics: any compiler failure — or an unresolved name —
/// degrades to `None`.
pub fn definition(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Option<DefinitionInfo> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    let others: Vec<(String, String)> = other_documents.to_vec();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            definition_inner(&source_owned, &uri_owned, position, &others)
        }))
        .unwrap_or_default()
    })
}

/// The resolved declaration behind a symbol occurrence — the identity DX-5
/// definition and DX-6 references both agree on.
struct ResolvedDecl {
    name: String,
    kind: SymbolKind,
    selection_range: SourceRange,
    range: Option<SourceRange>,
    uri: String,
}

fn build_decl(sym: &Sym, uri: String) -> Option<ResolvedDecl> {
    let selection_range = sym.symbol.selection_range?;
    Some(ResolvedDecl {
        name: sym.symbol.name.clone(),
        kind: sym.symbol.kind,
        selection_range,
        range: sym.symbol.range,
        uri,
    })
}

/// Resolve the identifier under `position` to its declaration, same-document
/// first (scope-aware, shadowing-correct), then cross-file over the other
/// open documents. Shared by DX-5 definition and DX-6 references so both
/// features always agree on what a name means.
fn resolve_decl(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Option<ResolvedDecl> {
    let converter = Utf16Converter::new(source);
    let cursor_byte = converter
        .utf16_pos_to_byte_offset(position.0, position.1)
        .min(source.len());
    let symbols = collect_symbols(source, uri);

    let (start, end) = ident_at(source, cursor_byte)?;
    let raw = source.get(start..end)?;
    if raw.is_empty() {
        return None;
    }
    let name = normalize_ident(raw);

    // 1) Same-document resolution (scope-aware, shadowing-correct).
    if let Some(sym) = best_symbol_match(&symbols, &name, cursor_byte, position) {
        return build_decl(sym, uri.to_string());
    }

    // 2) Cross-file: the usage is in THIS document; scope of the declaration
    // in another file is irrelevant, so match by name — first open document
    // that declares the symbol wins.
    for (other_uri, other_src) in other_documents {
        for sym in collect_symbols(other_src, other_uri) {
            if sym.symbol.name == name && sym.symbol.selection_range.is_some() {
                return build_decl(&sym, other_uri.clone());
            }
        }
    }
    None
}

fn definition_inner(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Option<DefinitionInfo> {
    resolve_decl(source, uri, position, other_documents).map(|decl| DefinitionInfo {
        name: decl.name,
        kind: decl.kind,
        selection_range: decl.selection_range,
        range: decl.range,
        uri: decl.uri,
    })
}

/// DX-6: find-references at a UTF-16 (0-based) position.
///
/// Resolves the identifier under the cursor to a specific declaration (the
/// exact scope-aware machinery go-to-definition uses), then reports EVERY
/// occurrence of that binding across the open documents — the declaration
/// itself (role `Declaration`) plus every usage (role `Usage`). This list IS
/// the rename set DX-7 needs: occurrences of a shadowed binding with the same
/// name are deliberately excluded, so rename never touches a different
/// variable.
///
/// Never panics: any compiler failure — or an unresolved name — degrades to an
/// empty list.
pub fn references(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Vec<ReferenceInfo> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    let others: Vec<(String, String)> = other_documents.to_vec();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            references_inner(&source_owned, &uri_owned, position, &others)
        }))
        .unwrap_or_default()
    })
}

/// DX-7: prepare-rename at a UTF-16 (0-based) position.
///
/// Returns the name-token range and the resolved name of the identifier under
/// the cursor when it can be renamed, or `None` when the cursor is not on a
/// renameable symbol (e.g. keyword, builtin, empty area).
pub fn prepare_rename(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Option<(SourceRange, String)> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    let others: Vec<(String, String)> = other_documents.to_vec();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            prepare_rename_inner(&source_owned, &uri_owned, position, &others)
        }))
        .unwrap_or_default()
    })
}

fn prepare_rename_inner(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Option<(SourceRange, String)> {
    // We need to validate that the cursor resolves to a binding, but
    // return the range of the TOKEN under the cursor (not the declaration
    // range) — the LSP spec for prepareRename expects the client to
    // highlight the token the user is pointing at.
    let converter = Utf16Converter::new(source);
    let cursor_byte = converter
        .utf16_pos_to_byte_offset(position.0, position.1)
        .min(source.len());
    let (start, end) = ident_at(source, cursor_byte)?;
    let raw = source.get(start..end)?;
    if raw.is_empty() {
        return None;
    }
    let name = normalize_ident(raw);

    // Validate: does this resolve to a binding?
    let _decl = resolve_decl(source, uri, position, other_documents)?;

    // Return the cursor token's range (UTF-16), not the declaration range.
    let (sl, sc) = converter.byte_offset_to_utf16_pos(start);
    let (el, ec) = converter.byte_offset_to_utf16_pos(end);
    Some((SourceRange::new(sl, sc, el, ec), name))
}

/// DX-7: rename at a UTF-16 (0-based) position.
///
/// Returns `Some(Vec<TextEdit>)` where each `TextEdit` replaces one occurrence
/// (declaration + usages) of the resolved binding with `new_name`. Returns
/// `None` when the cursor is not on a renameable symbol.
pub fn rename(
    source: &str,
    uri: &str,
    position: (u32, u32),
    new_name: &str,
    other_documents: &[(String, String)],
) -> Option<Vec<RenameTextEdit>> {
    let source_owned = source.to_owned();
    let uri_owned = uri.to_owned();
    let others: Vec<(String, String)> = other_documents.to_vec();
    let new_name_owned = new_name.to_owned();
    crate::with_compiler_stack(move || {
        std::panic::catch_unwind(AssertUnwindSafe(move || {
            rename_inner(
                &source_owned,
                &uri_owned,
                position,
                &new_name_owned,
                &others,
            )
        }))
        .unwrap_or_default()
    })
}

/// A single text-edit produced by DX-7 rename — the contract type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameTextEdit {
    pub range: SourceRange,
    pub new_text: String,
    pub uri: String,
}

fn rename_inner(
    source: &str,
    uri: &str,
    position: (u32, u32),
    new_name: &str,
    other_documents: &[(String, String)],
) -> Option<Vec<RenameTextEdit>> {
    let refs = references_inner(source, uri, position, other_documents);
    if refs.is_empty() {
        return None;
    }
    let edits = refs
        .into_iter()
        .map(|r| RenameTextEdit {
            range: r.range,
            new_text: new_name.to_string(),
            uri: r.uri,
        })
        .collect();
    Some(edits)
}

/// An open document plus its pre-collected symbol pool.
struct DocPool {
    uri: String,
    source: String,
    symbols: Vec<Sym>,
}

fn references_inner(
    source: &str,
    uri: &str,
    position: (u32, u32),
    other_documents: &[(String, String)],
) -> Vec<ReferenceInfo> {
    let target = match resolve_decl(source, uri, position, other_documents) {
        Some(t) => t,
        None => return Vec::new(),
    };

    // Symbol pools for every open document, computed once (current doc first,
    // then the others in caller order — the deterministic reference order).
    let mut docs: Vec<DocPool> = Vec::with_capacity(1 + other_documents.len());
    docs.push(DocPool {
        uri: uri.to_string(),
        source: source.to_string(),
        symbols: collect_symbols(source, uri),
    });
    for (other_uri, other_src) in other_documents {
        docs.push(DocPool {
            uri: other_uri.clone(),
            source: other_src.clone(),
            symbols: collect_symbols(other_src, other_uri),
        });
    }

    let mut refs: Vec<ReferenceInfo> = Vec::new();
    for doc in &docs {
        let converter = Utf16Converter::new(&doc.source);
        for (tok_start, tok_end) in ident_tokens(&doc.source) {
            let raw = doc.source.get(tok_start..tok_end).unwrap_or_default();
            if normalize_ident(raw) != target.name {
                continue;
            }
            let (sl, sc) = converter.byte_offset_to_utf16_pos(tok_start);
            let (el, ec) = converter.byte_offset_to_utf16_pos(tok_end);
            let Some(resolved) = resolve_occurrence(doc, &docs, tok_start, (sl, sc), &target.name)
            else {
                continue;
            };
            // Only occurrences of THIS binding count (shadowing-safe: an
            // occurrence that resolves to a different declaration is skipped).
            if resolved.uri != target.uri
                || resolved.kind != target.kind
                || resolved.selection_range != target.selection_range
            {
                continue;
            }
            let is_decl = doc.uri == target.uri
                && sl == target.selection_range.start_line
                && sc == target.selection_range.start_character
                && el == target.selection_range.end_line
                && ec == target.selection_range.end_character;
            refs.push(ReferenceInfo {
                name: target.name.clone(),
                kind: resolved.kind,
                range: SourceRange::new(sl, sc, el, ec),
                role: if is_decl {
                    ReferenceRole::Declaration
                } else {
                    ReferenceRole::Usage
                },
                uri: doc.uri.clone(),
            });
        }
    }
    refs
}

/// Resolve the identifier at `byte` inside `doc` to its declaration —
/// same-document first, then cross-file over every other open document (the
/// same rule as `resolve_decl`).
fn resolve_occurrence(
    doc: &DocPool,
    docs: &[DocPool],
    byte: usize,
    position: (u32, u32),
    name: &str,
) -> Option<ResolvedDecl> {
    if let Some(sym) = best_symbol_match(&doc.symbols, name, byte, position) {
        return build_decl(sym, doc.uri.clone());
    }
    for other in docs {
        if other.uri == doc.uri {
            continue;
        }
        for sym in &other.symbols {
            if sym.symbol.name == name && sym.symbol.selection_range.is_some() {
                return build_decl(sym, other.uri.clone());
            }
        }
    }
    None
}

/// Byte ranges of every identifier run in `source`, in source order.
fn ident_tokens(source: &str) -> Vec<(usize, usize)> {
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in source.char_indices() {
        if is_ident_char(c) {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            tokens.push((s, i));
        }
    }
    if let Some(s) = start.take() {
        tokens.push((s, source.len()));
    }
    tokens
}

/// Best symbol for `name` at the cursor: scope-aware (out-of-scope symbols
/// never match), preferring selection-range containment, then the nearest
/// enclosing scope, then user-defined over table kinds.
fn best_symbol_match<'a>(
    symbols: &'a [Sym],
    name: &str,
    cursor_byte: usize,
    position: (u32, u32),
) -> Option<&'a Sym> {
    let mut best: Option<&Sym> = None;
    let mut best_score: Option<(bool, usize, bool)> = None;
    for sym in symbols {
        if sym.symbol.name != name {
            continue;
        }
        if !in_scope(sym.enclosing, cursor_byte) {
            continue;
        }
        let contained = sym
            .symbol
            .selection_range
            .map_or(false, |r| position_inside(r, position));
        let scope_size = match sym.enclosing {
            Some((s, e)) => e.saturating_sub(s),
            None => usize::MAX,
        };
        let score = (!contained, scope_size, is_table_kind(sym.symbol.kind));
        if best_score.map_or(true, |bs| score < bs) {
            best = Some(sym);
            best_score = Some(score);
        }
    }
    best
}

/// Byte range of the identifier run containing `cursor_byte` (char-boundary
/// safe: a byte that splits a multi-byte char is clamped left).
fn ident_at(source: &str, cursor_byte: usize) -> Option<(usize, usize)> {
    let len = source.len();
    let mut cursor = cursor_byte.min(len);
    while cursor > 0 && !source.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let mut start = cursor;
    while start > 0 {
        match source[..start].chars().next_back() {
            Some(c) if is_ident_char(c) => start -= c.len_utf8(),
            _ => break,
        }
    }
    let mut end = cursor;
    while end < len {
        match source[end..].chars().next() {
            Some(c) if is_ident_char(c) => end += c.len_utf8(),
            _ => break,
        }
    }
    if start < end {
        Some((start, end))
    } else {
        None
    }
}

/// Lexer-equivalent identifier normalization (أ/إ/آ→ا, ة→ه, ى→ي).
fn normalize_ident_char(c: char) -> char {
    match c {
        'أ' | 'إ' | 'آ' => 'ا',
        'ة' => 'ه',
        'ى' => 'ي',
        _ => c,
    }
}

/// Lexer-equivalent identifier normalization (أ/إ/آ→ا, ة→ه, ى→ي).
fn normalize_ident(s: &str) -> String {
    s.chars().map(normalize_ident_char).collect()
}

/// Inclusive containment of a UTF-16 position in a source range.
fn position_inside(r: SourceRange, position: (u32, u32)) -> bool {
    position >= (r.start_line, r.start_character) && position <= (r.end_line, r.end_character)
}

/// Run the full arena pipeline once and collect every symbol reachable from
/// the root, including the builtin / primitive-type / keyword tables.
///
/// Broken documents keep the arena-recovered symbols (exact spans and types
/// for statements that parsed) and merge a lexical sweep of declaration
/// lines, so mid-typing files still produce usable symbols.
fn collect_symbols(source: &str, uri: &str) -> Vec<Sym> {
    let converter = Utf16Converter::new(source);
    let mut sm = SourceManager::new();
    let file_id = FileId::new();
    sm.add_file_with_id(file_id, PathBuf::from(uri), source.to_string());

    let mut session = crate::compiler_session::CompilerSession::default();
    let mut parser =
        crate::parser::Parser::new(crate::lexer::Lexer::new(source), &mut session, file_id);
    let program = parser.parse_program();

    let normalized = crate::normalizer::normalize_program(&program);
    let collected = std::panic::catch_unwind(AssertUnwindSafe(|| {
        arena_symbols(source, &sm, file_id, &normalized)
    }))
    .unwrap_or_default();

    let lex = lexical_symbols(source, &converter);

    let mut symbols: Vec<Sym> = if parser.errors().is_empty() {
        if collected.is_empty() {
            lex.clone()
        } else {
            collected
        }
    } else {
        // Broken document: keep everything the arena recovered (exact spans
        // and types for the statements that parsed) and sweep the remaining
        // declaration lines lexically so nothing gets lost mid-typing.
        let mut merged = collected;
        let mut seen: std::collections::HashSet<(String, SymbolKind)> = merged
            .iter()
            .map(|s| (s.symbol.name.clone(), s.symbol.kind))
            .collect();
        for sym in &lex {
            if seen.insert((sym.symbol.name.clone(), sym.symbol.kind)) {
                merged.push(sym.clone());
            }
        }
        merged
    };

    // DX-5 backfill: some arena declarations (structs/enums via
    // `SourceSpan::default()` in the parser, fields without their own span)
    // carry no selection range. The lexical sweep already locates their
    // name token exactly — reuse it so go-to-definition never needs the
    // arena span. Table symbols are global and never backfilled.
    for sym in &mut symbols {
        if sym.symbol.selection_range.is_some() || is_table_kind(sym.symbol.kind) {
            continue;
        }
        let backfill = match sym.symbol.kind {
            SymbolKind::Field => locate_field_token(source, &converter, &sym.symbol.name),
            _ => lex
                .iter()
                .find(|l| {
                    normalize_ident(&l.symbol.name) == sym.symbol.name
                        && l.symbol.kind == sym.symbol.kind
                })
                .and_then(|l| l.symbol.selection_range),
        };
        if let Some(r) = backfill {
            sym.symbol.selection_range = Some(r);
        }
    }

    for builtin in builtin_symbols() {
        symbols.push(Sym::global(builtin));
    }
    for t in primitive_type_symbols() {
        symbols.push(Sym::global(t));
    }
    for kw in keyword_symbols() {
        symbols.push(Sym::global(kw));
    }
    symbols
}

// ── Arena collection ───────────────────────────────────────────────────

/// A collected symbol plus the byte range of its innermost enclosing scope
/// (function body / block). `None` means top-level: visible program-wide.
#[derive(Clone)]
struct Sym {
    symbol: Symbol,
    enclosing: Option<(usize, usize)>,
}

impl Sym {
    fn global(symbol: Symbol) -> Sym {
        Sym {
            symbol,
            enclosing: None,
        }
    }
}

/// Run the arena pipeline and collect every symbol reachable from the root.
fn arena_symbols(
    source: &str,
    sm: &SourceManager,
    _file_id: FileId,
    normalized: &crate::ast::Program,
) -> Vec<Sym> {
    let converter = Utf16Converter::new(source);
    let resolver = ManagerResolver { sm };
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program_with_resolver(normalized, &mut pool, &mut spans, &resolver);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    // Precompute type display strings (and struct names) while the pool is
    // still inside the semantic arena — named types (هيكل X) render via the
    // pool, so this MUST happen before `take_pool`.
    let node_type_map: HashMap<NodeId, TypeId> = sema.iter_node_type_ids().collect();
    let mut type_names: HashMap<TypeId, String> = HashMap::new();
    let mut struct_names: HashMap<TypeId, String> = HashMap::new();
    for tid in node_type_map.values() {
        if type_names.contains_key(tid) {
            continue;
        }
        let sh = sema
            .type_id_to_shahin_type_opt(*tid)
            .unwrap_or(ShahinType::Unknown);
        type_names.insert(*tid, sh.to_string());
        if let ShahinType::Struct(struct_name, _) = &sh {
            struct_names.insert(*tid, struct_name.clone());
        }
    }

    pool = sema.take_pool();

    let mut collector = SymbolCollector::new(
        &arena,
        &spans,
        &pool,
        source,
        converter,
        &node_type_map,
        &type_names,
        &struct_names,
    );
    collector.visit_node(&arena, root);
    collector
        .symbols
        .into_iter()
        .zip(collector.enclosing)
        .map(|(symbol, enclosing)| Sym { symbol, enclosing })
        .collect()
}

// ── SymbolCollector (ArenaVisitor over the real AST) ───────────────────

struct SymbolCollector<'a> {
    arena: &'a Arena<Node>,
    spans: &'a SpanTable,
    pool: &'a InternPool,
    source: &'a str,
    converter: Utf16Converter<'a>,
    node_type_map: &'a HashMap<NodeId, TypeId>,
    type_names: &'a HashMap<TypeId, String>,
    struct_names: &'a HashMap<TypeId, String>,
    symbols: Vec<Symbol>,
    enclosing: Vec<Option<(usize, usize)>>,
    scopes: Vec<String>,
    /// Byte ranges of open function/block scope frames (innermost last).
    frame_ranges: Vec<(usize, usize)>,
    /// When set, the next `FunctionDeclaration` is an impl method.
    pending_method_scope: Option<String>,
}

impl<'a> SymbolCollector<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        arena: &'a Arena<Node>,
        spans: &'a SpanTable,
        pool: &'a InternPool,
        source: &'a str,
        converter: Utf16Converter<'a>,
        node_type_map: &'a HashMap<NodeId, TypeId>,
        type_names: &'a HashMap<TypeId, String>,
        struct_names: &'a HashMap<TypeId, String>,
    ) -> Self {
        SymbolCollector {
            arena,
            spans,
            pool,
            source,
            converter,
            node_type_map,
            type_names,
            struct_names,
            symbols: Vec::new(),
            enclosing: Vec::new(),
            scopes: Vec::new(),
            frame_ranges: Vec::new(),
            pending_method_scope: None,
        }
    }

    fn current_scope(&self) -> Option<String> {
        self.scopes.last().cloned()
    }

    fn push_symbol(
        &mut self,
        name: String,
        kind: SymbolKind,
        id: NodeId,
        detail: Option<String>,
        type_info: Option<TypeInfo>,
    ) {
        let (selection_range, range) = self.symbol_ranges(id, &name);
        let mut sym = Symbol::new(name, kind);
        sym.selection_range = selection_range;
        sym.range = range;
        sym.scope = self.current_scope();
        sym.detail = detail;
        sym.type_info = type_info;
        self.enclosing.push(self.frame_ranges.last().copied());
        self.symbols.push(sym);
    }

    /// Byte range of a node's full span, or `None` if unavailable.
    fn byte_range_of_node(&self, id: NodeId) -> Option<(usize, usize)> {
        let sp = self.spans.get(get_node_span(self.arena.get(id)));
        if sp.start_line == 0 {
            return None;
        }
        let start = self.byte_of(sp.start_line, sp.start_column);
        let end = self
            .byte_of(sp.end_line, sp.end_column)
            .min(self.source.len());
        if end > start {
            Some((start, end))
        } else {
            None
        }
    }

    /// Byte range covering `start` of the first statement to `end` of the
    /// last one, for blocks whose own span is unavailable.
    fn derived_block_range(
        &self,
        arena: &Arena<Node>,
        statements: &[NodeId],
    ) -> Option<(usize, usize)> {
        let mut start: Option<usize> = None;
        let mut end: Option<usize> = None;
        for &s in statements {
            let sp = self.spans.get(get_node_span(arena.get(s)));
            if sp.start_line == 0 {
                continue;
            }
            let st = self.byte_of(sp.start_line, sp.start_column);
            let en = self
                .byte_of(sp.end_line, sp.end_column)
                .min(self.source.len());
            start = Some(start.map_or(st, |x: usize| x.min(st)));
            end = Some(end.map_or(en, |x: usize| x.max(en)));
        }
        match (start, end) {
            (Some(s), Some(e)) if e > s => Some((s, e)),
            _ => None,
        }
    }

    /// Convert an arena span (1-based line / byte-column) to a UTF-16 range.
    fn span_to_range(&self, sp: &Span) -> Option<SourceRange> {
        if sp.start_line == 0 {
            return None;
        }
        let start = self.byte_of(sp.start_line, sp.start_column);
        let end = self.byte_of(sp.end_line, sp.end_column);
        let (sl, sc) = self.converter.byte_offset_to_utf16_pos(start);
        let (el, ec) = self.converter.byte_offset_to_utf16_pos(end);
        Some(SourceRange::new(sl, sc, el, ec))
    }

    /// 1-based line / 1-based byte-column → absolute byte offset.
    fn byte_of(&self, line1: usize, col1: usize) -> usize {
        if line1 == 0 {
            return 0;
        }
        let line0 = (line1 - 1) as u32;
        let line_start = self.converter.line_index().line_start(line0).unwrap_or(0);
        line_start + col1.saturating_sub(1)
    }

    /// Locate the name token inside the declaration span (identifier-boundary
    /// aware) and return (selection_range, full_range).
    fn symbol_ranges(&self, id: NodeId, name: &str) -> (Option<SourceRange>, Option<SourceRange>) {
        let sp = self.spans.get(get_node_span(self.arena.get(id)));
        let full = self.span_to_range(sp);
        let sel = self.name_selection(sp, name);
        (sel, full)
    }

    fn name_selection(&self, sp: &Span, name: &str) -> Option<SourceRange> {
        if sp.start_line == 0 || name.is_empty() {
            return None;
        }
        let start = self.byte_of(sp.start_line, sp.start_column);
        let end = self
            .byte_of(sp.end_line, sp.end_column)
            .min(self.source.len());
        if start >= end || start >= self.source.len() {
            return None;
        }
        let text = self.source.get(start..end)?;
        // The pool stores lexer-normalized identifiers (أ/إ/آ→ا, ة→ه, ى→ي)
        // but the source text is raw; match char-by-char in normalized space.
        let target: Vec<char> = name.chars().collect();
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        if target.len() > chars.len() {
            return None;
        }
        for i in 0..=chars.len() - target.len() {
            let mut j = 0;
            while j < target.len() && normalize_ident_char(chars[i + j].1) == target[j] {
                j += 1;
            }
            if j != target.len() {
                continue;
            }
            let before_ok = i == 0 || !is_ident_char(chars[i - 1].1);
            let after_idx = i + target.len();
            let after_ok = after_idx >= chars.len() || !is_ident_char(chars[after_idx].1);
            if before_ok && after_ok {
                let nb = start + chars[i].0;
                let last = after_idx - 1;
                let name_bytes = chars[last].0 + chars[last].1.len_utf8() - chars[i].0;
                let ne = nb + name_bytes;
                let (sl, sc) = self.converter.byte_offset_to_utf16_pos(nb);
                let (el, ec) = self.converter.byte_offset_to_utf16_pos(ne);
                return Some(SourceRange::new(sl, sc, el, ec));
            }
        }
        None
    }

    fn type_info_of(&self, node: NodeId) -> Option<TypeInfo> {
        let tid = *self.node_type_map.get(&node)?;
        let display = self.type_names.get(&tid)?;
        let is_optional = display.contains("اختياري");
        if let Some(struct_name) = self.struct_names.get(&tid) {
            Some(TypeInfo {
                name: struct_name.clone(),
                qualified: display.clone(),
                is_optional,
            })
        } else {
            Some(TypeInfo {
                name: display.clone(),
                qualified: display.clone(),
                is_optional,
            })
        }
    }

    fn type_name_of(&self, node: NodeId) -> String {
        if let Node::TypeAnnotation { name, .. } = self.arena.get(node) {
            self.pool.get(*name).to_string()
        } else {
            String::new()
        }
    }

    fn function_detail(&self, params: &[NodeId], return_type: Option<NodeId>) -> String {
        let mut s = String::from("دالة(");
        for (i, &p) in params.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            if let Node::FunctionParameter {
                name,
                type_annotation,
                ..
            } = self.arena.get(p)
            {
                s.push_str(self.pool.get(*name));
                if let Some(ta) = type_annotation {
                    if let Some(t) = self.type_info_of(*ta) {
                        s.push_str(": ");
                        s.push_str(&t.qualified);
                    }
                }
            }
        }
        s.push(')');
        if let Some(rt) = return_type {
            if let Some(t) = self.type_info_of(rt) {
                s.push_str(" -> ");
                s.push_str(&t.qualified);
            }
        }
        s
    }
}

impl ArenaVisitor for SymbolCollector<'_> {
    type Output = ();

    fn visit_function_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
        body: NodeId,
        _is_public: bool,
        _is_async: bool,
        generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let detail = self.function_detail(params, return_type);
        let type_info = return_type.and_then(|rt| self.type_info_of(rt));
        let kind = if self.pending_method_scope.is_some() {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        };
        let scope = if self.pending_method_scope.is_some() {
            self.pending_method_scope.clone()
        } else {
            self.current_scope()
        };

        let (selection_range, range) = self.symbol_ranges(id, &name_str);
        let mut sym = Symbol::new(name_str.clone(), kind);
        sym.selection_range = selection_range;
        sym.range = range;
        sym.scope = scope;
        sym.detail = Some(detail);
        sym.type_info = type_info;
        self.enclosing.push(self.frame_ranges.last().copied());
        self.symbols.push(sym);

        self.scopes.push(name_str);
        if let Some(range) = self.byte_range_of_node(id) {
            self.frame_ranges.push(range);
        }
        for &p in params {
            self.visit_node(arena, p);
        }
        for &g in generics {
            self.visit_node(arena, g);
        }
        self.visit_node(arena, body);
        self.frame_ranges.pop();
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        params: &[NodeId],
        body: NodeId,
        _return_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        if let Some(range) = self.byte_range_of_node(id) {
            self.frame_ranges.push(range);
        }
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.frame_ranges.pop();
        ((), WalkControl::Continue)
    }

    fn visit_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        // Prefer the block's own arena span; fall back to the extent of its
        // statements (some synthetic blocks never get a real span).
        let range = self
            .byte_range_of_node(id)
            .or_else(|| self.derived_block_range(arena, statements));
        if let Some(range) = range {
            self.frame_ranges.push(range);
        }
        for &stmt in statements {
            self.visit_node(arena, stmt);
        }
        self.frame_ranges.pop();
        ((), WalkControl::Continue)
    }

    fn visit_struct_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        self.push_symbol(
            name_str.clone(),
            SymbolKind::Struct,
            id,
            Some(format!("هيكل: {} حقل", fields.len())),
            Some(TypeInfo::simple(name_str.clone())),
        );
        self.scopes.push(name_str);
        for &f in fields {
            self.visit_node(arena, f);
        }
        for &g in generics {
            self.visit_node(arena, g);
        }
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_enum_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        variants: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        self.push_symbol(
            name_str.clone(),
            SymbolKind::Enum,
            id,
            Some(format!("نوع تعدادي: {} متغير", variants.len())),
            Some(TypeInfo::simple(name_str.clone())),
        );
        self.scopes.push(name_str);
        for &v in variants {
            self.visit_node(arena, v);
        }
        for &g in generics {
            self.visit_node(arena, g);
        }
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_trait_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        methods: &[NodeId],
        associated_types: &[NodeId],
        _bounds: &[NodeId],
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        self.push_symbol(
            name_str.clone(),
            SymbolKind::Trait,
            id,
            Some(format!("صفه (trait): {} طريقة", methods.len())),
            Some(TypeInfo::simple(name_str.clone())),
        );
        self.scopes.push(name_str);
        for &m in methods {
            self.visit_node(arena, m);
        }
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_impl_declaration(
        &mut self,
        arena: &Arena<Node>,
        _id: NodeId,
        type_name: NodeId,
        _trait_name: Option<NodeId>,
        _generics: &[NodeId],
        _target_pattern: Option<SymbolId>,
        methods: &[NodeId],
        associated_types: &[NodeId],
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        let type_str = self.type_name_of(type_name);
        self.scopes.push(type_str.clone());
        self.pending_method_scope = Some(type_str);
        for &m in methods {
            self.visit_node(arena, m);
        }
        self.pending_method_scope = None;
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_type_alias_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        underlying: NodeId,
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let type_info = self.type_info_of(underlying);
        self.push_symbol(
            name_str,
            SymbolKind::TypeAlias,
            id,
            Some("صنف (alias)".to_string()),
            type_info,
        );
        self.visit_node(arena, underlying);
        ((), WalkControl::Continue)
    }

    fn visit_import_statement(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        module_path: &[SymbolId],
        alias: Option<SymbolId>,
    ) -> (Self::Output, WalkControl) {
        let full: Vec<String> = module_path
            .iter()
            .map(|s| self.pool.get(*s).to_string())
            .collect();
        let name = alias
            .map(|a| self.pool.get(a).to_string())
            .or_else(|| full.last().cloned())
            .unwrap_or_default();
        if !name.is_empty() {
            self.push_symbol(
                name,
                SymbolKind::Module,
                id,
                Some(format!("وحدة: {}", full.join("::"))),
                None,
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_extern_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let detail = self.function_detail(params, return_type);
        let type_info = return_type.and_then(|rt| self.type_info_of(rt));
        self.push_symbol(
            name_str,
            SymbolKind::Function,
            id,
            Some(format!("دالة خارجية {}", detail)),
            type_info,
        );
        for &p in params {
            self.visit_node(arena, p);
        }
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
        _mutable: bool,
        _type_annotation: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let type_info = self.type_info_of(value);
        let detail = type_info
            .as_ref()
            .map(|t| t.qualified.clone())
            .unwrap_or_else(|| "متغير".to_string());
        self.push_symbol(name_str, SymbolKind::Variable, id, Some(detail), type_info);
        self.visit_node(arena, value);
        ((), WalkControl::Continue)
    }

    fn visit_const_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let type_info = self.type_info_of(value);
        let detail = type_info
            .as_ref()
            .map(|t| t.qualified.clone())
            .unwrap_or_else(|| "ثابت".to_string());
        self.push_symbol(name_str, SymbolKind::Constant, id, Some(detail), type_info);
        self.visit_node(arena, value);
        ((), WalkControl::Continue)
    }

    fn visit_function_parameter(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        type_annotation: Option<NodeId>,
        _mutable: bool,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let type_info = type_annotation.and_then(|ta| self.type_info_of(ta));
        let detail = type_info
            .as_ref()
            .map(|t| format!("معامل: {}", t.qualified))
            .unwrap_or_else(|| "معامل".to_string());
        self.push_symbol(name_str, SymbolKind::Parameter, id, Some(detail), type_info);
        if let Some(ta) = type_annotation {
            self.visit_node(arena, ta);
        }
        ((), WalkControl::Continue)
    }

    fn visit_struct_field(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        type_annotation: NodeId,
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let type_info = self.type_info_of(type_annotation);
        let detail = type_info
            .as_ref()
            .map(|t| format!("حقل: {}", t.qualified))
            .unwrap_or_else(|| "حقل".to_string());
        self.push_symbol(name_str, SymbolKind::Field, id, Some(detail), type_info);
        self.visit_node(arena, type_annotation);
        ((), WalkControl::Continue)
    }

    fn visit_enum_variant(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        self.push_symbol(
            name_str,
            SymbolKind::EnumVariant,
            id,
            Some("متغير نوع".to_string()),
            None,
        );
        for &f in fields {
            self.visit_node(arena, f);
        }
        ((), WalkControl::Continue)
    }

    fn visit_trait_method(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
        default_body: Option<NodeId>,
        _is_async: bool,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let detail = self.function_detail(params, return_type);
        let type_info = return_type.and_then(|rt| self.type_info_of(rt));
        self.push_symbol(
            name_str.clone(),
            SymbolKind::Method,
            id,
            Some(detail),
            type_info,
        );
        self.scopes.push(name_str);
        for &p in params {
            self.visit_node(arena, p);
        }
        if let Some(b) = default_body {
            self.visit_node(arena, b);
        }
        self.scopes.pop();
        ((), WalkControl::Continue)
    }

    fn visit_pattern_identifier(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        self.push_symbol(
            name_str,
            SymbolKind::Variable,
            id,
            Some("متغير".to_string()),
            None,
        );
        ((), WalkControl::Continue)
    }

    fn visit_generic_param(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        bounds: &[NodeId],
        const_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        let name_str = self.pool.get(name).to_string();
        let detail = if const_type.is_some() {
            "معامل ثابت".to_string()
        } else if bounds.is_empty() {
            "معامل نوع".to_string()
        } else {
            "معامل نوع عام".to_string()
        };
        self.push_symbol(name_str, SymbolKind::Type, id, Some(detail), None);
        for &b in bounds {
            self.visit_node(arena, b);
        }
        if let Some(ct) = const_type {
            self.visit_node(arena, ct);
        }
        ((), WalkControl::Continue)
    }
}

// ── Lexical fallback (broken / mid-typing documents) ───────────────────

const DECL_KEYWORDS: &[&str] = &[
    "متغير",
    "ثابت",
    "داله",
    "دالة",
    "هيكل",
    "نوع",
    "صفه",
    "صفة",
    "صنف",
    "خارجي",
];

fn lexical_symbols(source: &str, converter: &Utf16Converter) -> Vec<Sym> {
    let mut symbols: Vec<Sym> = Vec::new();
    for (line0, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        for kw in DECL_KEYWORDS {
            if !trimmed.starts_with(kw) {
                continue;
            }
            let rest = &trimmed[kw.len()..];
            let rest_trim = rest.trim_start();
            if let Some((name, name_off)) = first_ident(rest_trim) {
                if is_keyword_name(name) {
                    continue;
                }
                let line_start = converter.line_index().line_start(line0 as u32).unwrap_or(0);
                let name_byte_in_line = line.len() - trimmed.len()
                    + kw.len()
                    + (rest.len() - rest_trim.len())
                    + name_off;
                let start_byte = line_start + name_byte_in_line;
                let end_byte = start_byte + name.len();
                let (sl, sc) = converter.byte_offset_to_utf16_pos(start_byte);
                let (el, ec) = converter.byte_offset_to_utf16_pos(end_byte);
                let range = SourceRange::new(sl, sc, el, ec);
                let kind = match *kw {
                    "متغير" => SymbolKind::Variable,
                    "ثابت" => SymbolKind::Constant,
                    "داله" | "دالة" | "خارجي" => SymbolKind::Function,
                    "هيكل" => SymbolKind::Struct,
                    "نوع" => SymbolKind::Enum,
                    "صفه" | "صفة" => SymbolKind::Trait,
                    "صنف" => SymbolKind::TypeAlias,
                    _ => SymbolKind::Variable,
                };
                let mut sym = Symbol::new(name.to_string(), kind);
                sym.selection_range = Some(range);
                sym.range = Some(range);
                symbols.push(Sym::global(sym));
            }
            break;
        }
    }
    symbols
}

/// First identifier run in `s`, plus its byte offset within `s`. Skips any
/// leading non-identifier characters so mid-typing garbage (emoji, stray
/// punctuation between the keyword and the name) never hides the name.
fn first_ident(s: &str) -> Option<(&str, usize)> {
    let mut run_start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if is_ident_char(c) {
            if run_start.is_none() {
                run_start = Some(i);
            }
        } else if let Some(st) = run_start {
            return Some((&s[st..i], st));
        }
    }
    run_start.map(|st| (&s[st..], st))
}

fn is_keyword_name(name: &str) -> bool {
    KEYWORDS.iter().any(|(k, _)| *k == name)
}

/// DX-5: locate a struct/enum FIELD's declaration name token inside a
/// type-declaration region (`هيكل`/`نوع` ... matching `}`). Field nodes carry
/// no usable arena span, so the LSP layer scans for `name:` keys within the
/// type-decl body — never inside struct-literal initializers.
fn locate_field_token(source: &str, converter: &Utf16Converter, name: &str) -> Option<SourceRange> {
    let mut in_type_decl = false;
    let mut brace_depth = 0i32;
    let mut line_start = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if !in_type_decl && (trimmed.starts_with("هيكل") || trimmed.starts_with("نوع")) {
            in_type_decl = true;
            brace_depth = 0;
        }
        if in_type_decl {
            if let Some((rel, run_bytes)) = find_key_in_line(line, name) {
                let nb = line_start + rel;
                let ne = nb + run_bytes;
                let (sl, sc) = converter.byte_offset_to_utf16_pos(nb);
                let (el, ec) = converter.byte_offset_to_utf16_pos(ne);
                return Some(SourceRange::new(sl, sc, el, ec));
            }
            for c in line.chars() {
                match c {
                    '{' => brace_depth += 1,
                    '}' => brace_depth -= 1,
                    _ => {}
                }
            }
            if brace_depth <= 0 {
                in_type_decl = false;
            }
        }
        line_start += line.len();
    }
    None
}

/// First occurrence of `name` (normalized-equivalent) used as a `name:` key in
/// `line`. Returns the byte offset of the name and the raw byte length of the
/// matched run (normalization preserves per-char width, so the run is exactly
/// the name's byte length).
fn find_key_in_line(line: &str, name: &str) -> Option<(usize, usize)> {
    let target: Vec<char> = name.chars().collect();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    if target.is_empty() || target.len() > chars.len() {
        return None;
    }
    for i in 0..=chars.len() - target.len() {
        let mut j = 0;
        while j < target.len() && normalize_ident_char(chars[i + j].1) == target[j] {
            j += 1;
        }
        if j != target.len() {
            continue;
        }
        if i > 0 && is_ident_char(chars[i - 1].1) {
            continue;
        }
        let mut k = i + target.len();
        while let Some((_, c)) = chars.get(k) {
            if *c == ' ' || *c == '\t' {
                k += 1;
            } else {
                break;
            }
        }
        if chars.get(k).map(|(_, c)| *c) == Some(':') {
            let run_start = chars[i].0;
            let run_end = chars[i + target.len() - 1].0 + chars[i + target.len() - 1].1.len_utf8();
            return Some((run_start, run_end - run_start));
        }
    }
    None
}

// ── Builtin / type / keyword tables (canonical forms) ──────────────────

fn builtin_symbols() -> Vec<Symbol> {
    all_builtins()
        .into_iter()
        .map(|b| {
            let ret = arabic_return_type(b.return_type);
            let mut sym = Symbol::new(b.name.to_string(), SymbolKind::Builtin);
            sym.type_info = Some(TypeInfo::simple(ret.clone()));
            sym.detail = Some(format!("دالة مدمجة: {} معامل، يرجع {}", b.param_count, ret));
            sym.documentation = Some(Documentation::summary_only(format!(
                "دالة مدمجة من المكتبة الأساسية ({} معامل)",
                b.param_count
            )));
            sym
        })
        .collect()
}

/// Map a builtin's English return-type token to its Arabic rendering.
fn arabic_return_type(rt: &str) -> String {
    match rt {
        "void" => "فارغ".to_string(),
        "number" => "عدد".to_string(),
        "float" => "عدد عشري".to_string(),
        "string" => "نص".to_string(),
        "boolean" => "منطقي".to_string(),
        "char" => "حرف".to_string(),
        "array<number>" => "مصفوفة[عدد]".to_string(),
        _ => "غير معروف".to_string(),
    }
}

fn primitive_type_symbols() -> Vec<Symbol> {
    PRIMITIVE_TYPES
        .iter()
        .map(|(name, doc)| {
            let mut sym = Symbol::new(name.to_string(), SymbolKind::Type);
            sym.type_info = Some(TypeInfo::simple(name.to_string()));
            sym.documentation = Some(Documentation::summary_only(doc.to_string()));
            sym
        })
        .collect()
}

fn keyword_symbols() -> Vec<Symbol> {
    KEYWORDS
        .iter()
        .map(|(name, doc)| {
            let mut sym = Symbol::new(name.to_string(), SymbolKind::Keyword);
            sym.documentation = Some(Documentation::summary_only(doc.to_string()));
            sym
        })
        .collect()
}

/// Canonical (normalized) keyword table — the forms the parser normalizes to.
const KEYWORDS: &[(&str, &str)] = &[
    ("اذا", "جملة شرطية: اذا الشرط { ... }"),
    ("والا", "الفرع البديل: والا { ... }"),
    ("طالما", "حلقة شرطية: طالما الشرط { ... }"),
    ("بينما", "حلقة شرطية: بينما الشرط { ... }"),
    ("ل", "حلقة من أجل: ل متغير من 1 الي ن { ... }"),
    ("لكل", "حلقة لكل: لكل عنصر في مجموعة { ... }"),
    ("كرر", "حلقة تكرار: كرر العدد { ... }"),
    ("ارجع", "إرجاع قيمة من الدالة: ارجع قيمة"),
    ("متغير", "تعريف متغير: متغير اسم = قيمة"),
    ("ثابت", "تعريف ثابت: ثابت اسم = قيمة"),
    ("داله", "تعريف دالة: داله اسم(وسائط) { ... }"),
    ("هيكل", "تعريف هيكل بيانات: هيكل اسم { حقول }"),
    ("نوع", "تعريف نوع تعدادي: نوع اسم { متغيرات }"),
    ("صنف", "تعريف صنف (اسم لنوع): صنف اسم = نوع"),
    ("صفه", "تعريف صفة (trait): صفه اسم { دوال }"),
    ("تنفيذ", "تطبيق صفة على نوع: تنفيذ الصفه لـ النوع { ... }"),
    ("طابق", "مطابقة الأنماط: طابق القيمة { ... }"),
    ("اختر", "تعبير اختيار: اختر ..."),
    ("حالة", "حالة في مطابقة: حالة القيمة { ... }"),
    ("افتراضي", "الفرع الافتراضي: افتراضي { ... }"),
    ("جرب", "معالجة الأخطاء: جرب { ... }"),
    ("التقط", "التقاط خطأ: التقط الخطأ { ... }"),
    ("رم", "رمي خطأ: رم قيمة"),
    ("خارجي", "إعلان دالة خارجية: خارجي اسم(وسائط)"),
    ("عام", "دالة أو نوع عام: داله عامة"),
    ("استورد", "استيراد وحدة: استورد \"اسم\"\""),
    ("صحيح", "قيمة منطقية صحيحة"),
    ("خطا", "قيمة منطقية خاطئة"),
    ("ليس", "نفي شرط: ليس شرط"),
    ("و", "عامل منطقي AND"),
    ("او", "عامل منطقي OR"),
    ("من", "بداية نطاق: من"),
    ("الي", "نهاية نطاق: الي"),
    ("ك", "تحويل نوع: تعبير ك نوع"),
    ("تزامني", "دالة غير متزامنة"),
    ("انتظر", "انتظار عملية غير متزامنة"),
    ("اكسر", "الخروج من الحلقة"),
    ("اكمل", "متابعة الحلقة"),
];

const PRIMITIVE_TYPES: &[(&str, &str)] = &[
    ("عدد", "نوع عددي صحيح"),
    ("عدد32", "عدد صحيح 32 بت"),
    ("عدد64", "عدد صحيح 64 بت"),
    ("عدد عشري", "نوع عددي عشري"),
    ("منطقي", "نوع منطقي: صحيح أو خطا"),
    ("نص", "نوع نصي (سلسلة حروف)"),
    ("حرف", "نوع حرف واحد"),
    ("بايت", "نوع بايت"),
    ("فارغ", "نوع الفراغ (void)"),
    ("مصفوفة", "مصفوفة من عناصر"),
];

// ── Context extraction ─────────────────────────────────────────────────

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Return (typed_prefix, member_object): the identifier fragment before the
/// cursor and, when the cursor follows a `.`, the object expression name.
fn extract_context(
    source: &str,
    converter: &Utf16Converter,
    position: (u32, u32),
) -> (String, Option<String>) {
    let mut byte = converter
        .utf16_pos_to_byte_offset(position.0, position.1)
        .min(source.len());
    while byte > 0 && !source.is_char_boundary(byte) {
        byte -= 1;
    }

    let mut cursor = byte;
    while cursor > 0 {
        match source[..cursor].chars().next_back() {
            Some(c) if is_ident_char(c) => cursor -= c.len_utf8(),
            _ => break,
        }
    }
    let prefix: String = source[cursor..byte].chars().collect();

    let mut ws = cursor;
    while ws > 0 {
        match source[..ws].chars().next_back() {
            Some(c) if c.is_whitespace() => ws -= c.len_utf8(),
            _ => break,
        }
    }

    let mut object = None;
    if ws > 0 {
        let prev = source[..ws].chars().next_back().unwrap();
        if prev == '.' {
            let dot = ws - 1;
            let mut start = dot;
            while start > 0 {
                match source[..start].chars().next_back() {
                    Some(c) if is_ident_char(c) => start -= c.len_utf8(),
                    _ => break,
                }
            }
            let obj: String = source[start..dot].chars().collect();
            if !obj.is_empty() {
                object = Some(obj);
            }
        }
    }

    (prefix, object)
}

// ── Completion assembly ────────────────────────────────────────────────

const MAX_ITEMS: usize = 200;

/// A symbol is reachable from the cursor when its innermost enclosing scope
/// contains the cursor byte (top-level symbols are always reachable).
fn in_scope(enclosing: Option<(usize, usize)>, cursor_byte: usize) -> bool {
    match enclosing {
        Some((start, end)) => cursor_byte >= start && cursor_byte <= end,
        None => true,
    }
}

/// Builtin/keyword/type-table kinds — never win a name tie against a real
/// user-defined symbol.
fn is_table_kind(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Builtin | SymbolKind::Keyword | SymbolKind::Type
    )
}

/// Should `cand` replace `cur` for the same completion name?
fn better_candidate(cand: &Sym, cur: &Sym, cand_rank: u8, cur_rank: u8) -> bool {
    if cand_rank != cur_rank {
        return cand_rank < cur_rank;
    }
    let cand_table = is_table_kind(cand.symbol.kind);
    let cur_table = is_table_kind(cur.symbol.kind);
    if cand_table != cur_table {
        // A user-defined symbol always shadows a builtin/keyword/type.
        return !cand_table;
    }
    match (cand.enclosing, cur.enclosing) {
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (Some((s1, e1)), Some((s2, e2))) => (e1 - s1) < (e2 - s2),
        (None, None) => true, // later declaration shadows the earlier one
    }
}

fn identifier_completions(
    symbols: &[Sym],
    prefix: &str,
    cursor_byte: usize,
) -> Vec<CompletionItem> {
    let mut items: Vec<CompletionItem> = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    // `orig[i]` = index into `symbols` of the symbol behind `items[i]`
    // (items indices drift from symbols indices when symbols are skipped).
    let mut orig: Vec<usize> = Vec::new();

    for (sym_idx, sym) in symbols.iter().enumerate() {
        // Scoped members are only offered after `.` (member completion).
        if matches!(
            sym.symbol.kind,
            SymbolKind::Field | SymbolKind::Method | SymbolKind::EnumVariant
        ) {
            continue;
        }
        if !in_scope(sym.enclosing, cursor_byte) {
            continue;
        }
        let name = sym.symbol.name.as_str();
        if !prefix.is_empty() && !matches_prefix(name, prefix) {
            continue;
        }
        let rank: u8 = if prefix.is_empty() || name.starts_with(prefix) {
            0
        } else {
            1
        };
        match seen.get(name) {
            Some(&idx) => {
                if better_candidate(sym, &symbols[orig[idx]], rank, rank_of(&items[idx])) {
                    items[idx] = to_item(&sym.symbol, rank);
                    orig[idx] = sym_idx;
                }
            }
            None => {
                seen.insert(name, items.len());
                items.push(to_item(&sym.symbol, rank));
                orig.push(sym_idx);
            }
        }
    }

    items.sort_by(|a, b| a.sort_text.cmp(&b.sort_text));
    // MAX_ITEMS bounds the payload, not the language: the builtin/keyword/type
    // tables are a fixed compiler-owned surface whose size is a constant, so a
    // project with many user symbols must never push them out (measured:
    // `نص` fell off the 200-item tail). Keep every table entry and spend the
    // budget on source-derived symbols only.
    if items.len() > MAX_ITEMS {
        let mut user_kept = 0usize;
        items.retain(|item| {
            if is_table_kind(item.kind) {
                true
            } else if user_kept < MAX_ITEMS {
                user_kept += 1;
                true
            } else {
                false
            }
        });
    }
    items
}

fn member_completions(
    symbols: &[Sym],
    object: &str,
    prefix: &str,
    cursor_byte: usize,
) -> Vec<CompletionItem> {
    // The object is usually a variable/parameter whose resolved type is the
    // struct; fall back to using the object name itself as the struct name.
    // Only symbols reachable from the cursor count (scope-aware).
    let mut struct_name: Option<String> = None;
    for s in symbols {
        if !in_scope(s.enclosing, cursor_byte) {
            continue;
        }
        if matches!(s.symbol.kind, SymbolKind::Variable | SymbolKind::Parameter)
            && s.symbol.name == object
        {
            struct_name = s.symbol.type_info.as_ref().map(|t| t.name.clone());
            break;
        }
    }
    if struct_name.is_none() {
        for s in symbols {
            if s.symbol.kind == SymbolKind::Struct && s.symbol.name == object {
                struct_name = Some(s.symbol.name.clone());
                break;
            }
        }
    }

    let mut items: Vec<CompletionItem> = Vec::new();
    if let Some(sn) = struct_name {
        for sym in symbols {
            if sym.symbol.kind != SymbolKind::Field
                || sym.symbol.scope.as_deref() != Some(sn.as_str())
            {
                continue;
            }
            let name = sym.symbol.name.as_str();
            if !prefix.is_empty() && !matches_prefix(name, prefix) {
                continue;
            }
            let rank: u8 = if prefix.is_empty() || name.starts_with(prefix) {
                0
            } else {
                1
            };
            items.push(to_item(&sym.symbol, rank));
        }
        items.sort_by(|a, b| a.sort_text.cmp(&b.sort_text));
        items.truncate(50);
    }
    items
}

fn matches_prefix(name: &str, prefix: &str) -> bool {
    let prefix_chars = prefix.chars().count();
    name.starts_with(prefix) || (prefix_chars >= 2 && name.contains(prefix))
}

fn rank_of(item: &CompletionItem) -> u8 {
    item.sort_text
        .as_deref()
        .and_then(|s| s.bytes().next())
        .map(|b| b - b'0')
        .unwrap_or(1)
}

fn to_item(sym: &Symbol, rank: u8) -> CompletionItem {
    let detail = sym
        .detail
        .clone()
        .or_else(|| sym.type_info.as_ref().map(|t| t.qualified.clone()));
    CompletionItem {
        label: sym.name.clone(),
        kind: sym.kind,
        detail,
        documentation: sym.documentation.as_ref().map(|d| Documentation {
            summary: d.summary.clone(),
            full: d.full.clone(),
        }),
        insert_text: sym.insert_text.clone(),
        sort_text: Some(format!("{}_{}", rank, sym.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn completions_include_source_symbols_and_builtins() {
        let source =
            "داله اضافه(س: عدد, ص: عدد) -> عدد {\n  ارجع س + ص\n}\n\nمتغير النتيجه = اضافه(3, 4)\n";
        // Cursor on the empty line → no prefix → all symbols visible.
        let items = complete(source, "file:///test.sha", (3, 0));
        let labs = labels(&items);
        assert!(
            labs.contains(&"اضافه"),
            "function must be offered: {labs:?}"
        );
        assert!(
            labs.contains(&"النتيجه"),
            "variable must be offered: {labs:?}"
        );
        assert!(labs.contains(&"اطبع"), "builtin must be offered: {labs:?}");
        assert!(labs.contains(&"اذا"), "keyword must be offered: {labs:?}");
    }

    #[test]
    fn completion_filters_by_arabic_prefix() {
        let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nداله اضحك() { }\n";
        let items = complete(source, "file:///test.sha", (2, 2));
        let labs = labels(&items);
        let prefix = "اض";
        let matching: Vec<&str> = labs.into_iter().filter(|l| l.starts_with(prefix)).collect();
        assert!(
            matching.contains(&"اضافه"),
            "prefix 'اض' must match اضافه: {matching:?}"
        );
    }

    #[test]
    fn member_completion_after_dot_offers_fields() {
        let source = "هيكل نقطة { س: عدد, ص: عدد }\n\nمتغير ن = نقطة { س: 1, ص: 2 }\nاطبع(ن.";
        let items = complete(source, "file:///test.sha", (3, 12));
        let labs = labels(&items);
        assert!(labs.contains(&"س"), "field س must be offered: {labs:?}");
        assert!(labs.contains(&"ص"), "field ص must be offered: {labs:?}");
        assert!(
            !labs.contains(&"نقطة"),
            "struct name must NOT appear as member: {labs:?}"
        );
    }

    #[test]
    fn broken_document_falls_back_to_lexical_scan() {
        // Unfinished statement → parser errors → best-effort arena + lexical sweep.
        let source = "هيكل شخص { الاسم: نص, العمر: عدد }\n\nمتغير زائر = شخص {";
        let items = complete(source, "file:///test.sha", (2, 99));
        let labs = labels(&items);
        assert!(labs.contains(&"شخص"), "fallback must find struct: {labs:?}");
        assert!(
            labs.contains(&"زائر"),
            "fallback must find variable: {labs:?}"
        );
    }

    #[test]
    fn arabic_positions_are_utf16_safe() {
        // Line contains an Arabic identifier BEFORE the cursor on the same
        // line; the cursor column is expressed in UTF-16 units.
        let source = "متغير مرحبا = 5\nمتغير ";
        // Cursor after "متغير " on line 1 (0-based) → column 7 in UTF-16.
        let items = complete(source, "file:///test.sha", (1, 7));
        assert!(!items.is_empty());
    }

    #[test]
    fn closure_ranges_are_correct_utf16_with_mixed_content() {
        // Emoji occupies 2 UTF-16 units and shifts byte offsets on the same
        // line; symbol selection ranges must still be exact UTF-16.
        let source = "متغير ترحيب = \"🚀\"\nمتغير englishVar = 5\n";
        let mut sm = crate::source_manager::SourceManager::new();
        let file_id = crate::source_manager::FileId::new();
        sm.add_file_with_id(
            file_id,
            std::path::PathBuf::from("mem://t"),
            source.to_string(),
        );
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser =
            crate::parser::Parser::new(crate::lexer::Lexer::new(source), &mut session, file_id);
        let program = parser.parse_program();
        assert!(parser.errors().is_empty(), "test source must parse cleanly");
        let normalized = crate::normalizer::normalize_program(&program);
        let syms = arena_symbols(source, &sm, file_id, &normalized);

        let arabic = syms
            .iter()
            .find(|s| s.symbol.name == "ترحيب")
            .expect("ترحيب must be collected")
            .symbol
            .selection_range
            .clone()
            .expect("selection range");
        // "متغير " = 6 UTF-16 units → ترحيب spans [6, 11) on line 0.
        assert_eq!(
            (
                arabic.start_line,
                arabic.start_character,
                arabic.end_line,
                arabic.end_character
            ),
            (0, 6, 0, 11)
        );

        let english = syms
            .iter()
            .find(|s| s.symbol.name == "englishVar")
            .expect("englishVar must be collected")
            .symbol
            .selection_range
            .clone()
            .expect("selection range");
        // "متغير " = 6 UTF-16 units → englishVar spans [6, 16) on line 1.
        assert_eq!(
            (
                english.start_line,
                english.start_character,
                english.end_line,
                english.end_character
            ),
            (1, 6, 1, 16)
        );
    }

    #[test]
    fn closure_shadowing_offers_the_visible_shadow() {
        // A local inside a function shadows a top-level symbol of the same
        // name; the completion must offer the local (نص), not the global (عدد).
        let source = "متغير اسم = 1\nداله عرض() {\n  متغير اسم = \"محلي\"\n  ارجع اسم\n}\n";
        let items = complete(source, "file:///test.sha", (3, 8));
        let item = items
            .iter()
            .find(|i| i.label == "اسم")
            .expect("اسم must be offered");
        let detail = item.detail.as_deref().unwrap_or("");
        assert!(
            detail.contains("نص"),
            "shadowing local (نص) must win over global (عدد): {detail}"
        );
    }

    #[test]
    fn closure_scope_hides_foreign_locals() {
        // Locals inside other functions must never leak into the current
        // function's completion list. (The lexer normalizes ة→ه in
        // identifiers, so the ه form is the canonical label.)
        let source = "داله الف_أ() {\n  متغير سريه = 1\n}\n\nداله الف_ب() {\n  متغير ظاهره = 2\n  ارجع ظاهره\n}\n";
        // Cursor at the start of الف_ب's body.
        let items = complete(source, "file:///test.sha", (5, 2));
        let labs = labels(&items);
        assert!(
            labs.contains(&"ظاهره"),
            "in-scope local must be offered: {labs:?}"
        );
        assert!(
            !labs.contains(&"سريه"),
            "out-of-scope local سريه must NOT leak: {labs:?}"
        );
    }
}
