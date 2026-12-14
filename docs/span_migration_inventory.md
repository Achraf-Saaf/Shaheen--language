# Phase 3.0 — Span Migration Inventory

**Date:** 2026-07-11
**Status:** ✅ Complete — ready for Phase 3.1

---

## 1. Span Constructors — `Span::new(`, `Span::from_positions`

### 1.1 Production code — `Span::new(line, col)`

| File | Line | Code | Purpose |
|------|------|------|---------|
| `semantic.rs` | 2094 | `Span::new(self.current_line, 1)` | Fallback span in `add_error()` |
| `semantic.rs` | 2128 | `Span::new(self.current_line, 1)` | Fallback span in `add_ownership_error()` |
| `semantic.rs` | 2168 | `Span::new(self.current_line, 1)` | `add_borrow()` borrow creation |
| `semantic.rs` | 2260 | `Span::new(self.current_line, 1)` | `move_variable()` move marking |
| `semantic.rs` | 2371 | `Span::new(self.current_line, 0)` | Final ownership validation |
| `semantic.rs` | 3455 | `Span::new(0, 0)` | Duplicate discriminant error |
| `semantic.rs` | 3467 | `Span::new(0, 0)` | Conflicting discriminant error |
| `semantic.rs` | 3553 | `Span::new(self.current_line, 1)` | Var decl — non-primitive move |
| `semantic.rs` | 3598 | `Span::new(self.current_line, 1)` | Var decl — register variable |
| `semantic.rs` | 3640 | `Span::new(self.current_line, 1)` | Return statement validation |
| `semantic.rs` | 3883 | `Span::new(self.current_line, 1)` | Function parameter ownership |
| `semantic.rs` | 4091 | `Span::new(self.current_line, 1)` | NLL last-use in identifier |
| `semantic.rs` | 4412 | `Span::new(self.current_line, 1)` | Infix — mutation while borrowed |
| `semantic.rs` | 4500 | `Span::new(current_line, 1)` | Infix — RHS move |
| `semantic.rs` | 4514 | `Span::new(self.current_line, 1)` | Infix — Copy use while borrowed |
| `semantic.rs` | 4718 | `Span::new(current_line, 1)` | Call — borrow argument |
| `semantic.rs` | 4732 | `Span::new(current_line, 1)` | Call — move argument |
| `semantic.rs` | 4747 | `Span::new(end_line, 1)` | Call — end borrows |
| `semantic.rs` | 4925 | `Span::new(self.current_line, 1)` | Loop expression |
| `semantic.rs` | 5348 | `Span::new(self.current_line, 1)` | Reference expression &x |
| `semantic.rs` | 5498 | `Span::new(self.current_line, 1)` | Closure capture |
| `ownership.rs` | 999 | `Span::new(0, 0)` | Dummy end-span for scope lifetimes |
| `ownership.rs` | 3383 | `Span::new(0, 0)` | Dummy `second_borrow` in BorrowConflict |
| `ast_to_mir.rs` | 207 | `Span::new(0, 0)` | Default span for MIR errors |

**Total: 25 production `Span::new(` calls.**

### 1.2 Production code — `Span::from_positions`

| File | Line | Purpose |
|------|------|---------|
| `error_reporter.rs` | 559 | `make_error_at()` — builds span from raw line/col |
| `parser.rs` | 215 | Builds span for parse error diagnostic |

**Total: 2 production `Span::from_positions(` calls.**

### 1.3 Test code — `Span::new(1,1)` (dummy spans)

| File | Count | Pattern |
|------|-------|---------|
| `ownership.rs` | ~50+ | `Span::new(1, 1)` in `#[cfg(test)]` module — all test assertions |
| `advanced_ownership.rs` | 4 | `Span::new(1, 1)` in tests |
| `diagnostic_tests.rs` | 5 | `Span::from_positions(...)` in tests |

**Total: ~60 test `Span::new(` / `from_positions` calls.** These will be handled last (Phase 3.5 cleanup).

---

## 2. `current_line` / `current_column`

### 2.1 `current_line` — only in `semantic.rs`

