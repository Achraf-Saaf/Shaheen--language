# Shahin DX-0 Audit Report
## Team 2 — Developer Experience & IDE Toolchain

> **تاريخ:** 2026-08-10
> **الحالة:** مسودة — ينتظر مراجعة المعماري (Architect Review)
> **النطاق:** فحص شامل للـ compiler architecture لتحديد نقاط ربط LSP/IDE

---

## 1. Current Architecture

### 1.1 Compilation Pipeline

```
Source (.sha)
     │
     ▼
  Lexer (src/lexer.rs)
     │  → Token stream
     ▼
  Parser (src/parser.rs)
     │  → Legacy AST (trait-based, src/ast.rs)
     ▼
  Normalizer (src/normalizer.rs)
     │  → Unified conditionals/loops
     ▼
  ┌─── Legacy Semantic Analyzer (src/semantic/)
  │         → Type checking, scope analysis
  │
  ├─── Convert to Arena AST (src/convert.rs)
  │         │
  │         ▼
  │    Arena AST (src/ast_arena.rs)
  │         │
  │         ▼
  │    SemanticArena (src/semantic_arena.rs)
  │         → 5-phase analysis (new pipeline)
  │
  └─── (both produce diagnostics)
     │
     ▼
  AST → MIR (src/ast_to_mir.rs / src/arena_to_mir.rs)
     │
     ▼
  MIR Validation + Optimization
     │  (mir_validator, mir_optimize, mir_cfg, mir_canonicalize)
     │
     ▼
  Ownership/Borrow Analysis
     │  (ownership.rs, borrow_check.rs, nll.rs, polonius.rs)
     │
     ▼
  MIR → LLVM IR (src/mir_to_ir.rs)
     │
     ▼
  Native Binary
```

### 1.2 Dual AST System (Migration Phase)

المشروع في مرحلة انتقالية بين نظامين:

| النظام | الملفات | الحالة |
|--------|---------|--------|
| **Legacy (trait-based)** | `ast.rs`, `semantic/` | مستقر، مستخدم في الإنتاج |
| **Arena-based (new)** | `ast_arena.rs`, `semantic_arena.rs`, `intern.rs` | قيد التطوير، يعمل بالتوازي |

الـ `check()` function في `lib.rs` تشغّل **كلا النظامين** بالتتابع.

### 1.3 Existing IDE Infrastructure

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| LSP Server (Rust) | `src/lsp_server.rs` | هيكل أساسي، بدون ربط حقيقي بالـ compiler |
| Tauri IDE | `shahin_ide/` | تطبيق React + Monaco + Tauri v2 |
| VS Code Config | `.vscode/` | إعدادات تطوير الـ compiler نفسه |

---

## 2. Available APIs

### 2.1 Frontend-Only API ✅

```rust
// src/lib.rs:204
pub fn check(source: &str) -> Result<Vec<String>, Vec<String>>
```

**يمكن تشغيل الـ frontend بدون LLVM.** هذه الدالة تنفّذ:
1. Lexer → Parser → AST
2. Normalizer
3. Legacy Semantic Analysis
4. Arena Conversion + SemanticArena

وتعيد أخطاء نصية. **لا تحتاج LLVM.**

### 2.2 Span System ✅

```rust
// src/source_manager.rs

pub struct FileId(u32);           // opaque file handle
pub struct BytePos(pub u32);      // byte offset within file
pub struct SourceSpan {           // 12 bytes, Copy
    pub file: FileId,
    pub start: BytePos,
    pub end: BytePos,
}
pub struct LineColumn {
    pub line: u32,    // 1-based
    pub column: u32,  // 1-based, in BYTES
}

pub struct SourceFile {
    pub id: FileId,
    pub path: PathBuf,
    pub source: String,
    line_offsets: Vec<BytePos>,   // precomputed
}

impl SourceFile {
    pub fn line_col(&self, pos: BytePos) -> Option<LineColumn>;  // binary search
}

pub struct SourceManager {
    files: HashMap<FileId, SourceFile>,
}
```

- **Spans are byte offsets** — ليست character offsets
- `SourceSpan::combine()` متاحة لدمج spans
- `SpanFactory` trait للـ parser
- `SourceSpan::UNKNOWN` sentinel للـ compiler-synthesized nodes

### 2.3 Diagnostics System ✅

