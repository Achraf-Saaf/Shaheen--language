# Shahin Security Model

This document defines the security guarantees provided by the Shahin compiler and runtime, ensuring that the language can be trusted for building secure systems.

## Principles

### INV-SEC-01: No Hidden Allocation
All memory allocations are explicit and tracked. No hidden allocations occur without programmer knowledge.

### INV-SEC-02: No Hidden Threads
No threads are created without explicit programmer intent. No background threads or hidden concurrency.

### INV-SEC-03: No Hidden Reflection
No runtime reflection or dynamic code generation. All code is statically analyzed.

### INV-SEC-04: No Hidden Code Execution
No code is executed without explicit programmer intent. No eval, no JIT compilation, no dynamic loading.

### INV-SEC-05: No Hidden Syscalls
No system calls occur without explicit programmer intent. All FFI is explicit and auditable.

### INV-SEC-06: No Hidden FFI
No foreign function calls occur without explicit programmer intent. All FFI is declared and type-checked.

### INV-SEC-07: No Hidden Globals
No global mutable state. All state is explicit and scoped.

## Compiler Guarantees

### 1. No Hidden Globals

#### INV-SEC-07: No Global Mutable State
- **Guarantee**: No global mutable variables exist in the language
- **Enforcement**: Compiler rejects `static mut` and global mutable declarations
- **Rationale**: Global mutable state is a source of data races and non-determinism
- **Exception**: Immutable globals (`static`) are allowed for constants

#### Allowed
```shahin
ثابت PI: عدد = 3.14159;
```

#### Forbidden
```shahin
// Compile-time error
ثابت mut COUNTER: عدد = 0;
```

### 2. No Hidden Runtime Mutation

#### INV-SEC-08: No Implicit Runtime Mutation
- **Guarantee**: Runtime does not mutate program state without explicit programmer intent
- **Enforcement**: All mutation is explicit via assignment statements
- **Rationale**: Implicit mutation is a source of bugs and security vulnerabilities

### 3. No Hidden Allocator State

#### INV-SEC-09: Deterministic Allocator
- **Guarantee**: Allocator state is deterministic and reproducible
- **Enforcement**: Allocator uses deterministic algorithms (e.g., bump allocator for compile-time)
- **Rationale**: Non-deterministic allocation can cause non-reproducible bugs

### 4. Deterministic Compilation

#### INV-SEC-10: Same Source → Same Binary
- **Guarantee**: Identical source code produces identical binaries on the same platform
- **Enforcement**: Compiler uses deterministic algorithms, no timestamps, no random seeds
- **Verification**: SHA256 hash of output is reproducible
- **Rationale**: Non-deterministic compilation hinders debugging and security auditing

#### Implementation
- No timestamps in generated code
- No random seeds in code generation
- Stable SymbolId assignment (I11)
- Deterministic type inference
- Deterministic MIR generation
- Deterministic LLVM IR generation

### 5. Deterministic Diagnostics

#### INV-SEC-11: Same Source → Same Errors
- **Guarantee**: Identical source code produces identical error messages
- **Enforcement**: Error reporting is deterministic
- **Verification**: Error output is reproducible
- **Rationale**: Non-deterministic diagnostics confuse users and hinder automation

### 6. Deterministic Symbol Identities

#### INV-SEC-12: Stable Symbol IDs
- **Guarantee**: Symbol IDs are stable across compilations (I11)
- **Enforcement**: SymbolId assignment is deterministic based on source order
- **Verification**: INV-X-01 (Symbol Identity Stability)
- **Rationale**: Unstable IDs prevent caching and incremental compilation

### 7. Deterministic Code Generation

#### INV-SEC-13: Same MIR → Same LLVM IR
- **Guarantee**: Identical MIR produces identical LLVM IR
- **Enforcement**: MIR-to-LLVM lowering is deterministic
- **Verification**: INV-X-04 (Lowering Semantics Preservation)
- **Rationale**: Non-deterministic code generation hinders debugging and optimization

## Runtime Guarantees

### 1. Memory Safety

#### INV-SEC-14: No Buffer Overflows
- **Guarantee**: Array bounds are checked at runtime
- **Enforcement**: Bounds checking on all array/slice access
- **Performance**: Bounds checks can be elided when provably safe
- **Rationale**: Buffer overflows are a major source of security vulnerabilities

#### INV-SEC-15: No Use-After-Free
- **Guarantee**: Use-after-free is prevented at compile time
- **Enforcement**: Ownership and borrow checking
- **Rationale**: Use-after-free is a major source of security vulnerabilities

#### INV-SEC-16: No Double-Free
- **Guarantee**: Double-free is prevented at compile time
- **Enforcement**: Ownership system
- **Rationale**: Double-free is a major source of security vulnerabilities

#### INV-SEC-17: No Dangling Pointers
- **Guarantee**: Dangling pointers are prevented at compile time
- **Enforcement**: Lifetime tracking
- **Rationale**: Dangling pointers are a major source of security vulnerabilities

### 2. Type Safety