| Pattern | Count | Lines |
|---------|-------|-------|
| Field declaration `current_line: usize` | 1 | 842 |
| Initialization `= 1` | 1 | 1051 |
| Reset `= 0` | 2 | 2333, 2348 |
| Increment `+= 1` | 2 | 2336, 2350 |
| Read for `Span::new(self.current_line, ...)` | 19 | 2094, 2128, 2168, 2260, 2371, 3553, 3598, 3640, 3883, 4091, 4412, 4514, 4925, 5348, 5498 |
| Read via local snapshot (`let current_line = self.current_line`) | 4 | 4499, 4717, 4731, 4745 |
| Debug `eprintln!(..., self.current_line)` | 4 | 3866, 4023, 4602 (1 commented out), 1 more |

**Total: 33 occurrences** (one field, 30 runtime uses).

### 2.2 `current_column` — 0 occurrences

Not used anywhere in `src/`.

---

## 3. Token Positions

The `Token` enum (in `token.rs`) is a **data-only enum** with no position fields:

```rust
pub enum Token {
    Function, If, Var, While, ...   // keywords
    LBrace, RBrace, Plus, Minus, ... // symbols
    Identifier(String),              // values
    EOF, Illegal(char),              // special
}
```

**`token.line` and `token.column`: 0 occurrences.** The `Lexer` struct has its own `line: usize` and `column: usize` fields that are never stored in tokens.

### Lexer position fields

```rust
struct Lexer {
    position: usize,  // absolute char index (not used for spans)
    line: usize,      // current line (1-based)
    column: usize,    // current column (1-based)
}
```

Used in:
- `read_char()` — increments `line` on `\n`, increments `column` otherwise
- `get_position()` — returns `(position, line, column)` tuple
- Save/restore for `&mut` / `&متحرك` lookahead

**Key insight:** The Lexer tracks line/column for every character read, but **never writes it to tokens**. The position is made available to the Parser via `get_position()`.

---

## 4. AST Nodes — Span Fields

### Current state

**Zero AST nodes carry a `Span` or `SourceSpan` field.** All 62 AST node types carry `pub token: Token` (a plain enum with no position data).

| Count | Pattern |
|-------|---------|
| 59 | `pub token: Token` fields in `ast.rs` |
| 12 | Node types without `token` field (e.g. `FunctionParameter`, `Pattern`) |
| 0 | `pub span: Span`, `pub span: SourceSpan` |

### Architecture Decision: NO `Option<SourceSpan>`

Every AST node will carry `pub span: SourceSpan` (NOT `Option<SourceSpan>`).
Reason: `Option` forces `.unwrap()`, `.unwrap_or()`, `if let Some(span)` across all consumers (Parser/Semantic/Ownership/MIR/Diagnostics), creating technical debt that spreads rapidly.

If a node truly has no source location (e.g. compiler-synthesized), use `SourceSpan::UNKNOWN` (a constant with `BytePos(0), BytePos(0), FileId(0)`).

### 4.1 Full AST Node List — Grouped by Category

#### LITERAL nodes (10) — smallest tokens, single-token spans

| Node | Current | Phase 3.1 | Phase 3.3 |
|------|---------|-----------|-----------|
| `IntegerLiteral` | `pub token: Token` | `+ pub span: SourceSpan` | Parser fills span |
| `FloatLiteral` | `pub token: Token` | same | same |
| `StringLiteral` | `pub token: Token` | same | same |
| `BooleanLiteral` | `pub token: Token` | same | same |
| `SomeExpression` | `pub token: Token` | same | same |
| `NoneExpression` | `pub token: Token` | same | same |
| `NullExpression` | `pub token: Token` | same | same |
| `ArrayLiteral` | `pub token: Token` | same | same |
| `StructLiteral` | `pub token: Token` | same | same |
| `ClosureLiteral` | `pub token: Token` | same | same |

#### EXPRESSION nodes (16) — compound, need start/end span

