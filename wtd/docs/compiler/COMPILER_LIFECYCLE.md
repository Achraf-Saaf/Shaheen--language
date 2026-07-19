# Compiler Lifecycle

This document defines the complete lifecycle of a program through the Shahin compiler, from source code to executable. For each stage, we specify the input, output, invariants, allowed errors, forbidden errors, tests, certification status, and owner.

## Complete Pipeline

```
Program (Source Code)
        ↓
    Lexer
        ↓
    Parser
        ↓
  Arena AST
        ↓
  Normalizer
        ↓
    Semantic
        ↓
  Arena MIR
        ↓
  Optimization
        ↓
     LLVM
        ↓
    Object
        ↓
  Executable
```

## Stage 1: Lexer

**Input:** UTF-8 source code (`.sha` files)

**Output:** `Vec<Token>` with span information

**Invariants:**
- INV-L1: Every token has a valid SourceSpan
- INV-L2: Token stream is always valid UTF-8
- INV-L3: Token positions are monotonic (never go backwards)

**Allowed Errors:**
- SHA-L001: Invalid UTF-8 sequence
- SHA-L002: Unexpected byte sequence
- SHA-L003: Invalid Arabic character
- SHA-L004: Invalid numeric literal
- SHA-L005: Invalid string literal

**Forbidden Errors:**
- panic! on valid UTF-8 input
- Invalid token stream output
- Loss of span information

**Tests:**
- Valid UTF-8 → valid tokens
- Invalid UTF-8 → SHA-L001
- Arabic characters → correct tokens
- Numeric literals → correct tokens
- String literals → correct tokens

**Certification:** 95% (Stage 1: Lexer Audit Complete)

**Owner:** Lexer Team

---

## Stage 2: Parser

**Input:** `Vec<Token>` from Lexer

**Output:** `Arena<Node>` (Arena-based AST)

**Invariants:**
- INV-P1: Every AST node owns a valid SourceSpan
- INV-P2: Parser never assumes token exists without EOF verification
- INV-P3: AST structure is always well-formed (no cycles, no orphans)

**Allowed Errors:**
- SHA-P001: Expected identifier
- SHA-P002: Expected semicolon
- SHA-P003: Expected opening brace
- SHA-P004: Expected closing brace
- SHA-P005: Unexpected token
- SHA-P006: Invalid expression syntax
- SHA-P007: Invalid statement syntax
- SHA-P008: Mismatched parentheses
- SHA-P009: Invalid function declaration
- SHA-P010: Invalid struct declaration

**Forbidden Errors:**
- panic! on syntactically invalid input
- Invalid AST structure output
- Loss of span information

**Tests:**
- Valid syntax → valid AST
- Syntax errors → proper SHA-PXXX errors
- Error recovery → multiple errors reported
- Span preservation through AST

**Certification:** 90% (Stage 2: Parser Audit Deferred)

**Owner:** Parser Team

---

## Stage 3: Arena AST

**Input:** `Arena<Node>` from Parser

**Output:** Normalized `Arena<Node>`

**Invariants:**
- INV-A1: Arena indices are always valid
- INV-A2: Arena allocation never fails

**Allowed Errors:**
- SHA-A001: Arena allocation failure (non-recoverable)

**Forbidden Errors:**
- panic! on arena operations
- Invalid arena indices
- Memory corruption

**Tests:**
- Valid AST → normalized AST
- Arena operations → no panics
- Large programs → no arena overflow

**Certification:** 85% (Arena Phase 1 Complete)

**Owner:** Arena Team

---

## Stage 4: Normalizer

**Input:** `Arena<Node>` from Parser

**Output:** Normalized `Arena<Node>` (desugared)

**Invariants:**
- INV-N1: Normalized AST preserves semantics
- INV-N2: Desugaring is complete

**Allowed Errors:**
- SHA-N001: Normalization failure

**Forbidden Errors:**
- panic! on normalization
- Semantic changes during normalization

**Tests:**
- Sugar syntax → desugared AST
- Complex expressions → normalized form
- No semantic changes

**Certification:** 70% (Basic Normalization Complete)

**Owner:** Semantic Team

---

## Stage 5: Semantic Analysis

**Input:** Normalized `Arena<Node>` from Normalizer

**Output:** `TypedArena<Node>` (AST with type annotations)

**Invariants:**
- INV-S1: Every expression has exactly one type
- INV-S2: All variable references are in scope
- INV-S3: Type system is consistent
- INV-S4: Borrow checker invariants are maintained

**Allowed Errors:**
- SHA-S001: Undefined variable
- SHA-S002: Undefined function
- SHA-S003: Undefined type
- SHA-S004: Variable used before declaration
- SHA-S005: Type mismatch in assignment
- SHA-S006: Type mismatch in function call
- SHA-S007: Wrong number of arguments
- SHA-S008: Cannot move borrowed value
- SHA-S009: Cannot borrow as mutable
- SHA-S010: Lifetime error
- SHA-S011: Duplicate variable definition
- SHA-S012: Duplicate function definition

