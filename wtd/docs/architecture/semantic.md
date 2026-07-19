# Semantic Analyzer — Specification

## Overview

The Semantic Analyzer is split into **5 independent phases**. Each phase takes the immutable AST (`&Arena<Node>` + `&InternPool`) and produces one side-map. Phases are ordered by dependency: later phases read maps produced by earlier phases.

```
AST Arena
    │
    ▼
Phase 1: Name Resolution
    │  Produces: ScopeMap, SymbolTable
    ▼
Phase 2: Type Resolution
    │  Produces: TypeMap (Unknown → Concrete)
    ▼
Phase 3: Type Checking
    │  Produces: Vec<Diagnostic>
    ▼
Phase 4: Ownership
    │  Produces: OwnershipMap
    ▼
Phase 5: Const Evaluation
    │  Produces: ConstValueMap
    ▼
    │
    ▼
AST → MIR lowering
```

## Phase 1 — Name Resolution

**Goal**: Assign every name reference to its declaration scope.

**Input**: `&Arena<Node>`, `&InternPool`

**Output**:
- `SymbolTable: HashMap<SymbolId, Vec<Declaration>>` — every symbol maps to its possible declarations (overloads)
- `ScopeMap: HashMap<NodeId, ScopeId>` — every node belongs to a scope
- `ModuleTable: HashMap<SymbolId, ModuleId>` — module resolution

**Algorithm**:
1. Walk the AST top-down, maintaining a `ScopeId` stack.
2. When entering a `BlockStatement`, `FunctionDeclaration`, `StructDeclaration`, etc., create a new scope.
3. When encountering a declaration (`Let`, `Const`, `Function`, `Struct`, `Enum`, `Trait`, `Impl`, `TypeAlias`), register the name in the current scope.
4. When encountering a name reference (`Identifier`), record the current scope context.
5. Resolve `ImportStatement` → `ModuleId` via `ModuleTable`.
6. Report errors for undefined names (soft — continue analysis).

**Scopes**:
- `ScopeId(0)` = global (module-level)
- Child scopes get new IDs
- `ScopeMap` stores parent relationship: `parent: ScopeId`
- Variables, types, and modules live in separate namespaces within each scope.

## Phase 2 — Type Resolution

**Goal**: Assign a concrete `TypeId` to every expression node.

**Input**: `&Arena<Node>`, `&InternPool`, `&ScopeMap`, `&SymbolTable`

**Output**:
- `TypeMap: HashMap<NodeId, TypeId>` — maps nodes to resolved types
- `TypeTable: Vec<ResolvedType>` — all known types

**ResolvedType** (enum):
- `Unknown` — not yet resolved (initial state)
- `Number` — `عدد` (i64)
- `Float` — `رقم` (f64)
- `Str` — `نص` (String)
- `Char` — `حرف` (char)
- `Bool` — `منطق` (bool)
- `Array(Box<ResolvedType>)` — `مصفوفة`
- `Map(Box<ResolvedType>, Box<ResolvedType>)` — `قاموس`
- `Function(Vec<ResolvedType>, Box<ResolvedType>)` — `دالة`
- `Struct(SymbolId, Vec<ResolvedType>)` — named struct with generics
- `Enum(SymbolId, Vec<ResolvedType>)` — named enum with generics
- `TypeVar(SymbolId)` — generic parameter
- `TraitObject(SymbolId)` — `dyn Trait`
- `Never` — `!` (diverging functions)
- `Unit` — `()` (void)

**Algorithm**:
1. First pass: assign initial types to literals and built-in names.
2. Second pass: propagate types through expressions:
   - `InfixExpression`: determine type from operator + operand types.
   - `CallExpression`: resolve function return type.
   - `Identifier`: look up from declaration or scope.
3. Third pass: resolve remaining `Unknown` types (generics, inference).
4. Report type errors (mismatched types, missing methods, etc.).

## Phase 3 — Type Checking

**Goal**: Validate all type constraints in the program.

**Input**: `&Arena<Node>`, `&TypeMap`, `&TypeTable`

**Output**: `Vec<Diagnostic>` — type errors and warnings

**Checks**:
- Assignment type compatibility.
- Function argument types match parameter types.
- Return types match function signature.
- Conditional expressions require `Bool` condition.
- Array index must be `Number`.
- Operator type compatibility (e.g., `+` on `Str` + `Str` is OK, `Str` + `Number` is not).
- Method existence on types.
- Trait implementation completeness.

## Phase 4 — Ownership

**Goal**: Track ownership, moves, and borrows through the program.

**Input**: `&Arena<Node>`, `&TypeMap`, `&TypeTable`, `&ScopeMap`, `&SymbolTable`

**Output**:
- `OwnershipMap: HashMap<NodeId, OwnershipState>`
- `BorrowMap: HashMap<NodeId, Vec<BorrowInfo>>`

**OwnershipState** (per variable at each point):
- `Owned` — variable owns its value
- `Moved` — value has been moved to another variable
- `Borrowed(Vec<Lifetime>)` — value is currently borrowed
- `MutBorrowed` — value is mutably borrowed

**Algorithm**: Based on NLL (Non-Lexical Lifetimes) — see `src/nll.rs` for the Rust implementation reference.

## Phase 5 — Const Evaluation

**Goal**: Evaluate compile-time constant expressions.

**Input**: `&Arena<Node>`, `&TypeMap`, `&InternPool`

**Output**:
- `ConstValueMap: HashMap<NodeId, MirConstant>`

**Evaluatable**:
- Literals: numbers, strings, chars, bools
- Binary operations on literals
- Unary operations on literals
- References to `const` declarations
- Array/struct literals with constant elements

**Non-evaluatable** (leaves `Unknown` in map):
- Function calls (except built-in operators)
- Variable references (non-const)
- I/O operations

## Integration with Old Pipeline (Phase 1-2 Migration)

During migration (Phase 1-2 of AST-1), the Semantic Analyzer operates on **both** the old `Program` and the new `Arena<Node>`:

```rust
// Old (current):
let mut analyzer = SemanticAnalyzer::new();
analyzer.analyze(&program);

// New (alongside):
let mut analyzer = SemanticAnalyzer::new();
analyzer.analyze_arena(&arena, root_id, &intern_pool);
```

In Phase 3 (old AST removed), only the arena-based API remains.

## Error Handling

- All phases produce partial output on error.
- Errors are collected in `Vec<Diagnostic>` and reported together.
- `Diagnostic` includes: `severity` (Error|Warning), `message`, `span: SpanId`, `phase` (1-5).
- No panic on programmer error — always recover and continue.

## Future: Semantic Self-Host

The 5-phase semantic analyzer will eventually be rewritten in Shahin itself (in `compiler/semantic/`). The Rust version serves as the reference implementation and bootstrap compiler.
