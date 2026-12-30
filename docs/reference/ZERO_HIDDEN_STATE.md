# Zero Hidden State

This document defines the Zero Hidden State policy for Shahin, ensuring that every compiler stage depends only on its explicit inputs and not on hidden or global state.

## Principles

### INV-ZHS-01: No Global Mutable State
No global mutable variables exist in the compiler. All state is explicit and scoped.

### INV-ZHS-02: No Thread-Local State
No thread-local variables exist in the compiler. All state is explicit and passed as parameters.

### INV-ZHS-03: No Lazy Mutable State
No lazy initialization with mutable state exists. All initialization is explicit.

### INV-ZHS-04: No Hidden Cache
No hidden caching mechanisms exist. All caching is explicit and controlled.

### INV-ZHS-05: No Hidden Allocator State
Allocator state is deterministic and explicit. No hidden allocator state affects compilation.

## Hidden State Sources Eliminated

### 1. Global Mutable Variables

#### INV-ZHS-06: No `static mut`
- **Eliminated**: `static mut` is not allowed in the compiler
- **Implementation**: All state is passed as parameters
- **Verification**: Compiler rejects `static mut` declarations

#### INV-ZHS-07: No Global State
- **Eliminated**: No global state exists in the compiler
- **Implementation**: All state is explicit and scoped
- **Verification**: Audit for global state

### 2. Thread-Local Variables

#### INV-ZHS-08: No `thread_local`
- **Eliminated**: `thread_local` is not allowed in the compiler
- **Implementation**: All state is passed as parameters
- **Verification**: Compiler rejects `thread_local` declarations

#### INV-ZHS-09: No Thread State
- **Eliminated**: No thread-specific state exists
- **Implementation**: All state is explicit and thread-safe
- **Verification**: Audit for thread-local state

### 3. Lazy Mutable State

#### INV-ZHS-10: No Lazy Initialization with Mutation
- **Eliminated**: Lazy initialization does not create mutable state
- **Implementation**: All initialization is explicit
- **Verification**: Audit for lazy mutable initialization

#### INV-ZHS-11: No Once-Cell with Mutation
- **Eliminated**: `OnceCell` with mutable content is not allowed
- **Implementation**: All initialization is explicit
- **Verification**: Audit for `OnceCell` usage

### 4. Hidden Cache

#### INV-ZHS-12: No Hidden Caching
- **Eliminated**: No hidden caching mechanisms exist
- **Implementation**: All caching is explicit and controlled
- **Verification**: Audit for hidden caches

#### INV-ZHS-13: No Memoization without Control
- **Eliminated**: Memoization is explicit and controlled
- **Implementation**: All memoization is explicit
- **Verification**: Audit for hidden memoization

### 5. Hidden Allocator State

#### INV-ZHS-14: Deterministic Allocator
- **Guarantee**: Allocator state is deterministic
- **Implementation**: Allocator uses deterministic algorithms
- **Verification**: Allocator state is reproducible

#### INV-ZHS-15: No Allocator State Affecting Compilation
- **Eliminated**: Allocator state does not affect compilation output
- **Implementation**: Compilation is independent of allocator state
- **Verification**: Compilation is reproducible regardless of allocator state

## Explicit State Model

### 1. Compiler Context

#### CompilerContext
```rust
pub struct CompilerContext {
    pub source: String,
    pub file_path: String,
    pub config: CompilerConfig,
}
```

- **Purpose**: Explicit context for compilation
- **State**: Source code, file path, configuration
- **Mutability**: Immutable (passed as reference)

### 2. Semantic Context

#### SemanticContext
```rust
pub struct SemanticContext {
    pub symbol_table: SymbolTable,
    pub type_registry: TypeRegistry,
    pub trait_registry: TraitRegistry,
}
```

- **Purpose**: Explicit context for semantic analysis
- **State**: Symbol table, type registry, trait registry
- **Mutability**: Mutable (passed as mutable reference)

### 3. MIR Context

#### MirContext
```rust
pub struct MirContext {
    pub locals: Vec<Local>,
    pub basic_blocks: Vec<BasicBlock>,
    pub current_block: BlockId,
}
```

- **Purpose**: Explicit context for MIR generation
- **State**: Locals, basic blocks, current block
- **Mutability**: Mutable (passed as mutable reference)

## State Passing Model

### 1. Function Parameters
- **Rule**: All state is passed as function parameters
- **Implementation**: No global state, no hidden state
- **Verification**: Audit for implicit state access

### 2. Return Values
- **Rule**: All state is returned as explicit values
- **Implementation**: No side effects, no hidden state mutation
- **Verification**: Audit for implicit state mutation

### 3. Error Handling
- **Rule**: Errors are explicit via Result type
- **Implementation**: No error globals, no error state
- **Verification**: Audit for error state

## Determinism Guarantees

### 1. Same Input → Same Output
- **Guarantee**: Identical inputs produce identical outputs
- **Implementation**: No hidden state affects output
- **Verification**: Reproducibility tests

### 2. No Side Effects
- **Guarantee**: Functions have no hidden side effects
- **Implementation**: All side effects are explicit
- **Verification**: Audit for side effects

### 3. No Hidden Dependencies
- **Guarantee**: No hidden dependencies on external state
- **Implementation**: All dependencies are explicit
- **Verification**: Audit for hidden dependencies

## Verification

### 1. Static Analysis
```bash
# Audit for global mutable state
cargo clippy -- -D clippy::global_state

# Audit for thread-local state
cargo clippy -- -D clippy::thread_local

# Audit for lazy mutable state
cargo clippy -- -D clippy::lazy_mutable
```

### 2. Runtime Audit
```bash
# Audit for hidden state at runtime
cargo xtask audit-hidden-state
```

### 3. Reproducibility Tests
```bash
# Test reproducibility
cargo test reproducibility
```

## Metrics

### Current Status
- **Global Mutable State**: 0 ✓
- **Thread-Local State**: 0 ✓
- **Lazy Mutable State**: 0 ✓
- **Hidden Cache**: 0 ✓
- **Hidden Allocator State**: 0 ✓

### Target Status
- **Global Mutable State**: 0 ✓
- **Thread-Local State**: 0 ✓
- **Lazy Mutable State**: 0 ✓
- **Hidden Cache**: 0 ✓
- **Hidden Allocator State**: 0 ✓

## References
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model (determinism guarantees)
- [DETERMINISTIC_BUILD_PROOF.md](DETERMINISTIC_BUILD_PROOF.md) - Deterministic build proof
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