نظام غني ومتعدد الطبقات:

| المكوّن | الملف | الدور |
|---------|-------|-------|
| `Diagnostic` | `diagnostic.rs` | الوحدة الأساسية: ErrorCode + Severity + Span + Labels |
| `DiagnosticCollector` | `diagnostic_collector.rs` | تجميع مركزي عبر مراحل الترجمة |
| `DiagnosticRenderer` | `diagnostic_renderer.rs` | عرض CLI/JSON/HTML |
| `ErrorExplainer` | `diagnostic_explainer.rs` | شروحات مفصلة بـ Markdown لكل error code |
| `ErrorReporter` | `error_reporter.rs` | نظام موازي (legacy) يطبع مباشرة بالعربية |
| `RecoveryManager` | `error_recovery.rs` | إدارة الاستمرار بعد الأخطاء |

```rust
// Severity levels
pub enum Severity { Error, Warning, Note, Help }

// Diagnostic with location
pub struct Diagnostic {
    error_code: ErrorCode,
    severity: Severity,
    message: String,
    primary_span: Option<Span>,
    labels: Vec<Label>,        // secondary annotations with spans
    notes: Vec<String>,
    suggestions: Vec<Suggestion>,
    category: DiagnosticCategory,
}
```

> [!IMPORTANT]
> Error codes documented in `DIAGNOSTICS_SPEC.md` — E1xx (Lexer), E2xx (Parser), E3xx (Semantic), E4xx (Ownership)

### 2.4 Parser Recovery ✅

```rust
// src/error_recovery.rs
pub enum RecoveryStrategy {
    Skip,             // skip current token
    InsertSynthetic,  // insert synthetic token
    Replace,          // replace erroneous token
    Synchronize,      // sync to known point
    BestEffort,       // continue best-effort
}

pub struct RecoveryContext {
    pub max_errors: usize,    // default: 100
    pub error_count: usize,
    pub strategy: RecoveryStrategy,
    pub continue_on_error: bool,
}
```

- Parser uses `ProgressGuard` to prevent infinite loops on malformed input
- Syncs on statement boundaries (keywords: `اذا`, `بينما`, `هيكل`, `دالة`)
- **Can produce partial ASTs for incomplete code** ✅

### 2.5 Symbol System ✅

```rust
// src/symbol_identity.rs
pub struct SymbolId(u32);        // canonical identity
pub enum SymbolKind { Type, Trait, Function, Constant, Module, Package }
pub struct SymbolEntry {
    id: SymbolId,
    name: String,
    kind: SymbolKind,
    parent: Option<SymbolId>,
}
pub struct CanonicalSymbolTable { ... }

// src/variable_id.rs
pub struct VariableId(u32);
pub struct VariableInfo {
    variable_id: VariableId,
    symbol_id: SymbolId,
    type_id: TypeId,
    scope: ScopeId,
    span: SpanId,
    declaration: NodeId,
}
```

- **Specialized IDs**: `TraitId`, `FunctionId`, `TypeId`, `ConstantId` — all wrappers over `SymbolId`
- Resolution: `NameResolver` converts strings → `SymbolId`
- Registries: `SymbolFunctionRegistry`, `SymbolTypeRegistry`, `SymbolTraitRegistry`

### 2.6 Type System ✅

```rust
// src/semantic/mod.rs
pub enum ShahinType {
    // Primitives
    Number, Float, Int32, Boolean, Char, Str, Void,
    // Compound
    Struct { name, fields },
    Enum { name, variants },
    Array { element_type },
    Optional { inner_type },
    // References
    Pointer { pointee },
    Ref { referent, mutable, lifetime },
    // Functions
    Function { params, return_type },
    // Generics
    Generic { name, constraints },
    TypeVar { id },
    // ...
}
```

### 2.7 AST Nodes (Arena-Based)

```rust
// src/ast_arena.rs — Node enum
Node::Program { statements, span }
Node::FunctionDeclaration { name, params, return_type, body, span }
Node::StructDeclaration { name, fields, span }
Node::EnumDeclaration { name, variants, span }
Node::LetStatement { name, type_annotation, value, span }
Node::ConditionalExpression { condition, consequence, alternative, span }
Node::LoopExpression { kind, body, span }
// ... all carry SpanId
```

### 2.8 Incremental Compilation ✅ (Partial)

