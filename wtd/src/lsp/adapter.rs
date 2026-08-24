// ═══════════════════════════════════════════════════════════════════════
// DX-2.3 — ToolingDiagnostic → lsp_types::Diagnostic.
// DX-3   — contract::CompletionItem → lsp_types::CompletionItem.
//
// This layer performs NO position math. `ToolingRange` is already in
// (0-based, UTF-16 code unit) coordinates — the exact LSP convention — so the
// conversion is a plain field-for-field passthrough.
//
// Boundary contract: `unicode.rs` is the ONLY place that converts byte/char
// columns to UTF-16. Never re-derive columns here.
// ═══════════════════════════════════════════════════════════════════════

use crate::lsp::analysis::{ToolingDiagnostic, ToolingRange, ToolingSeverity};
use crate::lsp::contract::{
    CompletionItem, DefinitionInfo, HoverInfo, ReferenceInfo, SourceRange, SymbolKind,
};
use lsp_types::{
    CompletionItem as LspCompletionItem, CompletionItemKind as LspKind,
    Diagnostic as LspDiagnostic, DiagnosticSeverity, Hover, HoverContents, Location, MarkupContent,
    MarkupKind, NumberOrString, Position, Range, TextEdit, Url,
};

/// Convert a `ToolingDiagnostic` (UTF-16, 0-based) into an LSP `Diagnostic`.
pub fn convert_diagnostic(diag: &ToolingDiagnostic, source: &str) -> LspDiagnostic {
    let range = tooling_range_to_lsp(&diag.range);

    let severity = match diag.severity {
        ToolingSeverity::Error => Some(DiagnosticSeverity::ERROR),
        ToolingSeverity::Warning => Some(DiagnosticSeverity::WARNING),
        ToolingSeverity::Note => Some(DiagnosticSeverity::INFORMATION),
        ToolingSeverity::Help => Some(DiagnosticSeverity::HINT),
    };

    let mut lsp = LspDiagnostic {
        range,
        severity,
        code: diag
            .code
            .as_ref()
            .map(|c| NumberOrString::String(c.clone())),
        source: Some(
            diag.source
                .clone()
                .unwrap_or_else(|| source.to_string()),
        ),
        message: diag.message.clone(),
        ..Default::default()
    };

    if !diag.related_information.is_empty() {
        lsp.related_information = Some(
            diag.related_information
                .iter()
                .map(|ri| lsp_types::DiagnosticRelatedInformation {
                    location: lsp_types::Location {
                        uri: lsp_types::Url::parse(
                            diag.source
                                .as_deref()
                                .unwrap_or(source),
                        )
                        .unwrap_or_else(|_| {
                            lsp_types::Url::parse("file:///input.sh").unwrap()
                        }),
                        range: tooling_range_to_lsp(&ri.range),
                    },
                    message: ri.message.clone(),
                })
                .collect(),
        );
    }

    lsp
}

fn tooling_range_to_lsp(range: &ToolingRange) -> Range {
    Range {
        start: Position {
            line: range.start_line,
            character: range.start_character,
        },
        end: Position {
            line: range.end_line,
            character: range.end_character,
        },
    }
}

/// Convert a contract completion item into an `lsp_types::CompletionItem`.
/// Positions are not involved — a completion item is pure data.
pub fn convert_completion(item: &CompletionItem) -> LspCompletionItem {
    LspCompletionItem {
        label: item.label.clone(),
        kind: Some(symbol_kind_to_lsp(item.kind)),
        detail: item.detail.clone(),
        documentation: item.documentation.as_ref().map(|d| {
            lsp_types::Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value: if d.full.is_empty() {
                    d.summary.clone()
                } else {
                    format!("{}\n\n{}", d.summary, d.full)
                },
            })
        }),
        insert_text: item.insert_text.clone(),
        sort_text: item.sort_text.clone(),
        ..Default::default()
    }
}

fn symbol_kind_to_lsp(kind: SymbolKind) -> LspKind {
    match kind {
        SymbolKind::Variable | SymbolKind::Parameter => LspKind::VARIABLE,
        SymbolKind::Constant => LspKind::CONSTANT,
        SymbolKind::Function | SymbolKind::Builtin => LspKind::FUNCTION,
        SymbolKind::Method => LspKind::METHOD,
        SymbolKind::Struct => LspKind::STRUCT,
        SymbolKind::Enum => LspKind::ENUM,
        SymbolKind::EnumVariant => LspKind::ENUM_MEMBER,
        SymbolKind::Trait => LspKind::INTERFACE,
        SymbolKind::TypeAlias | SymbolKind::Type => LspKind::CLASS,
        SymbolKind::Field => LspKind::FIELD,
        SymbolKind::Module => LspKind::MODULE,
        SymbolKind::Keyword => LspKind::KEYWORD,
    }
}

/// Convert a contract `SourceRange` (UTF-16, 0-based) into an LSP `Range`.
/// No position math happens here — the contract is already in LSP units.
pub fn source_range_to_lsp(range: &SourceRange) -> Range {
    Range {
        start: Position {
            line: range.start_line,
            character: range.start_character,
        },
        end: Position {
            line: range.end_line,
            character: range.end_character,
        },
    }
}

/// Convert a DX-4 contract hover into an `lsp_types::Hover` with an Arabic
/// markdown body and the exact identifier range for the editor underline.
pub fn convert_hover(info: &HoverInfo) -> Hover {
    let mut md = format!("### `{}` — {}\n", info.name, info.kind.as_arabic());
    if let Some(detail) = &info.detail {
        md.push_str(&format!("\n{}\n", detail));
    }
    if let Some(t) = &info.type_info {
        md.push_str(&format!("\nالنوع: `{}`\n", t.qualified));
    }
    if let Some(d) = &info.documentation {
        if !d.summary.is_empty() {
            md.push_str(&format!("\n{}\n", d.summary));
        }
        if !d.full.is_empty() {
            md.push_str(&format!("\n{}\n", d.full));
        }
    }
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: md.trim().to_string(),
        }),
        range: info.range.as_ref().map(source_range_to_lsp),
    }
}

/// Convert a DX-5 contract definition into an LSP `Location`. The
/// `selection_range` is already UTF-16/0-based — a plain passthrough.
pub fn convert_definition(info: &DefinitionInfo) -> Location {
    Location {
        uri: Url::parse(&info.uri).unwrap_or_else(|_| Url::parse("file:///input.sha").unwrap()),
        range: source_range_to_lsp(&info.selection_range),
    }
}

/// Convert a DX-6 contract reference into an LSP `Location`. The occurrence
/// range is already UTF-16/0-based — a plain passthrough.
pub fn convert_reference(info: &ReferenceInfo) -> Location {
    Location {
        uri: Url::parse(&info.uri).unwrap_or_else(|_| Url::parse("file:///input.sha").unwrap()),
        range: source_range_to_lsp(&info.range),
    }
}

/// Convert a DX-7 contract rename-edit into an LSP `TextEdit`. The range is
/// already UTF-16/0-based — a plain passthrough.
pub fn convert_rename_edit(edit: &crate::lsp::symbols::RenameTextEdit) -> TextEdit {
    TextEdit {
        range: source_range_to_lsp(&edit.range),
        new_text: edit.new_text.clone(),
    }
}
