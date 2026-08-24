// ═══════════════════════════════════════════════════════════════════════
// DX-3 — Shared IDE contract layer.
//
// The compiler→tooling boundary. These types are the ONLY thing the LSP
// layer sees from the compiler: no `Arena`, `Node`, `SymbolId`, `TypeId`,
// `SpanTable` or any other compiler-internal type leaks across this module.
//
// All positions are LSP-native: UTF-16 code units, 0-based line/character.
// The compiler speaks bytes / byte-columns; `lsp::unicode::Utf16Converter`
// is the ONLY place that performs that conversion.
//
// The contract is deliberately arena-independent so that refactors of the
// Semantic/Arena/MIR layers never ripple into tooling.
// ═══════════════════════════════════════════════════════════════════════

/// A source range in UTF-16 code units, 0-based (LSP coordinate space).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceRange {
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
}

impl SourceRange {
    pub fn new(
        start_line: u32,
        start_character: u32,
        end_line: u32,
        end_character: u32,
    ) -> Self {
        SourceRange {
            start_line,
            start_character,
            end_line,
            end_character,
        }
    }

    /// A zero-length range positioned at the given line/character.
    pub fn point(line: u32, character: u32) -> Self {
        SourceRange::new(line, character, line, character)
    }
}

/// The kind of a symbol / completion item — the contract between the
/// compiler and tooling. LSP-kind mapping lives in `lsp::adapter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// `متغير` — a mutable or immutable local binding.
    Variable,
    /// `ثابت` — a compile-time constant binding.
    Constant,
    /// `داله` — a function.
    Function,
    /// A method (trait method or impl method).
    Method,
    /// `هيكل` — a struct.
    Struct,
    /// `نوع` — an enum.
    Enum,
    /// A variant of an enum.
    EnumVariant,
    /// `صفه` / trait.
    Trait,
    /// `صنف` — a type alias.
    TypeAlias,
    /// A function parameter.
    Parameter,
    /// A struct field.
    Field,
    /// An imported module.
    Module,
    /// A compiler builtin function (`اطبع`, `اضف`, …).
    Builtin,
    /// A language keyword.
    Keyword,
    /// A primitive/standalone type (`عدد`, `نص`, …).
    Type,
}

impl SymbolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SymbolKind::Variable => "variable",
            SymbolKind::Constant => "constant",
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Struct => "struct",
            SymbolKind::Enum => "enum",
            SymbolKind::EnumVariant => "enum_variant",
            SymbolKind::Trait => "trait",
            SymbolKind::TypeAlias => "type_alias",
            SymbolKind::Parameter => "parameter",
            SymbolKind::Field => "field",
            SymbolKind::Module => "module",
            SymbolKind::Builtin => "builtin",
            SymbolKind::Keyword => "keyword",
            SymbolKind::Type => "type",
        }
    }

    /// Arabic label rendered in hover markdown.
    pub fn as_arabic(self) -> &'static str {
        match self {
            SymbolKind::Variable => "متغير",
            SymbolKind::Constant => "ثابت",
            SymbolKind::Function => "دالة",
            SymbolKind::Method => "طريقة",
            SymbolKind::Struct => "هيكل",
            SymbolKind::Enum => "نوع تعدادي",
            SymbolKind::EnumVariant => "متغير نوع",
            SymbolKind::Trait => "صفه",
            SymbolKind::TypeAlias => "صنف",
            SymbolKind::Parameter => "معامل",
            SymbolKind::Field => "حقل",
            SymbolKind::Module => "وحدة",
            SymbolKind::Builtin => "دالة مدمجة",
            SymbolKind::Keyword => "كلمة مفتاحية",
            SymbolKind::Type => "نوع",
        }
    }
}

/// Static type information resolved from the semantic arena, rendered in
/// the Arabic type names the language uses (`عدد`, `نص`, `هيكل شخص`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeInfo {
    /// Short Arabic name, e.g. `شخص` for `هيكل شخص` or `عدد` for a number.
    pub name: String,
    /// Fully rendered Arabic type, e.g. `هيكل شخص` / `مصفوفة[عدد]`.
    pub qualified: String,
    /// True when the type is optional (`اختياري[ت]`).
    pub is_optional: bool,
}

impl TypeInfo {
    pub fn simple(name: impl Into<String>) -> Self {
        let name = name.into();
        TypeInfo {
            qualified: name.clone(),
            is_optional: false,
            name,
        }
    }
}

/// Human documentation for a symbol (Arabic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Documentation {
    /// Short one-line summary.
    pub summary: String,
    /// Full markdown body (may be empty).
    pub full: String,
}

impl Documentation {
    pub fn summary_only(summary: impl Into<String>) -> Self {
        Documentation {
            summary: summary.into(),
            full: String::new(),
        }
    }
}

