# Shahin Trusted Computing Base (TCB)

This document defines the Trusted Computing Base (TCB) for Shahin, specifying which components must be trusted for correct and secure operation.

## Definition

The Trusted Computing Base (TCB) is the set of all hardware and software components that are critical to its security. If any component in the TCB is compromised, the entire system's security may be compromised.

## TCB Components

### 1. Compiler TCB

#### Lexer (src/lexer.rs)
- **Trust Level**: High
- **Trust Reason**: Tokenization is the foundation of parsing. Incorrect tokenization can lead to incorrect AST and security vulnerabilities.
- **Attack Surface**: Input validation, Unicode handling, token boundaries
- **Mitigation**: Extensive lexer tests, Unicode audit, lexer coverage audit
- **Owner**: parser

#### Parser (src/parser.rs)
- **Trust Level**: High
- **Trust Reason**: AST generation is critical for semantic analysis. Incorrect parsing can lead to incorrect semantics.
- **Attack Surface**: Grammar ambiguity, precedence errors, error recovery
- **Mitigation**: Grammar validation, parser tests, syntax error tests
- **Owner**: parser

#### InternPool (src/intern.rs)
- **Trust Level**: High
- **Trust Reason**: String interning is used for all identifiers. Incorrect interning can lead to identifier confusion.
- **Attack Surface**: Hash collisions, memory safety, string handling
- **Mitigation**: Safe API, no unsafe code, hash collision resistance
- **Owner**: identity

#### Arena (src/intern.rs)
- **Trust Level**: High
- **Trust Reason**: Arena-based allocation is used for AST. Incorrect allocation can lead to memory corruption.
- **Attack Surface**: Index safety, memory safety, allocation correctness
- **Mitigation**: Safe API, bounds checking, arena tests
- **Owner**: ast

#### SemanticArena (src/semantic_arena.rs)
- **Trust Level**: High
- **Trust Reason**: Semantic analysis is critical for type safety and correctness. Incorrect semantics can lead to type confusion.
- **Attack Surface**: Type inference, borrow checking, lifetime analysis
- **Mitigation**: Type system validation, borrow checker tests, semantic tests
- **Owner**: semantic

#### MIR (src/mir.rs)
- **Trust Level**: High
- **Trust Reason**: MIR is the intermediate representation. Incorrect MIR can lead to incorrect code generation.
- **Attack Surface**: MIR validation, instruction semantics, control flow
- **Mitigation**: MIR validator, MIR tests, CFG validation
- **Owner**: mir

#### LLVM Backend (src/mir_to_ir.rs)
- **Trust Level**: Medium
- **Trust Reason**: LLVM IR generation is critical for correct executable generation. Incorrect IR can lead to incorrect behavior.
- **Attack Surface**: LLVM API misuse, type mapping, ABI correctness
- **Mitigation**: LLVM IR validation, ABI tests, code generation tests
- **Owner**: llvm

### 2. Runtime TCB

#### Runtime ABI (src/runtime_abi.rs)
- **Trust Level**: High
- **Trust Reason**: Runtime ABI defines the interface between compiled code and runtime. Incorrect ABI can lead to crashes and undefined behavior.
- **Attack Surface**: Function calling convention, type layout, vtable layout
- **Mitigation**: ABI validation, ABI tests, cross-language tests
- **Owner**: runtime

#### Runtime Library (runtime/)
- **Trust Level**: High
- **Trust Reason**: Runtime library provides essential services (allocation, panic, etc.). Incorrect runtime can lead to crashes and undefined behavior.
- **Attack Surface**: Memory allocation, panic handling, I/O operations
- **Mitigation**: Runtime tests, memory safety audits, fuzzing
- **Owner**: runtime

#### Allocator (runtime/allocator)
- **Trust Level**: High
- **Trust Reason**: Allocator is critical for memory management. Incorrect allocation can lead to memory corruption and leaks.
- **Attack Surface**: Memory safety, fragmentation, allocation correctness
- **Mitigation**: Allocator tests, memory safety audits, fuzzing
- **Owner**: runtime

### 3. External Dependencies (Not in TCB)

#### LLVM
- **Trust Level**: External (not in TCB)
- **Trust Reason**: LLVM is a mature, widely-used compiler infrastructure. While critical, it is not part of Shahin's TCB.
- **Mitigation**: Use stable LLVM releases, validate LLVM IR output, LLVM security audits
- **Owner**: external

