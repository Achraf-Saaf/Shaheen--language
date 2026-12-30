# Deterministic Build Proof

This document defines the proof that Shahin compilation is deterministic: identical source code produces identical binaries on the same platform.

## Definition

Deterministic compilation means:
- **Same Source → Same Binary**: Identical source code produces identical binaries
- **Same Source → Same AST**: Identical source code produces identical AST
- **Same Source → Same MIR**: Identical source code produces identical MIR
- **Same Source → Same LLVM IR**: Identical source code produces identical LLVM IR
- **Same Source → Same Symbol IDs**: Identical source code produces identical Symbol IDs

## Determinism Guarantees

### 1. Source Determinism

#### INV-DET-01: Source Hash Stability
- **Guarantee**: SHA256 hash of source is stable
- **Implementation**: Hash computed over source bytes
- **Verification**: `sha256sum source.sha` is reproducible

#### INV-DET-02: Source Order Independence
- **Guarantee**: Symbol IDs are independent of file order
- **Implementation**: SymbolId assignment based on declaration order within files
- **Verification**: Reorder files → same Symbol IDs (I11 Crown Test)

### 2. Lexer Determinism

#### INV-DET-03: Token Determinism
- **Guarantee**: Identical source produces identical tokens
- **Implementation**: Lexer is deterministic (no random, no state)
- **Verification**: Token stream is reproducible

#### INV-DET-04: Span Determinism
- **Guarantee**: Identical source produces identical spans
- **Implementation**: Span calculation is deterministic
- **Verification**: Spans are reproducible

### 3. Parser Determinism

#### INV-DET-05: AST Determinism
- **Guarantee**: Identical tokens produce identical AST
- **Implementation**: Parser is deterministic (no ambiguity, no random)
- **Verification**: AST structure is reproducible

#### INV-DET-06: Node ID Determinism
- **Guarantee**: Identical AST produces identical Node IDs
- **Implementation**: NodeId assignment based on parse order
- **Verification**: Node IDs are reproducible

### 4. Name Resolution Determinism

#### INV-DET-07: Symbol ID Determinism
- **Guarantee**: Identical AST produces identical Symbol IDs
- **Implementation**: SymbolId assignment based on declaration order (I11)
- **Verification**: Symbol IDs are reproducible (INV-X-01)

#### INV-DET-08: Resolved Identifier Determinism
- **Guarantee**: Identical AST produces identical Resolved Identifiers
- **Implementation**: Name resolution is deterministic
- **Verification**: Resolved Identifiers are reproducible

### 5. Semantic Analysis Determinism

#### INV-DET-09: Type Inference Determinism
- **Guarantee**: Identical AST produces identical inferred types
- **Implementation**: Type inference is deterministic (Hindley-Milner)
- **Verification**: Inferred types are reproducible

#### INV-DET-10: Type ID Determinism
- **Guarantee**: Identical types produce identical Type IDs
- **Implementation**: TypeId assignment based on type structure
- **Verification**: Type IDs are reproducible (INV-X-02)

### 6. MIR Generation Determinism

#### INV-DET-11: MIR Determinism
- **Guarantee**: Identical semantic model produces identical MIR
- **Implementation**: MIR generation is deterministic
- **Verification**: MIR is reproducible

#### INV-DET-12: MIR Instruction Order
- **Guarantee**: MIR instruction order is deterministic
- **Implementation**: Instructions ordered by source order
- **Verification**: MIR instruction order is reproducible

### 7. LLVM IR Generation Determinism

#### INV-DET-13: LLVM IR Determinism
- **Guarantee**: Identical MIR produces identical LLVM IR
- **Implementation**: MIR-to-LLVM lowering is deterministic
- **Verification**: LLVM IR is reproducible (INV-X-04)

#### INV-DET-14: LLVM IR Formatting
- **Guarantee**: LLVM IR formatting is deterministic
- **Implementation**: LLVM IR formatter is deterministic
- **Verification**: LLVM IR text is reproducible

### 8. Binary Generation Determinism

#### INV-DET-15: Binary Determinism
- **Guarantee**: Identical LLVM IR produces identical binary
- **Implementation**: LLVM backend is deterministic
- **Verification**: Binary is reproducible

#### INV-DET-16: Binary Layout
- **Guarantee**: Binary layout is deterministic
- **Implementation**: No timestamps, no random seeds
- **Verification**: Binary layout is reproducible

## Non-Determinism Sources Eliminated

### 1. Timestamps
- **Eliminated**: No timestamps in generated code
- **Implementation**: Use fixed timestamps (e.g., Unix epoch)
- **Verification**: Binary is reproducible across time

### 2. Random Seeds
- **Eliminated**: No random seeds in compilation
- **Implementation**: All algorithms are deterministic
- **Verification**: Binary is reproducible across runs

### 3. File System Order
- **Eliminated**: Symbol IDs independent of file order
- **Implementation**: SymbolId based on declaration order (I11)
- **Verification**: Binary is reproducible across file order

### 4. Environment Variables
- **Eliminated**: No environment variables affect compilation
- **Implementation**: All configuration is explicit
- **Verification**: Binary is reproducible across environments

### 5. Parallelism
- **Eliminated**: No non-deterministic parallelism
- **Implementation**: Parallel execution is deterministic
- **Verification**: Binary is reproducible across parallel runs

## Determinism Verification

### 1. Hash Verification
```bash
# Compile source
shahin build source.sha

# Compute hash of binary
sha256sum binary

# Re-compile source
shahin build source.sha

# Verify hash is identical
sha256sum binary
```

### 2. AST Verification
```bash
# Dump AST
shahin dump-ast source.sha > ast1.txt

# Re-compile and dump AST
shahin dump-ast source.sha > ast2.txt

# Verify AST is identical
diff ast1.txt ast2.txt
```

### 3. MIR Verification
```bash
# Dump MIR
shahin dump-mir source.sha > mir1.txt

# Re-compile and dump MIR
shahin dump-mir source.sha > mir2.txt

# Verify MIR is identical
diff mir1.txt mir2.txt
```

### 4. LLVM IR Verification
```bash
# Dump LLVM IR
shahin dump-llvm source.sha > llvm1.ll

# Re-compile and dump LLVM IR
shahin dump-llvm source.sha > llvm2.ll

# Verify LLVM IR is identical
diff llvm1.ll llvm2.ll
```

### 5. Symbol ID Verification (I11 Crown Test)
```bash
# Compile source
shahin build source.sha

# Extract Symbol IDs
shahin dump-symbols source.sha > symbols1.txt

# Reorder files
# (reorder source files)

# Re-compile
shahin build source.sha

# Extract Symbol IDs
shahin dump-symbols source.sha > symbols2.txt

# Verify Symbol IDs are identical
diff symbols1.txt symbols2.txt
```

## Determinism Metrics

### Current Status
- **Source → AST**: Deterministic ✓
- **AST → MIR**: Deterministic ✓
- **MIR → LLVM IR**: Deterministic ✓
- **LLVM IR → Binary**: Deterministic ✓
- **Symbol IDs**: Deterministic ✓ (I11)

### Verification Status
- **Hash Verification**: Implemented ✓
- **AST Verification**: Implemented ✓
- **MIR Verification**: Implemented ✓
- **LLVM IR Verification**: Implemented ✓
- **Symbol ID Verification**: Implemented ✓ (I11 Crown Test)

## References
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model (determinism guarantees)
- [COMPILER_SPECIFICATION.md](COMPILER_SPECIFICATION.md) - Compiler specification
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
- [COMPILER_PROOF_MAP.md](COMPILER_PROOF_MAP.md) - Compiler proof map