| Node | Current | Phase 3.1 | Phase 3.3 |
|------|---------|-----------|-----------|
| `Identifier` | `pub token: Token` | `+ pub span: SourceSpan` | Parser fills span |
| `PrefixExpression` | `pub token: Token` | same | same |
| `CastExpression` | `pub token: Token` | same | same |
| `InfixExpression` | `pub token: Token` | same | same |
| `ConditionalExpression` | `pub token: Token` | same | same |
| `IfExpression` | `pub token: Token` | same | same |
| `IfLetExpression` | `pub token: Token` | same | same |
| `WhileLetExpression` | `pub token: Token` | same | same |
| `FunctionLiteral` | `pub token: Token` | same | same |
| `CallExpression` | `pub token: Token` | same | same |
| `IndexExpression` | `pub token: Token` | same | same |
| `SliceExpression` | `pub token: Token` | same | same |
| `MatchExpression` | `pub token: Token` | same | same |
| `EnumConstructor` | `pub token: Token` | same | same |
| `WhileExpression` | `pub token: Token` | same | same |
| `RepeatExpression` | `pub token: Token` | same | same |
| `LoopExpression` | `pub token: Token` | same | same |
| `FieldAccess` | `pub token: Token` | same | same |
| `MethodCall` | `pub token: Token` | same | same |
| `TryCatchExpression` | `pub token: Token` | same | same |
| `ThrowExpression` | `pub token: Token` | same | same |
| `QuestionExpression` | `pub token: Token` | same | same |
| `AwaitExpression` | `pub token: Token` | same | same |
| `BlockExpression` | `pub token: Token` | same | same |
| `ReferenceExpression` | `pub token: Token` | same | same |
| `DereferenceExpression` | `pub token: Token` | same | same |
| `EnumVariantAccess` | `pub token: Token` | same | same |

#### STATEMENT nodes (15) — each wraps one expression or block

| Node | Current | Phase 3.1 | Phase 3.3 |
|------|---------|-----------|-----------|
| `VarStatement` | `pub token: Token` | `+ pub span: SourceSpan` | Parser fills span |
| `ExpressionStatement` | `pub token: Token` | same | same |
| `BlockStatement` | `pub token: Token` | same | same |
| `PrintStatement` | `pub token: Token` | same | same |
| `InputStatement` | `pub token: Token` | same | same |
| `ReturnStatement` | `pub token: Token` | same | same |
| `BreakStatement` | `pub token: Token` | same | same |
| `ContinueStatement` | `pub token: Token` | same | same |
| `UnsafeBlockStatement` | `pub token: Token` | same | same |
| `SwitchStatement` | `pub token: Token` | same | same |
| `ForStatement` | `pub token: Token` | same | same |
| `CForStatement` | `pub token: Token` | same | same |

#### DECLARATION nodes (8) — define names in a scope

| Node | Current | Phase 3.1 | Phase 3.3 |
|------|---------|-----------|-----------|
| `FunctionStatement` | `pub token: Token` | `+ pub span: SourceSpan` | Parser fills span |
| `ExternStatement` | `pub token: Token` | same | same |
| `StructStatement` | `pub token: Token` | same | same |
| `ImplStatement` | `pub token: Token` | same | same |
| `ImplTraitStatement` | `pub token: Token` | same | same |
| `EnumStatement` | `pub token: Token` | same | same |
| `TypeAliasStatement` | `pub token: Token` | same | same |
| `TraitStatement` | `pub token: Token` | same | same |
| `ImportStatement` | `pub token: Token` | same | same |

#### HELPER types (12) — currently have NO token field

| Node | Current | Phase 3.1 |
|------|---------|-----------|
| `FunctionParameter` | `(name, type)` | `+ pub span: SourceSpan` |
| `TypeParameter` | `(name, bound)` | same |
| `ConditionalBranch` | `(condition, consequence)` | same |
| `MatchArm` | `(pattern, body)` | same |
| `Pattern` (enum) | `Pattern::Identifier`, etc. | same |
| `PatternField` | `name + sub_pattern` | same |
| `StructField` | `(name, type)` | same |
| `StructFieldValue` | `(name, value)` | same |
| `EnumField` | `name` | same |
| `EnumVariant` | `(name, fields)` | same |
| `TraitBound` | `name` | same |
| `CapturedVariable` | `(name, mode)` | same |

---

## 5. Diagnostics — Span Usage

### 5.1 `diagnostic_renderer.rs` (heaviest consumer)

| Access pattern | Count | Context |
|----------------|-------|---------|
| `span.start.line` | 7 | Human-readable + JSON + HTML rendering |
| `span.start.column` | 7 | Same |
| `span.end.line` | 2 | Source snippet bounds |
| `span.end.column` | 2 | Caret width |
| **Total** | **14** | All rendering, no logic |