#### Standard Library (std)
- **Trust Level**: External (not in TCB)
- **Trust Reason**: Shahin does not use Rust's std library for critical operations. Used only for development tooling.
- **Mitigation**: Minimal usage, audit std usage
- **Owner**: external

#### Rust Compiler (rustc)
- **Trust Level**: External (not in TCB)
- **Trust Reason**: rustc is used to compile the Shahin compiler. While critical, it is not part of Shahin's TCB.
- **Mitigation**: Use stable rustc releases, validate rustc output, rustc security audits
- **Owner**: external

## Non-TCB Components

### 1. Development Tools

#### xtask (src/bin/xtask.rs)
- **Trust Level**: Low (not in TCB)
- **Trust Reason**: xtask is used for development and CI. Incorrect xtask does not affect compiled programs.
- **Mitigation**: Not required for production builds
- **Owner**: tools

#### Tests (tests/)
- **Trust Level**: Low (not in TCB)
- **Trust Reason**: Tests are used for validation. Incorrect tests do not affect compiled programs.
- **Mitigation**: Not included in production builds
- **Owner**: testing

#### Documentation (docs/)
- **Trust Level**: Low (not in TCB)
- **Trust Reason**: Documentation is for human consumption. Incorrect documentation does not affect compiled programs.
- **Mitigation**: Not included in production builds
- **Owner**: documentation

### 2. Audit Tools

#### Audit Tools (src/*_audit.rs)
- **Trust Level**: Low (not in TCB)
- **Trust Reason**: Audit tools are used for validation. Incorrect audit tools do not affect compiled programs.
- **Mitigation**: Not included in production builds
- **Owner**: audit

#### Coverage Tools (src/*_coverage.rs)
- **Trust Level**: Low (not in TCB)
- **Trust Reason**: Coverage tools are used for validation. Incorrect coverage tools do not affect compiled programs.
- **Mitigation**: Not included in production builds
- **Owner**: testing

## TCB Size Reduction Strategy

### 1. Minimize Unsafe Code
- **Goal**: Reduce unsafe code in TCB components
- **Strategy**: Use safe abstractions, eliminate raw pointers, use borrow checker
- **Progress**: A2: Safe InternPool completed
- **Remaining**: SemanticArena, MIR, LLVM Backend

### 2. Formal Verification
- **Goal**: Formally verify critical TCB components
- **Strategy**: Use formal methods, model checking, theorem proving
- **Progress**: None (future work)
- **Priority**: Medium

### 3. TCB Partitioning
- **Goal**: Partition TCB into smaller, isolated components
- **Strategy**: Use sandboxing, process isolation, capability-based security
- **Progress**: None (future work)
- **Priority**: Low

### 4. TCB Auditing
- **Goal**: Regular security audits of TCB components
- **Strategy**: External audits, fuzzing, static analysis
- **Progress**: None (future work)
- **Priority**: High

## TCB Validation

### 1. Unit Tests
- **Coverage**: All TCB components must have >90% test coverage
- **Status**: In progress
- **Tool**: cargo test --lib

### 2. Integration Tests
- **Coverage**: All TCB components must have integration tests
- **Status**: In progress
- **Tool**: cargo test --test

### 3. Fuzzing
- **Coverage**: All TCB components must be fuzz-tested
- **Status**: Partial (lexer, parser)
- **Tool**: cargo fuzz

### 4. Static Analysis
- **Coverage**: All TCB components must pass static analysis
- **Status**: In progress
- **Tool**: clippy, rust-analyzer

### 5. Security Audits
- **Coverage**: All TCB components must undergo security audits
- **Status**: None (future work)
- **Tool**: External audit firms

## TCB Metrics

### Current TCB Size
- **Lines of Code**: ~15,000 LOC (estimated)
- **Components**: 8 critical components
- **Unsafe Code**: ~500 LOC (estimated)
- **Test Coverage**: ~75% (estimated)

### Target TCB Size
- **Lines of Code**: ~15,000 LOC (stable)
- **Components**: 8 critical components (stable)
- **Unsafe Code**: ~100 LOC (target)
- **Test Coverage**: >90% (target)

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
- [COMPILER_PROOF_MAP.md](COMPILER_PROOF_MAP.md) - Compiler proof map
