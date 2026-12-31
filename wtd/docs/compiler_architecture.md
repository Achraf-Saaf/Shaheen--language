# Shahin Compiler Architecture

## Compiler Pipeline

```
Source Files
    ↓
Lexer — produces Token + SourceSpan (BytePos start/end)
    ↓
Parser — propagates spans from tokens, never computes locations
    ↓
AST — every node carries SourceSpan
    ↓
Semantic (2 passes) — reads node.span() / token.span(), never Span::new(...)
    ↓
Ownership — receives SourceSpan, knows nothing about SourceManager/BytePos/FileId
    ↓
MIR
    ↓
Codegen (LLVM IR)
    ↓
Executable
```

## Cardinal Rules

| # | Rule | Violation = |
|---|------|-------------|
| 1 | **SourceManager is the single source of truth** for all byte→line/column conversion | Technical Debt |
| 2 | **The Parser never computes source locations** — it only propagates spans from lexer tokens | Bug |
| 3 | **Semantic never creates `Span::new(...)`** — it reads `expr.span()`, `stmt.span()`, `token.span()` | Bug |
| 4 | **Ownership never sees `SourceManager` or `BytePos`** — it receives only `SourceSpan` | Architectural violation |
| 5 | **Diagnostics never calculate line/column/substring** — they call `SourceManager.display(span)` | Technical Debt |

## Ownership Architecture

- `FunctionOwnershipSignature` is the **single source of truth** for all ownership decisions (borrow vs. move per parameter).
- There are **zero fallback paths** — every function call resolves ownership exclusively through its registered signature.
- All callable entities follow the **same mechanism**:
  - User-defined functions
  - Extern (FFI) functions
  - Built-in functions
  - Closures (anonymous functions assigned to variables)
- Signatures are registered during **Pass 1** of semantic analysis and consumed during **Pass 2** at every call site.
- A `SignatureValidator` runs after Pass 1 to guarantee 100% coverage; a missing signature is a compiler-internal error (C10001), not a user-facing diagnostic.

## SourceManager

`SourceManager` owns all source text and provides:

| Concept | Role |
|---------|------|
| `SourceFile` | A single file's text + precomputed line offsets |
| `FileId(u32)` | Opaque handle (atomic counter) identifying a source file |
| `BytePos(u32)` | Absolute byte offset within a `SourceFile` |
| `SourceSpan { file, start, end }` | Range anchored to a `FileId`; `Copy` (12 bytes) |
| `LineColumn { line, column }` | 1-based human-readable position |

Key API:
- `source_manager.line_col(span) → LineColumn`
- `source_manager.snippet(span) → &str`
- `source_manager.line_text(span) → &str`
- `source_manager.display(span) → "file.sha:15:8\n15 | code\n        ^"`

## Diagnostics Flow

```
Lexer / Parser / Semantic / Ownership / MIR
    ↓
Diagnostic { code, message, span: SourceSpan, help, note }
    ↓
source_manager.display(span)  ← the ONLY place that computes lines
    ↓
Terminal
```

## Migration Roadmap

| Phase | Task | Status |
|-------|------|--------|
| 0 | Ownership Rewrite (signature-only, zero fallback) | ✅ |
| 1 | Signature Validator (post-Pass 1 coverage check) | ✅ |
| 2 | SourceManager (FileId, BytePos, SourceSpan, SourceFile) | ✅ |
| 3 | **AST Span Migration** — make every AST node carry SourceSpan | 🔜 |
| 4 | Diagnostics Rewrite — use SourceManager.display(span) for all errors | ⏳ |
| 5 | Stdlib Reflection — derive signatures from stdlib.sha | ⏳ |
| 6 | Module System & Imports — SourceManager manages real multi-file projects | ⏳ |
| 7 | Incremental Compilation — FileId-based caching for editor/LSP | ⏳ |

---

# Phase 3 — AST Span Migration

## Goal

Eliminate all dependency on `current_line` and `ast::Span(line,column)`. Every AST node, token, and diagnostic location uses `SourceSpan` backed by `SourceManager`.