```rust
// src/incremental.rs
pub struct IncrementalCompiler {
    cache: CompilationCache,     // saved to target/cache/incremental_cache.json
    dependency_graph: DependencyGraph,
}
```

File-level granularity using MD5 hashes. Not yet suitable for character-level re-analysis needed by LSP.

### 2.9 Module System ✅

```rust
// Module identity (src/module_identity.rs)
pub struct ModuleId(SymbolId);

// Module graph with cycle detection (src/module_graph.rs)
pub struct ModuleGraph { nodes: HashMap<ModuleId, ...> }

// Import resolution (src/import_resolver.rs)
pub struct ImportResolver { ... }
```

### 2.10 Existing LSP Server

| Feature | Implementation | Real Compiler Integration? |
|---------|---------------|---------------------------|
| Document Sync | ✅ Full sync | N/A |
| Completion | ✅ Hardcoded keywords | ❌ No AST/Symbol |
| Hover | ✅ Hardcoded keywords | ❌ No type info |
| Go to Definition | ⚠️ Stub (`None`) | ❌ |
| Document Symbols | ✅ Regex-based | ❌ No AST |
| Formatting | ✅ Brace-based indent | ❌ No AST |
| Diagnostics | ⚠️ `analyze_document` returns `[]` | ❌ **Critical gap** |
| Semantic Tokens | ⚠️ Declared, not implemented | ❌ |
| Code Actions | ✅ QuickFix from diagnostics | ⚠️ No diagnostics to act on |

---

## 3. Missing APIs

### 3.1 Critical Missing — Must Build Before LSP

| # | API | الوصف | الأولوية |
|---|-----|-------|----------|
| M1 | `check_document(source, file_id) → AnalysisResult` | دالة واحدة تعيد (AST + Diagnostics + Symbols + Types) | **P0** |
| M2 | `AnalysisResult` struct | يجمع كل نتائج التحليل في بنية واحدة | **P0** |
| M3 | `span_to_lsp_range(span, source) → lsp_types::Range` | تحويل BytePos → UTF-16 offset (LSP protocol) | **P0** |
| M4 | `find_symbol_at(position) → Option<Symbol>` | البحث عن symbol عند موقع المؤشر | **P0** |
| M5 | `get_symbol_definition(symbol) → Location` | إيجاد موقع تعريف symbol | **P0** |
| M6 | `get_type_at(position) → Option<ShahinType>` | نوع expression عند موقع معين | **P1** |
| M7 | `get_completions_at(position) → Vec<CompletionItem>` | اقتراحات completion بناءً على scope/type | **P1** |
| M8 | `get_document_symbols() → Vec<DocumentSymbol>` | رموز الملف من AST | **P1** |
| M9 | `format_source(source) → String` | AST-aware formatting | **P2** |

### 3.2 Important Missing — Adapter Layer

| # | API | الوصف |
|---|-----|-------|
| A1 | `ShahinWorkspace` | إدارة ملفات مفتوحة + إعادة التحليل |
| A2 | `ShahinDocument` | يمثل ملف مفتوح + آخر analysis result |
| A3 | `ShahinAnalysis` | يغلّف pipeline call + caching |
| A4 | Unicode column adapter | BytePos → UTF-16 code units (LSP requirement) |

---

## 4. Compiler → LSP Integration Points

### 4.1 Best Integration Point ⭐

```
                     ┌─────────────────────────────┐
                     │     ShahinWorkspace          │
                     │  (new adapter layer)         │
                     │                              │
                     │  documents: HashMap<Uri, Doc>│
                     │  analysis_cache: HashMap<...>│
                     └──────────┬───────────────────┘
                                │
                                │ calls
                                ▼
                     ┌─────────────────────────────┐
                     │     check() pipeline         │
                     │                              │
                     │  Lexer → Parser → Normalize  │
                     │       → Semantic             │
                     │       → Arena + SemanticArena│
                     └──────────┬───────────────────┘
                                │
                                │ returns
                                ▼
                     ┌─────────────────────────────┐
                     │     AnalysisResult           │
                     │                              │
                     │  ast: Arena<Node>            │
                     │  diagnostics: Vec<Diagnostic>│
                     │  symbols: CanonicalSymbolTable│
                     │  variables: VariableTable    │
                     │  types: TypeRegistry         │
                     │  source_manager: SourceManager│
                     └─────────────────────────────┘
```