**Replacement:** `SourceManager.display(span)` in Phase 4.

### 5.2 `error_reporter.rs` (legacy reporter)

| Access pattern | Count | Context |
|----------------|-------|---------|
| `span.start.line` | 6 | Location header, source line fetch, next/prev line |
| `span.start.column` | 3 | Caret position, caret width |
| `span.end.column` | 1 | Caret width |
| **Total** | **10** | All rendering, no logic |

**Replacement:** `SourceManager.display(span)` in Phase 4.

### 5.3 `diagnostic.rs`

| Access pattern | Count | Context |
|----------------|-------|---------|
| `.line` / `.column` | 0 | Pure data module (stores Span, never reads positions) |
| `Span::from_positions` | 2 | Test only |

### 5.4 `lsp_server.rs`

| Access pattern | Count | Context |
|----------------|-------|---------|
| `.line` | 3 | LSP protocol — reading client position requests |
| `.lines()` | 3 | Source line iteration for completions |

Note: LSP server uses `line` as a protocol field (from JSON), not `ast::Span`. These are **not** part of the migration.

---

## 6. Ownership — Architectural Review

### 6.1 What ownership.rs imports

| Import | Status |
|--------|--------|
| `crate::ast::Span` | ✅ Uses old Span |
| `crate::ast::CaptureMode` | ✅ OK |
| `SourceManager` | ❌ NOT imported |
| `BytePos` | ❌ NOT imported |
| `FileId` | ❌ NOT imported |
| `SourceSpan` | ❌ NOT imported |

### 6.2 Span field access in ownership.rs (production code)

| Line | Expression | Category |
|------|-----------|----------|
| 1171 | `location.start.line > end_location.end.line` | Lifetime comparison (line-based) |
| 1281 | `last_use_span.start.line > end_location.end.line` | Lifetime comparison |
| 1942 | `location.start.line > last_use.end.line` | NLL check |
| 2212 | `location.start.line < end_loc.start.line` | NLL borrow liveness |
| 2213 | `location.start.line == end_loc.start.line` | NLL borrow liveness (same line) |
| 2214 | `location.start.column <= end_loc.start.column` | NLL borrow liveness (tiebreaker) |
| 2259 | `ref_use.start.line > last_use.start.line` | NLL borrow end computation |

**Architectural verdict:** ownership.rs **does not** violate the rule (it does not know about SourceManager/BytePos/FileId). It uses `ast::Span` for positional comparisons. These comparisons are **line-based** (except one column tiebreaker). In the migration, `Span` will be replaced by `SourceSpan` but ownership will still only compare positions — it doesn't need to know how they're computed.

**Required span changes in ownership.rs:**
- `location.start.line > end_location.end.line` → Replace with byte-based comparison (e.g., `location.start > end_location.end` where both are `BytePos`)
- Two `Span::new(0, 0)` sentinels → Replace with `SourceSpan::dummy()` or wrapped in `Option<SourceSpan>` as `None`

---

## 7. Grep Report — Raw Counts

### 7.1 Project files only (excludes `rust-1.94.1/` and `semantic.rs.bak`)

| Pattern | Count | Files |
|---------|-------|-------|
| `Span::new(` | 25 (production) + ~60 (test) | semantic.rs, ownership.rs, ast_to_mir.rs, advanced_ownership.rs |
| `Span::from_positions(` | 7 (2 production + 5 test) | parser.rs, error_reporter.rs, diagnostic.rs, diagnostic_renderer.rs, diagnostic_tests.rs |
| `current_line` | 33 (1 field + 32 runtime) | semantic.rs (+1 comment in ast.rs) |
| `current_column` | 0 | — |
| `token.line` | 0 | — |
| `token.column` | 0 | — |
| `.start.line` | 15 | diagnostic_renderer.rs, error_reporter.rs, ownership.rs, source_manager.rs |
| `.start.column` | 8 | diagnostic_renderer.rs, error_reporter.rs, source_manager.rs |
| `.end.line` | 3 | diagnostic_renderer.rs, ownership.rs |
| `.end.column` | 5 | diagnostic_renderer.rs, error_reporter.rs |
| `pub token: Token` | 59 | ast.rs (all AST nodes) |
| `SourceSpan` (used) | 0 (except new code) | source_manager.rs, deprecation comment in ast.rs |
| `SourceManager` (used) | 0 (except new code) | source_manager.rs |
| `BytePos` (used) | 0 (except new code) | source_manager.rs |
| `FileId` (used) | 0 (except new code) | source_manager.rs |