## Architecture Decision: NO `Option<SourceSpan>`

Every AST node carries `pub span: SourceSpan` (NOT `Option<SourceSpan>`).
- `Option` forces `.unwrap()` / `.unwrap_or()` / `if let Some(span)` across all consumers
- Use `SourceSpan::UNKNOWN` (`BytePos(0), BytePos(0), FileId(0)`) as sentinel for compiler-synthesized nodes

## Acceptance Criteria (objective, grep-based)

1. `grep -r "Span::new" src/` → 0 (Phase 3.5 target)
2. `grep -r "current_line" src/` → 0 (Phase 3.5 target)
3. `grep -r "token\.line\|token\.column" src/` → 0
4. All existing tests pass (0 failures)
5. 7+ new SourceSpan tests added
6. No `Option<SourceSpan>` anywhere in AST nodes

## Phase 3.0 — Inventory ✅

Complete at `docs/span_migration_inventory.md`.

## Phase 3.1 — Compatibility Layer (revised)

**6 milestones — Span::new: 25 → ≤10**

1. Add `SourceSpan::UNKNOWN` sentinel (restricted — must never reach Diagnostics/MIR)
2. Add `debug_assert!` guards in `SourceManager::display/snippet/line_col`
3. Add `SpanFactory` trait (Parser injects trait, not raw SourceManager)
4. Add `pub span: SourceSpan` to ALL 71 nodes (59 + 12 helpers) — group operation, last field
5. Parser fills `span` via `SpanFactory::make_span(pos, pos)` and `SourceSpan::combine()`
6. Replace `Span::new(self.current_line, 1)` in semantic.rs → `node.span.into()` (4 incremental commits)

Target: `Span::new` reduced from 25 → ≤10.

### SpanFactory trait (decouple Parser from SourceManager)

```rust
pub trait SpanFactory {
    fn make_span(&self, start: BytePos, end: BytePos) -> SourceSpan;
    fn file_id(&self) -> FileId;
}
```

### UNKNOWN guard rule

```rust
debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked");
```
Placed in: `SourceManager::display()`, `line_col()`, `snippet()`.

## Phase 3.2 — Lexer

```rust
// Before
Token { kind }  // no position info
Lexer { line: usize, column: usize }

// After
struct SpannedToken {
    kind: Token,
    span: SourceSpan,
}
Lexer { position: BytePos }  // single cursor, no line/column
```