### 4.2 Integration Strategy

1. **لا نعدل `check()`** — ننشئ `check_for_lsp()` جديدة تعيد `AnalysisResult` بدلاً من strings
2. **نستعمل الـ compiler الحقيقي** — لا parser ثاني
3. **نبني adapter layer** رقيقة بين `AnalysisResult` وبروتوكول LSP
4. **نحترم الـ dual AST** — نستعمل Arena AST لأنه يملك `NodeId` و `SpanId`

### 4.3 Recommended Architecture

```
LSP Request (JSON-RPC)
        │
        ▼
  LspServer (existing, enhanced)
        │
        ▼
  ShahinWorkspace
        │
        ├── document_opened(uri, text)
        ├── document_changed(uri, text)
        ├── document_closed(uri)
        │
        ▼
  ShahinDocument
        │
        ├── analyze() → AnalysisResult
        │      └── Lexer → Parser → Semantic → Arena
        │
        ├── diagnostics() → Vec<lsp_types::Diagnostic>
        ├── symbol_at(pos) → Option<SymbolInfo>
        ├── definition_of(symbol) → Option<Location>
        ├── hover_at(pos) → Option<HoverInfo>
        ├── completions_at(pos) → Vec<CompletionItem>
        ├── document_symbols() → Vec<DocumentSymbol>
        └── format() → Vec<TextEdit>
```

---

## 5. Risks

### 5.1 Critical Risks 🔴

| # | الخطر | التأثير | الحل المقترح |
|---|------|--------|-------------|
| R1 | **BytePos columns vs UTF-16** | LSP يستخدم UTF-16 code units للأعمدة. الـ compiler يستخدم byte offsets. Arabic chars = 2-4 bytes UTF-8 = 1 code unit UTF-16. **كل range ستكون خاطئة.** | بناء `byte_to_utf16_col()` adapter |
| R2 | **`check()` returns strings only** | لا يمكن الوصول لـ AST/Symbols/Types من الـ API الحالي | بناء `check_for_lsp()` تعيد `AnalysisResult` |
| R3 | **Dual AST confusion** | أي AST نستعمل؟ Legacy أم Arena؟ | Arena AST (لديه NodeId/SpanId) |
| R4 | **Parser recovery quality** | Parser يعيد partial AST لكن الجودة غير معروفة مع Arabic mixed text | اختبار مكثف مع fixtures عربية |

### 5.2 Medium Risks 🟡

| # | الخطر | التأثير | الحل المقترح |
|---|------|--------|-------------|
| R5 | `DiagnosticCollector` vs `ErrorReporter` | نظامان متوازيان للأخطاء — أيهما نستعمل؟ | `DiagnosticCollector` (structured) |
| R6 | No character-level incremental | كل تعديل يعيد تحليل الملف كاملاً | مقبول كبداية، salsa/incremental لاحقاً |
| R7 | `SourceManager` not shared cleanly | `check()` ينشئ `FileId` جديد كل مرة | LSP يدير `SourceManager` خاص به |
| R8 | Arena AST still under development | `SemanticArena` diagnostics لا تفشّل الترجمة حالياً | استعمال Legacy semantic + Arena للرموز |

### 5.3 Low Risks 🟢

| # | الخطر | التأثير |
|---|------|--------|
| R9 | Tauri IDE قد يتعارض | الـ Tauri IDE مستقل تماماً، لا تعارض |
| R10 | `lsp-types = "0.95"` in Cargo.toml | الـ dependency موجودة بالفعل ✅ |

---

## 6. Arabic / RTL Specific Findings

### 6.1 Current State

| الجانب | الحالة | التفاصيل |
|--------|--------|----------|
| UTF-8 Source | ✅ | الـ compiler يقرأ source كـ `String` (UTF-8) |
| Arabic Keywords | ✅ | Lexer يدعم `دالة`, `متغير`, `اذا`, etc. |
| Arabic Identifiers | ✅ | Lexer يقبل Unicode identifiers |
| Byte-based Spans | ⚠️ | Spans store byte offsets — correct for compiler, needs adapter for LSP |
| Column Calculation | ⚠️ | `LineColumn.column` is byte-based, not character-based or UTF-16 |
| Span Validation | ✅ | `span_validation.rs` has explicit Arabic/multi-byte audit |