### 7.2 Full breakdown by file

| File | `Span::new(` | `current_line` | `.line` access | `.column` access | Has SourceSpan? |
|------|:---:|:---:|:---:|:---:|:---:|
| `semantic.rs` | 21 | 33 | 3 | 0 | No |
| `ownership.rs` | 2 (+ ~50 test) | 0 | 6 | 1 | No |
| `ast_to_mir.rs` | 1 | 0 | 0 | 0 | No |
| `parser.rs` | 0 (1 from_positions) | 0 | 0 | 0 | No |
| `error_reporter.rs` | 0 (1 from_positions) | 0 | 6 | 3 | No |
| `diagnostic_renderer.rs` | 0 | 0 | 7 | 7 | No |
| `diagnostic.rs` | 0 | 0 | 0 | 0 | No |
| `region_inference.rs` | 0 | 0 | 0 | 0 | No |
| `lexer.rs` | 0 | 0 | 0 | 0 | No (has `self.line`/`self.column`) |
| `source_manager.rs` | 0 | 0 | 6 (in tests) | 6 (in tests) | ✅ Home of SourceSpan |

---

## 8. Files Affected — Priority Order

| Priority | File | Phase | Change Summary | Est. Sites |
|----------|------|-------|---------------|------------|
| **P0** | `ast.rs` | 3.1 | Add `Option<SourceSpan>` to all 59+ node types | 62 |
| **P0** | `ast.rs` | 3.1 | Add `Span → SourceSpan` / `SourceSpan → Span` bridge | 2 |
| **P1** | `lexer.rs` | 3.2 | Replace `line`/`column` with `BytePos` cursor; register file in SourceManager | 12 |
| **P1** | `token.rs` | 3.2 | Add `span: SourceSpan` to Token (Token becomes a struct or wrapping enum) | 1 |
| **P2** | `parser.rs` | 3.3 | Propagate `token.span` to AST nodes; remove `get_position()` usage | 60+ |
| **P3** | `semantic.rs` | 3.4 | Replace 21 `Span::new(...)` with `expr.span()`/`stmt.span()`; remove `current_line` | 33 |
| **P4** | `ownership.rs` | 3.4 | Replace 2 `Span::new(0,0)`; replace 7 line-based comparisons with byte-based | 9 |
| **P4** | `ast_to_mir.rs` | 3.4 | Replace 1 `Span::new(0,0)` | 1 |
| **P5** | `error_reporter.rs` | 3.4 | Replace `make_error_at()` with SourceSpan from AST | 1 |
| **P5** | `diagnostic_renderer.rs` | 4 | Replace 14 line/col accesses with `SourceManager.display()` | 14 |
| **P5** | `error_reporter.rs` | 4 | Replace 9 line/col accesses with `SourceManager.display()` | 9 |
| **P6** | All test files | 3.5 | Replace `Span::new(1,1)` with `SourceSpan` equivalents | ~60 |

### Estimated total change sites: ~200

---

## 9. Phase 3.1 Plan (revision)

### Goal
Add `pub span: SourceSpan` to every AST node (NO `Option`). Reduce `Span::new` calls from 25 → ≤10. Give Parser access to SourceManager so it can produce real SourceSpan values from token positions immediately.

### 9.1 Step 1 — SourceSpan::UNKNOWN (restricted) + combine()

**Rules for UNKNOWN:**
- Permitted in: `impl Default`, tests, compiler-synthesized nodes only
- **Forbidden** from reaching: `display()`, `snippet()`, `line_col()`, Diagnostics, MIR, Backend
- Guard: `debug_assert!(span != SourceSpan::UNKNOWN)` before every public API that resolves a span