/// A symbol discovered in the source (or provided by the language itself).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// The whole declaration range, when known.
    pub range: Option<SourceRange>,
    /// The name-token range, when known (for selection / go-to-definition).
    pub selection_range: Option<SourceRange>,
    /// Enclosing scope name (function/struct/enum/impl), when scoped.
    pub scope: Option<String>,
    pub type_info: Option<TypeInfo>,
    pub documentation: Option<Documentation>,
    /// A human detail line rendered by the compiler (`دالة(س) -> عدد`).
    pub detail: Option<String>,
    /// Optional editor insert text (advanced; `None` ⇒ insert the label).
    pub insert_text: Option<String>,
}

impl Symbol {
    pub fn new(name: impl Into<String>, kind: SymbolKind) -> Self {
        Symbol {
            name: name.into(),
            kind,
            range: None,
            selection_range: None,
            scope: None,
            type_info: None,
            documentation: None,
            detail: None,
            insert_text: None,
        }
    }
}

/// A completion proposal — the contract the LSP layer renders verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: SymbolKind,
    pub detail: Option<String>,
    pub documentation: Option<Documentation>,
    pub insert_text: Option<String>,
    /// Lexicographic ranking hint for the client (`0_…` before `1_…`).
    pub sort_text: Option<String>,
}

impl CompletionItem {
    pub fn new(label: impl Into<String>, kind: SymbolKind) -> Self {
        CompletionItem {
            label: label.into(),
            kind,
            detail: None,
            documentation: None,
            insert_text: None,
            sort_text: None,
        }
    }
}

/// A hover result — the DX-4 contract the LSP layer renders as a
/// `textDocument/hover`. Everything here is LSP-native: UTF-16 code units,
/// 0-based. The compiler side (`lsp::symbols::hover`) resolves the symbol
/// under the cursor inside the arena pipeline and maps it onto this type;
/// `lsp::adapter` turns it into `lsp_types::Hover`. No compiler-internal
/// type crosses this boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    /// The resolved symbol's name (post-lexer normalization, e.g. `سرعه`).
    pub name: String,
    pub kind: SymbolKind,
    /// A human detail line rendered by the compiler (`دالة(س: عدد) -> عدد`).
    pub detail: Option<String>,
    pub type_info: Option<TypeInfo>,
    pub documentation: Option<Documentation>,
    /// The identifier range under the cursor (UTF-16, 0-based). The editor
    /// underlines exactly this span while the hover is shown.
    pub range: Option<SourceRange>,
}

impl HoverInfo {
    pub fn new(name: impl Into<String>, kind: SymbolKind) -> Self {
        HoverInfo {
            name: name.into(),
            kind,
            detail: None,
            type_info: None,
            documentation: None,
            range: None,
        }
    }
}

/// A go-to-definition result — the DX-5 contract the LSP layer renders as a
/// `textDocument/definition` Location. The compiler side
/// (`lsp::symbols::definition`) resolves the identifier under the cursor and
/// reports where its DECLARATION lives; the adapter maps it onto an LSP
/// `Location`. Same boundary rule as every DX contract: no compiler-internal
/// type leaks across.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionInfo {
    /// The resolved symbol's name (post-lexer normalization, e.g. `سرعه`).
    pub name: String,
    pub kind: SymbolKind,
    /// The name-token range of the DECLARATION — the exact target the cursor
    /// jumps to (UTF-16, 0-based). The basis of the LSP Location.
    pub selection_range: SourceRange,
    /// The whole declaration range, when known.
    pub range: Option<SourceRange>,
    /// URI of the document containing the definition. Same as the hovered
    /// document unless the definition lives in another open file.
    pub uri: String,
}

/// The role of an occurrence reported by `references` — the DX-6 contract.
///
/// The declaration itself is ALWAYS part of the reference set (role
/// `Declaration`), so DX-7 Rename can consume the same list verbatim: rename
/// = every `Declaration` + every `Usage` of the resolved binding. LSP clients
/// asking for the classic "find all references" (declaration excluded) filter
/// on `context.include_declaration` in the handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceRole {
    /// The resolved binding's own declaration name token.
    Declaration,
    /// A use-site occurrence of the resolved binding.
    Usage,
}

/// A single occurrence of a resolved symbol — the DX-6 contract the LSP layer
/// renders as an `lsp_types::Location`. Same boundary rule as every DX
/// contract: UTF-16 code units, 0-based, produced exclusively by `unicode.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceInfo {
    /// The resolved symbol's name (post-lexer normalization, e.g. `سرعه`).
    pub name: String,
    pub kind: SymbolKind,
    /// The occurrence's own name-token range (UTF-16, 0-based).
    pub range: SourceRange,
    /// Whether this occurrence is the declaration or a usage.
    pub role: ReferenceRole,
    /// URI of the document containing this occurrence.
    pub uri: String,
}
