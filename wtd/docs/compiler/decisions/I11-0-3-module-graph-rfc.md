# RFC: I11.0.3 Module Graph Architecture

**Status:** Proposed
**Author:** Compiler Team
**Created:** 2026-08-01
**Related:** ADR-024, INV-MD21/MD22/MD23/MD24

## Summary

This RFC proposes the architecture for Module Graph construction in the Shahin compiler. The Module Graph is responsible for establishing module identity, dependency relationships, and import cycle detection before semantic analysis begins.

## Motivation

Currently, the compiler lacks a canonical module identity system. Modules are identified by file paths, which violates INV-MD1 (Identity Independence) and INV-MD6 (File Independence). This makes the compiler vulnerable to:
- File system changes affecting compilation results
- Inability to detect import cycles early
- Lack of proper module-level visibility control

## Proposed Architecture

### 1. Module Identity

**ModuleId** should be canonical and independent from file layout:

```rust
pub struct ModuleId(pub SymbolId);

pub struct ModuleMetadata {
    pub id: ModuleId,
    pub package_id: PackageId,
    pub name: String,
    pub file_path: Option<String>,  // For diagnostics only
}
```

**Key Principles:**
- ModuleId is allocated from PackageId + ModuleName (not file path)
- File path is optional and only for diagnostics (INV-MD21)
- Renaming/moving files does not change ModuleId

**Example:**
```
Package: std
Modules: collections, io

Result:
  PackageId(1)
  ModuleId(42) for std::collections
  ModuleId(43) for std::io
```

### 2. Module Graph

**ModuleGraph** stores dependency relationships and provides cycle detection:

```rust
pub struct ModuleGraph {
    modules: HashMap<ModuleId, ModuleMetadata>,
    dependencies: HashMap<ModuleId, Vec<ModuleId>>,
}

impl ModuleGraph {
    pub fn add_module(&mut self, metadata: ModuleMetadata) -> Result<(), Error>;
    pub fn add_dependency(&mut self, from: ModuleId, to: ModuleId) -> Result<(), Error>;
    pub fn detect_cycles(&self) -> Result<(), CycleError>;
    pub fn topological_order(&self) -> Result<Vec<ModuleId>, CycleError>;
}
```

**Responsibilities:**
- Store module metadata
- Track import dependencies
- Detect circular imports (INV-MD24)
- Provide topological ordering for compilation

**Example Graph:**
```
app
  +--> utils
  +--> math
        +--> numbers
```

### 3. Import Representation

After import resolution, imports should reference canonical identities:

```rust
pub struct Import {
    pub source_module: ModuleId,
    pub imported_symbol: Option<SymbolId>,
    pub span: Span,
}
```

**Key Principles:**
- Import resolution does not own symbols (INV-MD23)
- Imports link existing ModuleId/SymbolId
- String names only exist before resolution

## Invariants

### INV-MD21: Module Identity Is Independent From File Layout

ModuleId is canonical and independent from file paths. Renaming or moving files does not change ModuleId.

**Verification:**
- Code review: ModuleId allocation uses PackageId + ModuleName, not file path
- `test_module_identity_file_independence`: verifies file rename doesn't change ModuleId
- Module identity persists across file system changes

### INV-MD22: Module Graph Is Built Before Semantic Analysis

Module graph construction and cycle detection complete before semantic analysis begins.

**Verification:**
- Code review: Module graph built in early compilation phase
- `test_module_graph_before_semantic`: verifies graph construction precedes semantic analysis
- Import cycles detected before semantic resolution

### INV-MD23: Import Resolution Does Not Own Symbols

Import resolver only links modules and symbols; it does not own or allocate symbol identities.

**Verification:**
- Code review: ImportResolver uses existing ModuleId/SymbolId, never creates new ones
- `test_import_resolver_no_symbol_ownership`: verifies resolver doesn't own symbols
- Import resolution is lookup-only after identity allocation