Add to `source_manager.rs`:
```rust
impl SourceSpan {
    /// Sentinel — only for Default, tests, or compiler-synthesized nodes.
    /// ⚠ Must NEVER reach display/snippet/line_col/Diagnostics/MIR.
    pub const UNKNOWN: SourceSpan = SourceSpan {
        file: FileId(0),
        start: BytePos(0),
        end: BytePos(0),
    };

    /// Combine two spans in the same file into one covering both.
    ///
    /// Examples:
    /// - BinaryExpression `a + b` → combine(a.span, b.span)
    /// - IfStatement `اذا (شرط) { }` → combine(if_token_span, rbrace_span)
    /// - CallExpression `f(a, b)` → combine(lparen_span, rparen_span)
    /// - MatchExpression → combine(match_token_span, last_arm_span)
    /// - Assignment `س = 5` → combine(var_span, value_span)
    /// - Block `{ stmt1; stmt2 }` → combine(lbrace_span, rbrace_span)
    pub fn combine(a: SourceSpan, b: SourceSpan) -> SourceSpan {
        debug_assert!(a.file == b.file, "combine: mismatched files");
        SourceSpan {
            file: a.file,
            start: if a.start < b.start { a.start } else { b.start },
            end: if a.end > b.end { a.end } else { b.end },
        }
    }
}
```

**Guards** (one-time setup, zero runtime cost in release):
```rust
// source_manager.rs
impl SourceManager {
    pub fn display(&self, span: SourceSpan) -> Option<String> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to display");
        // ...
    }
    pub fn line_col(&self, span: SourceSpan) -> Option<LineColumn> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to line_col");
        // ...
    }
    pub fn snippet(&self, span: SourceSpan) -> Option<&str> {
        debug_assert!(span != SourceSpan::UNKNOWN, "UNKNOWN leaked to snippet");
        // ...
    }
}
```

### 9.2 Step 2 — SpanFactory trait (not raw SourceManager)

**Rationale:** Parser should not couple to `SourceManager` directly.
**Solution:** Inject a small trait that only does what Parser needs.

```rust
// parser.rs or source_manager.rs
pub trait SpanFactory {
    fn make_span(&self, start: BytePos, end: BytePos) -> SourceSpan;
    fn file_id(&self) -> FileId;
}

// source_manager.rs
impl SpanFactory for SourceManager {
    fn make_span(&self, start: BytePos, end: BytePos) -> SourceSpan {
        SourceSpan { file: self.file_id, start, end }
    }
    fn file_id(&self) -> FileId { self.file_id }
}
```

Parser struct:
```rust
pub struct Parser<'a> {
    lexer: Lexer<'a>,
    factory: &'a dyn SpanFactory,   // ← injected, not coupled to SourceManager
    // ... existing fields ...
}
```

This lets Parser create `SourceSpan` without knowing about SourceManager internals.
If SourceManager changes later, Parser is unaffected.

### 9.3 Step 3 — Add `pub span: SourceSpan` to ALL AST nodes (group operation)

**Rules:**
- Always `pub span: SourceSpan` — NEVER `Option<SourceSpan>`
- Place as the **last field** of every struct (consistent pattern)
- All 59 nodes with `pub token: Token` + 12 helper types without token = **71 total**

**Add via refactor (one batch edit, not 71 individual edits):**
```rust
// Every node gets this at the end of its field list:
    pub span: crate::source_manager::SourceSpan,
```

**AST consistency rule:**
```
Every node struct:
    pub token: Token,         // existing (59 nodes)
    // ... other fields ...
    pub span: SourceSpan,     // ← new, always last
```

### 9.4 Step 4 — Parser fills SourceSpan

Parser tracks current `BytePos` (from char index) and fills every node:
```rust
fn current_span(&self) -> SourceSpan {
    let pos = BytePos::from_u32(self.lexer.position() as u32);
    self.factory.make_span(pos, pos)
}

// In every Box::new(...):
span: self.current_span(),
```

For compound nodes (expressions with sub-expressions), use `SourceSpan::combine()`:
```rust
// InfixExpression
span: SourceSpan::combine(left.span, right.span),

// BlockStatement
span: SourceSpan::combine(open_brace_span, close_brace_span),
```

### 9.5 Step 5 — Reduce `Span::new` in semantic.rs (incremental commits)

**Commit strategy** (4 commits, not one):

