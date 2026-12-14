# AST — Specification (AST-1)

## Overview

The Shahin AST is an **arena-allocated, ID-indexed** tree. All nodes live in a flat `Arena<Node>` array. Parent-child relationships are stored as `NodeId` fields. All identifiers are interned via `InternPool`. Spans are mandatory and stored in a side `SpanTable`.

## Phase Plan

AST-1 is delivered in four phases:

### Phase 1 — Arena + NodeId + InternPool *(current)*
- Add `Arena<Node>` type (a `Vec<Node>` with `NodeId` handles).
- Add `InternPool` (string interning, returns `SymbolId`).
- Add `SpanTable` (span storage, returns `SpanId`).
- Add `Node` enum with variants for every AST node type.
- **Old AST lives alongside new AST.** Parse with both systems in parallel.
- All 594 tests must continue to pass.

### Phase 2 — Parser produces NodeId
- Rewrite Parser to push into `Arena<Node>` instead of building `Box<dyn Statement>`.
- `parse_program()` returns `(Arena<Node>, NodeId)` — the arena + root node ID.
- `Statement`/`Expression` trait objects are **not used** in new output.
- Normalizer and Validator are updated to work with `NodeId`.
- Old `Box<dyn Statement>` API is marked `#[deprecated]`.

### Phase 3 — Remove old AST
- Delete `Statement`, `Expression`, `Node` traits.
- Delete all concrete types (`LetStatement`, `Identifier`, `InfixExpression`, etc.).
- `Visitor` and `Serializer` are rewritten for `Arena<Node>`.
- Semantic analyzer is ported to `Arena<Node>` + TypeMap.

### Phase 4 — Cleanup
- Remove deprecated code.
- Rename types for consistency.
- Finalize public API.
- Update all documentation.

## Node Enum

```rust
enum Node {
    // --- Program ---
    Program { statements: Vec<NodeId>, span: SpanId },

    // --- Statements ---
    ExpressionStatement { expression: NodeId, span: SpanId },
    LetStatement { name: SymbolId, value: NodeId, mutable: bool, span: SpanId },
    ConstStatement { name: SymbolId, value: NodeId, span: SpanId },
    ReturnStatement { value: Option<NodeId>, span: SpanId },
    IfStatement { condition: NodeId, consequence: NodeId, alternative: Option<NodeId>, span: SpanId },
    WhileStatement { condition: NodeId, body: NodeId, span: SpanId },
    ForStatement { variable: NodeId, iterable: NodeId, end: NodeId, body: NodeId, span: SpanId },
    CStyleForStatement { init: Option<NodeId>, condition: Option<NodeId>, update: Option<NodeId>, body: NodeId, span: SpanId },
    BlockStatement { statements: Vec<NodeId>, span: SpanId },
    BreakStatement { span: SpanId },
    ContinueStatement { span: SpanId },
    ImportStatement { module: SymbolId, alias: Option<SymbolId>, span: SpanId },
    ExternStatement { name: SymbolId, params: Vec<NodeId>, return_type: NodeId, span: SpanId },

    // --- Expressions ---
    Identifier { name: SymbolId, span: SpanId },
    NumberLiteral { value: i64, span: SpanId },
    FloatLiteral { value: f64, span: SpanId },
    StringLiteral { value: SymbolId, span: SpanId },
    CharLiteral { value: char, span: SpanId },
    BoolLiteral { value: bool, span: SpanId },
    PrefixExpression { operator: String, right: NodeId, span: SpanId },
    InfixExpression { left: NodeId, operator: String, right: NodeId, span: SpanId },
    CallExpression { function: NodeId, arguments: Vec<NodeId>, span: SpanId },
    IndexExpression { left: NodeId, index: NodeId, span: SpanId },
    ArrayLiteral { elements: Vec<NodeId>, span: SpanId },
    MapLiteral { pairs: Vec<(NodeId, NodeId)>, span: SpanId },
    FunctionLiteral { params: Vec<NodeId>, body: NodeId, return_type: Option<NodeId>, span: SpanId },
    IfExpression { condition: NodeId, consequence: NodeId, alternative: Option<NodeId>, span: SpanId },
    MatchExpression { value: NodeId, arms: Vec<NodeId>, span: SpanId },
    StructLiteral { name: SymbolId, fields: Vec<(SymbolId, NodeId)>, span: SpanId },

    // --- Types ---
    TypeAnnotation { name: SymbolId, params: Vec<NodeId>, span: SpanId },
    FunctionType { params: Vec<NodeId>, return_type: NodeId, span: SpanId },
    GenericType { name: SymbolId, bounds: Vec<NodeId>, span: SpanId },

    // --- Patterns ---
    PatternIdentifier { name: SymbolId, span: SpanId },
    PatternLiteral { value: NodeId, span: SpanId },
    PatternWildcard { span: SpanId },
    PatternStruct { name: SymbolId, fields: Vec<(SymbolId, NodeId)>, rest: bool, span: SpanId },
    PatternEnum { name: SymbolId, variant: SymbolId, args: Vec<NodeId>, span: SpanId },
    PatternOr { patterns: Vec<NodeId>, span: SpanId },
    PatternRange { low: NodeId, high: NodeId, span: SpanId },

    // --- Declarations ---
    FunctionDeclaration {
        name: SymbolId,
        params: Vec<NodeId>,
        return_type: Option<NodeId>,
        body: NodeId,
        is_public: bool,
        is_async: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    StructDeclaration {
        name: SymbolId,
        fields: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    EnumDeclaration {
        name: SymbolId,
        variants: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    TraitDeclaration {
        name: SymbolId,
        methods: Vec<NodeId>,
        bounds: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
    },
    ImplDeclaration {
        type_name: NodeId,
        trait_name: Option<NodeId>,
        methods: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
    },
    TypeAliasDeclaration {
        name: SymbolId,
        underlying: NodeId,
        is_public: bool,
        span: SpanId,
    },

    // --- Parameters / Fields / Variants ---
    FunctionParameter {
        name: SymbolId,
        type_annotation: Option<NodeId>,
        mutable: bool,
        span: SpanId,
    },
    StructField {
        name: SymbolId,
        type_annotation: NodeId,
        is_public: bool,
        span: SpanId,
    },
    EnumVariant {
        name: SymbolId,
        fields: Vec<NodeId>,
        span: SpanId,
    },
    TraitMethod {
        name: SymbolId,
        params: Vec<NodeId>,
        return_type: Option<NodeId>,
        default_body: Option<NodeId>,
        span: SpanId,
    },
    MatchArm {
        pattern: NodeId,
        guard: Option<NodeId>,
        body: NodeId,
        span: SpanId,
    },
}
```