### INV-MD24: Import Cycles Are Detected Before Semantic Resolution

Circular import dependencies are detected and reported before semantic analysis starts.

**Verification:**
- Code review: Cycle detection in module graph phase
- `test_import_cycle_detection_before_semantic`: verifies cycles caught early
- ImportCycleError raised before SemanticError

## Compilation Pipeline

After I11.0.3, the compilation pipeline becomes:

```
Filesystem
    |
    ↓
Package Discovery
    |
    ↓
Module Graph Construction
    |
    ↓
Import Resolver
    |
    ↓
Name Resolver
    |
    ↓
Canonical Symbol Table
    |
    ↓
Semantic Analysis
    |
    ↓
Trait Resolution
    |
    ↓
Specialization
    |
    ↓
MIR
```

## Implementation Plan

### Phase 1: Module Identity (module_identity.rs)
- Implement ModuleId as newtype over SymbolId
- Implement ModuleMetadata
- Add module registration in CanonicalSymbolTable
- Tests: identity uniqueness, file independence

### Phase 2: Module Graph (module_graph.rs)
- Implement ModuleGraph structure
- Add dependency tracking
- Implement cycle detection (DFS-based)
- Implement topological ordering
- Tests: cycle detection, determinism, graph ordering

### Phase 3: Integration
- Integrate ModuleGraph into compilation pipeline
- Ensure graph construction before semantic analysis
- Update error handling for ImportCycleError
- Tests: end-to-end module graph construction

## Required Tests

### Test 1: Module Identity Stability
```rust
// Same module name → same ModuleId
let id1 = register_module("std", "collections");
let id2 = register_module("std", "collections");
assert_eq!(id1, id2);
```

### Test 2: File Rename Independence
```rust
// Renaming file doesn't change ModuleId
let id_before = register_module("std", "collections");
// Simulate file rename: collections.sha → list.sha
let id_after = register_module("std", "collections");
assert_eq!(id_before, id_after);
```

### Test 3: Graph Determinism
```rust
// Adding imports in different order produces same graph
let graph1 = build_graph(vec![("A", "B"), ("A", "C")]);
let graph2 = build_graph(vec![("A", "C"), ("A", "B")]);
assert_eq!(graph1.hash(), graph2.hash());
```

### Test 4: Cycle Detection
```rust
// A → B → A should be rejected
let mut graph = ModuleGraph::new();
graph.add_dependency(id_a, id_b);
graph.add_dependency(id_b, id_a);
assert!(graph.detect_cycles().is_err());
```

### Test 5: Unused Package Isolation
```rust
// Adding unused package doesn't affect existing identities
let original_id = register_symbol("foo");
add_unused_package("unused");
let new_id = register_symbol("foo");
assert_eq!(original_id, new_id);
```

## Alternatives Considered

### Alternative 1: File Path-Based Module Identity
**Rejected:** Violates INV-MD1 and INV-MD6. File system changes would affect compilation results.

### Alternative 2: Late Cycle Detection
**Rejected:** Detecting cycles during semantic analysis would produce confusing errors and waste compilation time.

### Alternative 3: Import Resolver Owning Symbols
**Rejected:** Would create duplicate identity allocation and violate INV-MD23.

## Open Questions

1. Should ModuleId be a separate type or reuse SymbolId with Kind::Module?
   - **Proposal:** Reuse SymbolId with Kind::Module for consistency with ADR-024

2. How should the compiler handle circular imports in trait implementations?
   - **Proposal:** Reject all circular imports at module graph level (INV-MD24)

3. Should the module graph be persisted for incremental compilation?
   - **Proposal:** Yes, but this is deferred to a future I11 phase

## References

- ADR-024: Unified Semantic Identity
- INV-MD1: Identity Independence
- INV-MD5: No Circular Dependencies
- INV-MD6: File Independence
- I11.0.2: Registry Migration (completed)