| Commit | File | Sites | New Pattern | Span::new remaining |
|--------|------|-------|-------------|:---:|
| 1 | `semantic.rs` | 8 | `node.span.into()` where node is directly available | 17 |
| 2 | `semantic.rs` | 10 | `node.span.into()` — identifier, infix, call, closure | 7 |
| 3 | `semantic.rs` | 3 | `self.current_span()` — synthetic error spans | 4 |
| 4 | `ownership.rs` + `ast_to_mir.rs` | 3 | `SourceSpan::UNKNOWN` → proper span from AST | 1 |

Each commit: build + test. If regression, it's isolated to one commit's scope.

**Target after Phase 3.1: `Span::new` calls reduced from 25 → ≤10.**

Detailed replacements for semantic.rs (21 sites):

| Line | Current code | Replace with |
|------|-------------|-------------|
| 2094 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 2128 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 2168 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 2260 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 2371 | `Span::new(self.current_line, 0)` | `SourceSpan::UNKNOWN` → Phase 3.4 |
| 3455 | `Span::new(0, 0)` | `SourceSpan::UNKNOWN` |
| 3467 | `Span::new(0, 0)` | `SourceSpan::UNKNOWN` |
| 3553 | `Span::new(self.current_line, 1)` | `expr.span.into()` |
| 3598 | `Span::new(self.current_line, 1)` | `stmt.span.into()` |
| 3640 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 3883 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 4091 | `Span::new(self.current_line, 1)` | `identifier.span.into()` |
| 4412 | `Span::new(self.current_line, 1)` | `expr.span.into()` |
| 4500 | `Span::new(current_line, 1)` | `left.span.into()` or `right.span.into()` |
| 4514 | `Span::new(self.current_line, 1)` | `expr.span.into()` |
| 4718 | `Span::new(current_line, 1)` | `arg.span.into()` |
| 4732 | `Span::new(current_line, 1)` | `arg.span.into()` |
| 4747 | `Span::new(end_line, 1)` | `SourceSpan::combine(first_arg.span, last_arg.span)` |
| 4925 | `Span::new(self.current_line, 1)` | `self.current_span()` |
| 5348 | `Span::new(self.current_line, 1)` | `expr.span.into()` |
| 5498 | `Span::new(self.current_line, 1)` | `closure.span.into()` |

### 9.6 Deprecation status

| Type | Status | Phase to remove |
|------|--------|-----------------|
| `ast::Span` | `#[deprecated]` | 3.5 |
| `ast::Position` | `#[deprecated]` | 3.5 |
| `current_line` (semantic.rs) | Kept but reads reduced | 3.5 |

---

## 10. Progress Dashboard

```
Phase 3 Progress (updated after each sub-phase)

Inventory          ██████████ 100%  ✅
Compatibility      ██████░░░░  60%  🔄 Phase 3.1 (pub SourceSpan + bridge + reduce Span::new)
Lexer              ████░░░░░░  40%  🔜 Phase 3.2 (BytePos cursor, Token.span)
Parser             ████░░░░░░  40%  🔜 Phase 3.3 (propagate spans to AST)
Semantic           ████░░░░░░  40%  🔜 Phase 3.4 (use expr.span(), remove current_line)
Cleanup            ██░░░░░░░░  20%  🔜 Phase 3.5 (delete Span, Position, current_line)
```

### Migration Dashboard (6 metrics)

| Metric | 3.0 | 3.1 Target | 3.2 | 3.3 | 3.4 | 3.5 |
|--------|:---:|:-----------:|:---:|:---:|:---:|:---:|
| `Span::new` calls | 25 | **≤10** | ≤10 | ≤10 | ≤5 | **0** |
| `current_line` refs | 33 | 33 | 33 | 33 | ~5 | **0** |
| `Token.line` / `Token.column` | 0 | 0 | **0** | 0 | 0 | 0 |
| `SpannedToken` produced | 0 | 0 | **✓** | ✓ | ✓ | ✓ |
| AST nodes with `SourceSpan` | 0 | **71** | 71 | 71 | 71 | 71 |
| `UNKNOWN` spans in normal programs | — | **0** | 0 | 0 | 0 | 0 |

Note: `Token.line` / `Token.column` count is 0 because Token is a data-less enum.
The Lexer has `self.line` (mutated in `read_char()`) and `self.get_position()` — those will be tracked separately.