## InternPool

```rust
struct InternPool {
    strings: Vec<String>,
    lookup: HashMap<String, SymbolId>,
}

impl InternPool {
    fn intern(&mut self, s: &str) -> SymbolId;
    fn get(&self, id: SymbolId) -> &str;
    fn interned_count(&self) -> usize;
}
```

- `SymbolId` is a newtype `usize` index.
- All `Identifier` nodes store `SymbolId`, not `String`.
- The Parser interns every identifier string it encounters.
- The `Lexer` does NOT intern — it produces raw `String` tokens.
- The `SemanticAnalyzer` may intern additional strings (module paths, etc.).

## Arena

```rust
struct Arena<T> {
    nodes: Vec<T>,
}

impl<T> Arena<T> {
    fn alloc(&mut self, node: T) -> NodeId;
    fn get(&self, id: NodeId) -> &T;
    fn get_mut(&mut self, id: NodeId) -> &mut T;  // restricted to Phase 1 only
    fn len(&self) -> usize;
}
```

- `NodeId` is a newtype `usize` index.
- `Arena<Node>` owns all nodes.
- `get_mut` is available in Phase 1 for migration; removed in Phase 3 (AST becomes immutable).
- Parent-child relationships use `NodeId` fields:
  - `BlockStatement.statements: Vec<NodeId>`
  - `CallExpression.function: NodeId`, `CallExpression.arguments: Vec<NodeId>`
  - etc.

## Parent Tracking

- `parent: NodeId` is a field in every Node variant (0 = no parent = root).
- Set **only** by `push_child(arena, parent_id, child_id)`.
- No setter for `parent` exists outside of `push_child`.
- This enables upward traversal for Name Resolution without complex state.

## Span

- `SpanId` is a newtype `usize` index into `SpanTable`.
- Every Node variant includes `span: SpanId`.
- No `Option<Span>` — spans are mandatory.
- SpanTable stores `(start_line, start_column, end_line, end_column, file_id)`.

## TypeMap (Semantic side-map)

```rust
struct TypeMap {
    types: Vec<ResolvedType>,
    node_types: HashMap<NodeId, TypeId>,
}
```

- Lives in the Semantic Analyzer, not in the AST.
- `TypeId` is a newtype `usize`.
- Phase 2 of Semantic fills `node_types` with resolved types.
- Other side-maps follow the same pattern:
  - `SymbolMap: NodeId → ScopeId`
  - `OwnershipMap: NodeId → OwnershipState`
  - `ConstValueMap: NodeId → MirConstant`

## Migration Strategy

### Phase 1 — Parallel Construction

```rust
// Old way (still works):
let program: Program = parser.parse_program();

// New way (alongside):
let arena: Arena<Node> = parser.parse_program_arena();
```

All 594 tests continue to pass during this phase.

### Phase 2 — New Parser Output

```rust
// Old: deprecated
let program: Program = parser.parse_program();

// New: default
let (arena, root_id) = parser.parse_program_to_arena();
```

### Phase 3 — Old Removed

```rust
// Only:
let (arena, root_id) = parser.parse_program_to_arena();
```

All code uses `NodeId` and `Arena<Node>`.