### 6.2 LSP Unicode Challenge

LSP protocol uses **UTF-16 code units** for column positions:

```
"متغير" = 5 Arabic chars
         = 10 bytes UTF-8 (each char = 2 bytes)
         = 5 code units UTF-16 (each char = 1 unit)
```

```
Compiler stores: BytePos(10) for end of "متغير"
LSP needs:       column = 5 (UTF-16 code units)
```

**Required adapter:**
```rust
fn byte_offset_to_utf16_col(source: &str, line_start: BytePos, pos: BytePos) -> u32 {
    let line_text = &source[line_start.as_usize()..pos.as_usize()];
    line_text.encode_utf16().count() as u32
}
```

### 6.3 RTL Rendering

> [!IMPORTANT]
> RTL rendering/cursor/selection هي **مسؤولية المحرر (VS Code/Monaco)**، وليست الـ compiler أو LSP.
> الـ LSP يرسل **logical ranges** فقط.
> يجب **اختبار** أن الـ ranges الصحيحة تُنتج underlines/highlights في المكان الصحيح بصرياً.

---

## 7. Recommended Implementation Plan

### Phase DX-1: LSP Core Adapter Layer

**ملفات جديدة:**
```
src/lsp/
├── mod.rs              // module root
├── workspace.rs        // ShahinWorkspace — document management
├── document.rs         // ShahinDocument — per-file analysis
├── analysis.rs         // AnalysisResult — compiler output bundle
├── unicode.rs          // BytePos ↔ UTF-16 column conversion
└── adapter.rs          // Diagnostic/Symbol → LSP types conversion
```

**ملفات معدّلة:**
```
src/lib.rs              // add check_for_lsp() API
src/lsp_server.rs       // wire to ShahinWorkspace instead of stubs
```

### Phase DX-2: Diagnostics

**ملفات معدّلة:**
```
src/lsp_server.rs       // analyze_document() calls real compiler
src/lsp/adapter.rs      // Diagnostic → lsp_types::Diagnostic
src/lsp/unicode.rs      // SourceSpan → lsp_types::Range
```

### Phase DX-3: Symbol Index

**ملفات جديدة:**
```
src/lsp/symbols.rs      // Unified Symbol abstraction
```

### Phase DX-4–8: Features

كل feature تستعمل `AnalysisResult` + `symbols.rs` + `adapter.rs`.

### Phase DX-9: Formatter

**ملفات جديدة:**
```
src/formatter.rs        // AST-aware formatter
```

### Phase DX-11–12: VS Code Extension

**ملفات جديدة:**
```
editors/
└── vscode/
    ├── package.json
    ├── src/
    │   └── extension.ts
    └── syntaxes/
        └── shahin.tmLanguage.json
```

---

## 8. Files Team 2 Will Add

| الملف | الغرض |
|-------|-------|
| `src/lsp/mod.rs` | LSP adapter module root |
| `src/lsp/workspace.rs` | Document management layer |
| `src/lsp/document.rs` | Per-file analysis wrapper |
| `src/lsp/analysis.rs` | AnalysisResult struct |
| `src/lsp/unicode.rs` | BytePos ↔ UTF-16 conversion |
| `src/lsp/adapter.rs` | Compiler types → LSP types |
| `src/lsp/symbols.rs` | Unified symbol abstraction |
| `src/formatter.rs` | AST-aware source formatter |
| `editors/vscode/package.json` | VS Code extension manifest |
| `editors/vscode/src/extension.ts` | Extension entry point |
| `editors/vscode/syntaxes/shahin.tmLanguage.json` | TextMate grammar |
| `tests/fixtures/lsp/*.sha` | LSP test fixtures |
| `tests/fixtures/arabic_editor/*.sha` | Arabic editing test fixtures |
| `docs/compiler/shahin-arabic-editing.md` | Arabic editing audit report |

---

## 9. Files Team 2 Will Modify

| الملف | التعديل | الخطورة |
|-------|--------|---------|
| `src/lib.rs` | إضافة `pub mod lsp;` + `check_for_lsp()` | 🟢 منخفضة — إضافة فقط |
| `src/lsp_server.rs` | ربط بـ `ShahinWorkspace` بدل stubs | 🟡 متوسطة — إعادة كتابة handlers |
| `Cargo.toml` | إضافة dev-dependencies للـ LSP tests | 🟢 منخفضة |