**New metric:** `UNKNOWN spans emitted` — count of diagnostics containing `SourceSpan::UNKNOWN`.
Must always be 0 for normal (non-synthetic) programs.

### Milestones (previous metric)

| Phase | Span::new count | current_line count | Target |
|-------|:---:|:---:|--------|
| 3.0 (Inventory) | 25 | 33 | Baseline |
| **3.1 (Compatibility)** | **≤10** | **33 (no change)** | **Reduce Span::new** |
| 3.2 (Lexer) | ≤10 | 33 | Token carries SourceSpan |
| 3.3 (Parser) | ≤10 | 33 | AST nodes get real spans |
| 3.4 (Semantic) | ≤5 | ~5 | Read from node.span |
| 3.5 (Cleanup) | 0 | 0 | Delete legacy types |

---

## 11. UTF-8 Arabic Tests Required

Because Shahin is an Arabic language, `BytePos` (byte offset) ≠ character count.
These tests must pass before Phase 3.2 is considered complete:

| # | Test | Input | What to verify |
|---|------|-------|---------------|
| 1 | Arabic identifier span | `متغير = 5` | `متغير` span covers correct byte range |
| 2 | Arabic string literal | `اطبع("مرحبا")` | String span matches byte offsets |
| 3 | Arabic multi-byte column | `س = "محمد"` | BytePos + line_col produce correct column (Arabic = 2 bytes/char in UTF-8) |
| 4 | Mixed Arabic/English | `اطبع("hello")` | Both LTR and RTL characters get correct spans |
| 5 | Arabic comment | `// هذا تعليق` | Comment skip doesn't corrupt span of next token |
| 6 | Arabic function call | `اكتب(س)` | Function name + argument spans correct |
| 7 | Long Arabic chain | `س + ص + ع + ك` | Each infix operator's combine() covers correct range |

**Column handling note:** `BytePos` operates on bytes. `line_col` converts to 1-based column.
For Arabic characters (2 bytes in UTF-8), a 4-character Arabic word like `مرحبا` occupies 8 bytes.
Column should reflect byte offset from line start + 1 (not character count).
This is consistent with rustc's approach (`BytePos` in `rustc_span`).

## 12. Final Acceptance Criteria for Phase 3

After Phase 3.5 completes:

```bash
grep -r "current_line" src/ --include="*.rs" | grep -v "rust-1.94.1\|\.bak" | grep -v "^.*\/\/.*"
# → 0 occurrences

grep -r "Span::new" src/ --include="*.rs" | grep -v "rust-1.94.1\|\.bak"
# → 0 occurrences

grep -r "SourceSpan::UNKNOWN" src/ --include="*.rs" | grep -v "rust-1.94.1\|\.bak" | grep -v "#\[test\]\|#[cfg(test)"
# → 0 occurrences (UNKNOWN only in tests and sentinel definition)

grep -r "assert_ne!(span, SourceSpan::UNKNOWN)" src/ --include="*.rs"
# → present in SourceManager::display, line_col, snippet
```

---

## 13. Risk Assessment

| Risk | Probability | Impact | Mitigation |
|------|------------|--------|------------|
| Broken diagnostics during transition | High | Medium | Keep old Span + bridge until Phase 4 |
| Forgotten `current_line` reference | Medium | Low | Phase 3.5 grep check: must return 0 |
| Lexer BytePos off-by-one with UTF-8 | Low | High | Test with Arabic UTF-8 spans before Phase 3.2 |
| Parser propagates wrong span | Medium | Medium | Phase 3.3: add test for span correctness |
| Test code with `Span::new(1,1)` forgotten | Medium | Low | Final grep pass in Phase 3.5 |

---

## 11. Verification

Before moving to Phase 3.1, verify:
- [x] All `Span::new(` calls identified: 25 production + ~60 test
- [x] All `current_line` occurrences identified: 33 in semantic.rs
- [x] All `.line` / `.column` accesses identified: ~23 in 3 files
- [x] All AST node types listed: 59 with `pub token: Token`, 12 without
- [x] Token struct confirmed position-less
- [x] Ownership dependency confirmed clean (no SourceManager)
- [x] All affected files listed with priority
- [ ] Architecture invariants approved (see `docs/compiler_architecture.md`)