- Lexer registers source file with `SourceManager` on init (reuse Parser's FileId).
- Lexer produces `BytePos` start/end for each token.
- `self.line` / `self.column` removed from Lexer struct.
- **`SpannedToken` replaces raw `Token` as the output type.**

## Phase 3.3 — Parser

- Every AST node stores `SourceSpan` (already done in 3.1).
- Parser copies `SpannedToken.span` into the AST node — **never** computes line/column.
- Parser drops its own `SourceManager` reference if Parser-only; Lexer owns it.

**Commandment**: *The Parser never computes source locations. It only propagates spans from lexer tokens.*

## Phase 3.4 — Semantic

- Remove every `Span::new(current_line, ...)` remaining:
  - ~3 synthetic spans in semantic.rs
  - 2 in ownership.rs
  - 1 in ast_to_mir.rs
- Replace with `expr.span()`, `stmt.span()`, `token.span()`.
- `current_line` / `current_column` → `#[deprecated]`.

**Commandment**: *Semantic never creates Span::new(...). It reads spans from the AST.*

## Phase 3.5 — Cleanup

After ALL tests pass:

- Delete `ast::Span` and `ast::Position` completely.
- Delete all `current_line` / `current_column` fields.
- Delete `From<SourceSpan> for Span` bridge.
- Final inventory: `grep -rn "Span::new\|current_line\|current_column" src/` → 0.

## Migration Dashboard

| Metric | 3.0 | 3.1 Target | 3.2 | 3.3 | 3.4 | 3.5 |
|--------|:---:|:-----------:|:---:|:---:|:---:|:---:|
| `Span::new` calls | 25 | **≤10** | ≤10 | ≤10 | ≤5 | **0** |
| `current_line` refs | 33 | 33 | 33 | 33 | ~5 | **0** |
| `Token.line` / `Token.column` | 0 | 0 | **0** | 0 | 0 | 0 |
| `SpannedToken` produced | ✗ | ✗ | **✓** | ✓ | ✓ | ✓ |
| AST nodes w/ `SourceSpan` | 0 | **71** | 71 | 71 | 71 | 71 |
| `UNKNOWN` in normal programs | — | **0** | 0 | 0 | 0 | 0 |

### Final acceptance (grep-based)

After Phase 3.5:
- `grep "current_line" src/` → 0
- `grep "Span::new" src/` → 0  
- `grep "SourceSpan::UNKNOWN" src/` → only in tests + sentinel definition

## Guard: `SourceSpan::UNKNOWN` must NOT leak

```rust
debug_assert!(span != SourceSpan::UNKNOWN, "leaked UNKNOWN span");
```

Required at:
- Semantic analyzer entry points (before using span in error)
- Diagnostic construction (before rendering)
- MIR lowering

Zero cost in release (debug_assert stripped).

## SourceSpan::combine

```rust
impl SourceSpan {
    /// Combine two spans covering the same file into one
    /// that spans from the earliest start to the latest end.
    pub fn combine(a: SourceSpan, b: SourceSpan) -> SourceSpan {
        debug_assert!(a.file == b.file, "combine: mismatched files");
        SourceSpan {
            file: a.file,
            start: min(a.start, b.start),
            end: max(a.end, b.end),
        }
    }
}
```

Used by: BinaryExpression, If, Match, Call, Assignment, Block (hundreds of sites).

## What is FORBIDDEN in this phase

| ❌ | Reason |
|---|--------|
| Rewriting Diagnostics | Phase 4 |
| Touching Ownership | Phase 0/1 is done, no overlap |
| Touching Type System | Separate concern |
| Touching MIR | Separate concern |
| Changing parser logic | Only change what Span type is stored |

## Tests required (7+)

1. Multi-line spans
2. UTF-8 Arabic spans
3. Multi-file spans
4. End-of-file spans
5. Empty spans (start == end)
6. Spans inside comments
7. Spans after blank lines
8. **Regression**: `test_no_current_line_dependency` — verify diagnostics remain correct even when parse order changes (proves dependency on real Span, not `current_line`)

## Phase 3 Progress Dashboard

```
Phase 3 Progress (updated after each sub-phase)

Inventory          ██████████ 100%  ✅
Compatibility      ░░░░░░░░░░   0%  🔜 Phase 3.1 — pub SourceSpan + bridge + Span::new 25→≤10
Lexer              ░░░░░░░░░░   0%  🔜 Phase 3.2 — BytePos cursor, SpannedToken
Parser             ░░░░░░░░░░   0%  🔜 Phase 3.3 — propagate spans to AST
Semantic           ░░░░░░░░░░   0%  🔜 Phase 3.4 — use expr.span(), remove current_line
Cleanup            ░░░░░░░░░░   0%  🔜 Phase 3.5 — delete Span, Position, current_line
```

### Span::new counts (tracked per phase)

| Phase | Target | Actual |
|-------|--------|--------|
| 3.0   | 25     | 25     |
| 3.1   | ≤10    | —      |
| 3.2   | ≤10    | —      |
| 3.3   | ≤10    | —      |
| 3.4   | ≤5     | —      |
| 3.5   | 0      | —      |

## Post-Phase 3 Roadmap

| Phase | Focus |
|-------|-------|
| 4 | **Diagnostics Rewrite** — `SourceManager.display(span)` produces professional error messages with source snippets. No line/column calculation anywhere in diagnostic code. |
| 5 | **Stdlib Reflection** — derive `FunctionOwnershipSignature` from stdlib.sha; remove all hand-written tables. |
| 6 | **Module System & Imports** — SourceManager manages multiple real files; `import` / `استيراد` support. |
| 7 | **Incremental Compilation** — FileId-based caching; LSP-ready architecture. |