---

## 10. Potential Conflicts with R3-B.4

### Team 1 Work Zone (R3-B.4 → R3-B.6)

Team 1 يعمل على:
- `src/ownership.rs`
- `src/borrow_check.rs`
- `src/nll.rs`
- `src/polonius.rs`
- `src/region_inference.rs`
- `src/move_tracking.rs`
- `src/drop_elaboration.rs`

### Team 2 Work Zone (DX)

Team 2 يعمل على:
- `src/lsp/` (مجلد جديد — لا تعارض)
- `src/lsp_server.rs` (ملف موجود — Team 1 لا يمسّه)
- `src/lib.rs` (إضافة module + function — تعارض merge بسيط)
- `src/formatter.rs` (ملف جديد — لا تعارض)
- `editors/vscode/` (مجلد جديد — لا تعارض)

### Conflict Assessment

| الملف | احتمال التعارض | التفاصيل |
|-------|---------------|----------|
| `src/lib.rs` | 🟡 منخفض-متوسط | كلا الفريقين يضيفان `pub mod` — merge conflict بسيط |
| `src/semantic_arena.rs` | 🟢 منخفض | Team 2 يقرأ فقط، لا يعدل |
| `Cargo.toml` | 🟡 منخفض-متوسط | كلاهما قد يضيف dependencies |
| الباقي | 🟢 لا تعارض | مجلدات وملفات منفصلة تماماً |

> [!NOTE]
> **لا نحتاج تعديل أي ملف ownership/borrow checker.**
> LSP يستهلك نتائج تحليل الملكية فقط (read-only) — لا يملك state خاص.

---

## 11. Open Questions for Architect

> [!IMPORTANT]
> الأسئلة التالية تحتاج قرار قبل بدء DX-1:

### Q1: أي AST نعتمد عليه؟
- **Legacy AST** (`ast.rs`) — مستقر لكن بدون `NodeId`
- **Arena AST** (`ast_arena.rs`) — لديه `NodeId`/`SpanId` لكن `SemanticArena` لا تفشّل الترجمة بعد

**التوصية:** استخدام Arena AST مع Legacy Semantic diagnostics مؤقتاً.

### Q2: هل نعدل `check()` أم ننشئ API منفصلة؟
**التوصية:** ننشئ `check_for_lsp()` منفصلة تعيد `AnalysisResult` struct.

### Q3: هل نبقي `lsp_server.rs` في `src/` أم ننقله؟
**التوصية:** نبقيه في `src/lsp_server.rs` ونضيف `src/lsp/` module للـ adapter layer.

### Q4: أين نضع VS Code Extension؟
- خيار أ: `editors/vscode/` (مفصول)
- خيار ب: `shahin_ide/vscode/` (بجانب Tauri IDE)
- خيار ج: `tools/shahin-vscode/`

**التوصية:** `editors/vscode/` — مفصول عن Tauri IDE.

---

## 12. Summary & Next Steps

```
✅ Compiler frontend يعمل بدون LLVM (check() API)
✅ Span system موجود (byte-based, مع line/col conversion)
✅ Diagnostics system غني (structured, with error codes)
✅ Parser recovery موجودة (partial ASTs possible)
✅ Symbol identity system موجود (SymbolId + registries)
✅ Type system غني (ShahinType enum)
✅ lsp-types dependency موجودة في Cargo.toml
✅ LSP server هيكل موجود (يحتاج ربط حقيقي)

⚠️ check() تعيد strings فقط — تحتاج API جديدة
⚠️ Column positions byte-based — تحتاج UTF-16 adapter
⚠️ Dual AST system — تحتاج قرار أيهما للـ LSP
⚠️ لا يوجد character-level incremental — مقبول مبدئياً

❌ لا يوجد ربط حقيقي بين LSP و compiler
❌ لا يوجد symbol lookup by position
❌ لا يوجد AST-aware formatter
❌ لا يوجد VS Code extension
❌ لا توجد Arabic editing tests
```

**التوصية:** الموافقة على الخطة وبدء DX-1 (LSP Core Adapter Layer) فوراً.

الأساس متين — الـ compiler يملك كل الأجزاء المطلوبة، ينقصنا فقط **طبقة ربط** بينها وبين LSP.