**Forbidden Errors:**
- Expression without type
- Out-of-scope variable access
- Type system inconsistency
- Borrow checker violation

**Tests:**
- Valid semantics → typed AST
- Type errors → proper SHA-SXXX errors
- Borrow checker → proper enforcement
- Scope resolution → correct bindings

**Certification:** 75% (Semantic Analysis Partial)

**Owner:** Semantic Team

---

## Stage 6: Arena MIR

**Input:** `TypedArena<Node>` from Semantic Analysis

**Output:** `MIR` (Mid-level Intermediate Representation)

**Invariants:**
- INV-M1: Every Place references an existing Local
- INV-M2: Basic blocks are well-formed (end with terminator)
- INV-M3: SSA form is maintained (single assignment)
- INV-M4: Control flow is valid (branches target valid blocks)

**Allowed Errors:**
- SHA-M001: Invalid MIR projection
- SHA-M002: Invalid local reference
- SHA-M003: Missing terminator in basic block
- SHA-M004: SSA violation
- SHA-M005: Invalid control flow

**Forbidden Errors:**
- Invalid MIR structure
- Non-existent Local references
- Basic block without terminator
- SSA violation

**Tests:**
- Valid typed AST → valid MIR
- MIR invariants → all satisfied
- SSA form → maintained
- Control flow → valid

**Certification:** 70% (MIR Generation Partial)

**Owner:** MIR Team

---

## Stage 7: Optimization

**Input:** `MIR` from MIR Generation

**Output:** Optimized `MIR`

**Invariants:**
- INV-O1: Optimization preserves semantics
- INV-O2: Optimization does not introduce new errors
- INV-O3: Optimized MIR satisfies all invariants

**Allowed Errors:**
- SHA-O001: Optimization failure (non-critical)

**Forbidden Errors:**
- Semantic changes during optimization
- Introduction of new errors
- Invariant violations

**Tests:**
- Valid MIR → optimized MIR
- Semantics preserved
- No new errors introduced
- Performance improvements measurable

**Certification:** 50% (Basic Optimization Complete)

**Owner:** Optimizer Team

---

## Stage 8: LLVM Backend

**Input:** Optimized `MIR` from Optimization

**Output:** LLVM IR (String or Module)

**Invariants:**
- INV-L1: Every emitted function is type-correct
- INV-L2: All external symbols are resolved
- INV-L3: Memory layout is correct

**Allowed Errors:**
- SHA-V001: LLVM type mismatch
- SHA-V002: Unresolved external symbol
- SHA-V003: Memory layout mismatch
- SHA-V004: LLVM verification failed

**Forbidden Errors:**
- Invalid LLVM IR output
- Type-incorrect LLVM code
- Unresolved external symbols
- Memory layout mismatch

**Tests:**
- Valid MIR → valid LLVM IR
- LLVM verifier → passes
- External symbols → resolved
- Memory layout → correct

**Certification:** 70% (LLVM Backend Partial)

**Owner:** LLVM Team

---

## Stage 9: Object Generation

**Input:** LLVM IR from LLVM Backend

**Output:** Object file (`.o`)

**Invariants:**
- INV-OBJ1: Object file is valid
- INV-OBJ2: Object file contains all symbols

**Allowed Errors:**
- SHA-OBJ001: Object generation failure

**Forbidden Errors:**
- Invalid object file
- Missing symbols

**Tests:**
- Valid LLVM IR → valid object file
- All symbols present
- Linkable object file

**Certification:** 80% (Object Generation Complete)

**Owner:** LLVM Team

---

## Stage 10: Executable Generation

**Input:** Object file (`.o`)

**Output:** Executable (`.exe`)

**Invariants:**
- INV-EXE1: Executable is valid
- INV-EXE2: Executable runs correctly

**Allowed Errors:**
- SHA-EXE001: Linking failure
- SHA-EXE002: Runtime error

**Forbidden Errors:**
- Invalid executable
- Crashes on valid input

**Tests:**
- Valid object → valid executable
- Executable runs correctly
- No runtime crashes on valid input

**Certification:** 75% (Executable Generation Partial)

**Owner:** Build System Team

---

## Cross-Stage Invariants

### INV-X1: Determinism
Given the same input, the compiler must produce the same output every time.

### INV-X2: No Leaks
No stage shall leak memory or resources.

### INV-X3: Error Propagation
Errors must propagate through the pipeline with full context.

### INV-X4: Span Preservation
Source span information must be preserved through all stages where applicable.

## Reliability Budget

The compiler operates under a strict reliability budget:

| Metric | Budget | Current | Status |
|--------|--------|---------|--------|
| Compiler Crash | 0 | 0 | ✅ |
| Wrong LLVM | 0 | 0 | ✅ |
| Wrong Diagnostic | 0 | 0 | ✅ |
| Regression | 0 | 0 | ✅ |
| ICE | 0 | 46 | 🔴 |
| Reachable ICE | 0 | 11 | 🔴 |
| P0 ICE | 0 | 8 | 🔴 |

## Version History

- v1.0 (2026-07-19): Initial compiler lifecycle document
