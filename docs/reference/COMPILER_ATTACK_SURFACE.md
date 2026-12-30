# Compiler Attack Surface

This document defines the complete attack surface for the Shahin compiler, mapping inputs, outputs, trust boundaries, and attack vectors for each component.

## Attack Surface Overview

### Total Components
- **Compiler Components**: 8 (Lexer, Parser, Semantic, Borrow Checker, MIR, LLVM, Runtime, Allocator)
- **External Components**: 3 (LLVM, rustc, std)
- **Attack Vectors**: 15

### Trust Boundaries
- **Source → Compiler**: Untrusted input
- **Compiler → LLVM**: Trusted output
- **Compiler → Runtime**: Trusted interface
- **Compiler → Binary**: Trusted output

## Component Attack Surface

### 1. Lexer

#### Inputs
- Source code (untrusted)
- File system (trusted)
- Configuration (trusted)

#### Outputs
- Tokens (trusted)
- Spans (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Untrusted source code
- **Output**: Trusted tokens

#### Attack Vectors
- **AV1-LEX**: Malicious source code causing lexer crash
- **AV2-LEX**: Unicode handling vulnerabilities
- **AV3-LEX**: Memory exhaustion via large tokens

#### Mitigation
- Input validation
- Unicode audit
- Resource limits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 2. Parser

#### Inputs
- Tokens (trusted)
- Source code (untrusted)
- Grammar (trusted)

#### Outputs
- AST (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Trusted tokens
- **Output**: Trusted AST

#### Attack Vectors
- **AV1-PAR**: Grammar ambiguity causing incorrect parsing
- **AV2-PAR**: Error recovery vulnerabilities
- **AV3-PAR**: Memory exhaustion via deep nesting

#### Mitigation
- Grammar validation
- Error recovery testing
- Resource limits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 3. Semantic Analysis

#### Inputs
- AST (trusted)
- Symbol table (trusted)
- Type registry (trusted)

#### Outputs
- Typed AST (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Trusted AST
- **Output**: Trusted typed AST

#### Attack Vectors
- **AV1-SEM**: Type confusion via type inference
- **AV2-SEM**: Name resolution vulnerabilities
- **AV3-SEM**: Memory exhaustion via complex types

#### Mitigation
- Type system validation
- Name resolution audit
- Resource limits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 4. Borrow Checker

#### Inputs
- Typed AST (trusted)
- Lifetime analysis (trusted)

#### Outputs
- Borrow-checked AST (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Trusted typed AST
- **Output**: Trusted borrow-checked AST

#### Attack Vectors
- **AV1-BOR**: Borrow checker bypass via unsafe
- **AV2-BOR**: Lifetime analysis vulnerabilities
- **AV3-BOR**: Memory exhaustion via complex lifetimes

#### Mitigation
- Borrow checker validation
- Unsafe code audit
- Resource limits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 5. MIR Generation

#### Inputs
- Borrow-checked AST (trusted)
- MIR specification (trusted)

#### Outputs
- MIR (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Trusted borrow-checked AST
- **Output**: Trusted MIR

#### Attack Vectors
- **AV1-MIR**: MIR generation vulnerabilities
- **AV2-MIR**: Control flow manipulation
- **AV3-MIR**: Memory exhaustion via large MIR

#### Mitigation
- MIR validation
- CFG validation
- Resource limits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 6. LLVM Backend

#### Inputs
- MIR (trusted)
- LLVM API (trusted)

#### Outputs
- LLVM IR (trusted)
- Binary (trusted)

#### Trust Boundary
- **Input**: Trusted MIR
- **Output**: Trusted LLVM IR

#### Attack Vectors
- **AV1-LLVM**: LLVM API misuse
- **AV2-LLVM**: Type mapping vulnerabilities
- **AV3-LLVM**: ABI violations

#### Mitigation
- LLVM IR validation
- ABI validation
- LLVM security audits

#### Status
- **Mitigation**: Partial
- **Fuzzing**: None

### 7. Runtime

#### Inputs
- Binary (trusted)
- System calls (untrusted)

#### Outputs
- Program behavior (trusted)
- Panics (trusted)

#### Trust Boundary
- **Input**: Trusted binary
- **Output**: Trusted program behavior

#### Attack Vectors
- **AV1-RT**: Runtime vulnerabilities
- **AV2-RT**: Allocator vulnerabilities
- **AV3-RT**: Panic handling vulnerabilities

#### Mitigation
- Runtime verification
- Allocator validation
- Panic testing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

### 8. Allocator

#### Inputs
- Allocation requests (trusted)
- Deallocation requests (trusted)

#### Outputs
- Memory (trusted)
- Errors (trusted)

#### Trust Boundary
- **Input**: Trusted allocation requests
- **Output**: Trusted memory

#### Attack Vectors
- **AV1-ALLOC**: Memory corruption
- **AV2-ALLOC**: Memory leaks
- **AV3-ALLOC**: Use-after-free

#### Mitigation
- Allocator validation
- Memory safety audits
- Fuzzing

#### Status
- **Mitigation**: Partial
- **Fuzzing**: Partial

## Attack Surface Reduction

### 1. Minimize Input Surface
- **Goal**: Reduce untrusted input
- **Strategy**: Validate all input at lexer level
- **Status**: Partial

### 2. Minimize Output Surface
- **Goal**: Reduce trusted output exposure
- **Strategy**: Sanitize all output
- **Status**: Partial

### 3. Minimize Trust Boundaries
- **Goal**: Reduce number of trust boundaries
- **Strategy**: Use consistent trust model
- **Status**: Partial

### 4. Minimize Attack Vectors
- **Goal**: Reduce number of attack vectors
- **Strategy**: Eliminate unnecessary features
- **Status**: Partial

## Attack Surface Metrics

### Current Metrics
- **Total Components**: 11 (8 compiler + 3 external)
- **Total Attack Vectors**: 24
- **Mitigated Vectors**: 12 (50%)
- **Fuzzed Components**: 5 (45%)

### Target Metrics
- **Total Components**: 11 (stable)
- **Total Attack Vectors**: 24 (stable)
- **Mitigated Vectors**: 24 (100%)
- **Fuzzed Components**: 11 (100%)

## References
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [TRUSTED_COMPUTING_BASE.md](TRUSTED_COMPUTING_BASE.md) - Trusted Computing Base
- [COMPILER_THREAT_MODEL.md](COMPILER_THREAT_MODEL.md) - Threat model
- [UNDEFINED_BEHAVIOR.md](UNDEFINED_BEHAVIOR.md) - Undefined behavior specification