#### INV-SEC-18: No Type Confusion
- **Guarantee**: Type confusion is prevented at compile time
- **Enforcement**: Strong type system, no unsafe casts
- **Rationale**: Type confusion is a major source of security vulnerabilities

#### INV-SEC-19: No Integer Overflow (Checked)
- **Guarantee**: Integer overflow is checked at runtime
- **Enforcement**: Checked arithmetic operations
- **Performance**: Overflow checks can be elided when provably safe
- **Rationale**: Integer overflow is a major source of security vulnerabilities

### 3. Concurrency Safety

#### INV-SEC-20: No Data Races
- **Guarantee**: Data races are prevented at compile time
- **Enforcement**: Borrow checker prevents concurrent mutable access
- **Rationale**: Data races are a major source of security vulnerabilities

#### INV-SEC-21: No Deadlocks (Best Effort)
- **Guarantee**: Deadlock prevention is best-effort
- **Enforcement**: Lock ordering guidelines (not enforced by compiler)
- **Rationale**: Deadlocks are a source of availability issues

### 4. FFI Safety

#### INV-SEC-22: Explicit FFI
- **Guarantee**: All FFI is explicit and declared
- **Enforcement**: FFI requires `extern` keyword and type signatures
- **Rationale**: Implicit FFI is a security risk

#### INV-SEC-23: FFI Type Safety
- **Guarantee**: FFI calls are type-checked
- **Enforcement**: FFI signatures are validated against C ABI
- **Rationale**: Unsafe FFI can cause memory corruption

### 5. Panic Safety

#### INV-SEC-24: Controlled Panic
- **Guarantee**: Panics are controlled and do not corrupt memory
- **Enforcement**: Panic unwinding is well-defined
- **Rationale**: Uncontrolled panics can corrupt memory and leak resources

#### INV-SEC-25: No Silent Failures
- **Guarantee**: Errors are explicit, no silent failures
- **Enforcement**: Error handling is explicit via Result type
- **Rationale**: Silent failures hide bugs and security vulnerabilities

## Diagnostic Code Ownership (B28)

A refusal is only a security signal if the code that carries it identifies one condition. Since B28:

| Code | Owns | Does not mean |
|---|---|---|
| `E30013` (`OWN_DANGLING_REFERENCE`) | a reference outliving its referent (dangling reference) | alias or borrow-conflict |
| `E40012` (`MIR_ARRAY_PUSH_ALIAS`) | `push` on an array whose storage is aliased | any other ownership failure |
| `E40001` | structural MIR / borrow-conflict on the MIR-NLL channel only | type mismatch, dangling reference, or alias push |
| `E-USE-AFTER-MOVE` (arena) | use after move on the arena route | legacy `E-USE-AFTER-MOVE`/`OGA-UAM-USE` unification (#30, deferred) |

Every `nll::validate_moves` refusal now carries the code of its `OwnershipDiagKind`; no ownership refusal is emitted without a code. Measured on the frozen B28 pair: 66/66 census cells classified, 0 silent; gates `tests/b27_ownership_census_controls.rs`, `tests/b28_ownership_defects_controls.rs`.

**Boundary:** this is diagnostic *ownership*, not diagnostic *unification*. Consolidating arena and legacy spellings (#30) remains open and is listed in `BOUNDARIES_E1_E2_B29.md` E2.5.

## Threat Model

### Assumptions
- The compiler is trusted (see Trusted Computing Base)
- The runtime is trusted (see Trusted Computing Base)
- The operating system is trusted (for syscalls)
- The hardware is trusted (for execution)

### Threats Mitigated
- **Memory Corruption**: Prevented by ownership and borrow checking
- **Type Confusion**: Prevented by strong type system
- **Integer Overflow**: Prevented by checked arithmetic
- **Data Races**: Prevented by borrow checker
- **Buffer Overflows**: Prevented by bounds checking
- **Use-After-Free**: Prevented by ownership system
- **Double-Free**: Prevented by ownership system
- **Dangling Pointers**: Prevented by lifetime tracking
- **Hidden State**: Prevented by explicit state model
- **Non-Determinism**: Prevented by deterministic compilation

### Threats Not Mitigated
- **Side-Channel Attacks**: Not addressed by language design
- **Physical Attacks**: Not addressed by language design
- **Social Engineering**: Not addressed by language design
- **Supply Chain Attacks**: Not addressed by language design (requires external tooling)

## Security Auditing

### Compiler Audit
- **Audit Tool**: `cargo xtask audit-name-lookups`
- **Purpose**: Ensure no hidden string-based lookups (I11)
- **Frequency**: Every commit

### Invariant Audit
- **Audit Tool**: `cargo xtask invariant-audit`
- **Purpose**: Ensure all invariants are satisfied
- **Frequency**: Every commit

### Security Audit
- **Audit Tool**: `cargo xtask certify --security`
- **Purpose**: Ensure security guarantees are satisfied
- **Frequency**: Every release

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
- [COMPILER_PROOF_MAP.md](COMPILER_PROOF_MAP.md) - Compiler proof map
