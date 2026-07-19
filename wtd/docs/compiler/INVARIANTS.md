# Compiler Invariants

This document defines the fundamental invariants that must never be violated in the Shahin compiler. Any ICE (Internal Compiler Error) is typically a violation of one or more of these invariants.

## Parser Invariants

### INV-P1: Every AST node owns a valid Span
**Rule:** Every AST node must have a valid `SourceSpan` that accurately represents its location in the source code.

**Violation:** ICE0001 - UnexpectedToken, ICE0002 - InvalidUtf8Sequence

**Example:**
```rust
// ❌ Violation
let node = AstNode::new_expr(expr); // Missing span

// ✅ Correct
let node = AstNode::new_expr_with_span(expr, span);
```

### INV-P2: Parser never assumes token exists without EOF verification
**Rule:** Before accessing any token, the parser must verify that EOF has not been reached.

**Violation:** ICE0014 - ParserStateCorruption

**Example:**
```rust
// ❌ Violation
let token = self.peek().unwrap(); // May panic at EOF

// ✅ Correct
let token = self.peek().ok_or_else(|| {
    self.error(ErrorCode::UnexpectedEOF, span)
})?;
```

### INV-P3: Token stream is always valid UTF-8
**Rule:** The lexer guarantees valid UTF-8; the parser must never encounter invalid UTF-8 sequences.

**Violation:** ICE0002 - InvalidUtf8Sequence

## Semantic Invariants

### INV-S1: Every expression has exactly one type
**Rule:** After type inference, every expression node must have exactly one resolved type.

**Violation:** ICE0200 - UnexpectedTypeId, ICE0201 - TypeInferenceFailure

**Example:**
```rust
// ❌ Violation
let expr_type = self.node_types.get(&node_id); // May be None

// ✅ Correct
let expr_type = self.node_types.get(&node_id)
    .ok_or_else(|| Ice::new(IceCode::UnexpectedTypeId, CompilerStage::SemanticAnalysis, 
        format!("Expression {} has no type", node_id)))?;
```

### INV-S2: All variable references are in scope
**Rule:** Every variable reference must resolve to a valid declaration in the current scope chain.

**Violation:** ICE0202 - NameResolutionFailure

### INV-S3: Type system is consistent
**Rule:** If two types are equal, they must have identical properties (fields, methods, constraints).

**Violation:** ICE0203 - TypeSystemInconsistency

### INV-S4: Borrow checker invariants are maintained
**Rule:** All borrow rules must be satisfied: no mutable aliasing, lifetimes are valid, drops are ordered.

**Violation:** ICE0300 - BorrowCheckerInvariant

## MIR Invariants

### INV-M1: Every Place references an existing Local
**Rule:** Every MIR `Place` must reference a valid local variable that has been declared.

**Violation:** ICE0301 - InvalidLocalReference

### INV-M2: Basic blocks are well-formed
**Rule:** Every basic block must end with a terminator instruction (return, branch, etc.).

**Violation:** ICE0302 - MissingTerminator

### INV-M3: SSA form is maintained
**Rule:** Every variable is assigned exactly once before use (Single Static Assignment).

**Violation:** ICE0303 - SSAViolation

### INV-M4: Control flow is valid
**Rule:** All branches must target valid basic blocks that exist in the function.

**Violation:** ICE0304 - InvalidControlFlow

## LLVM Invariants

### INV-L1: Every emitted function is type-correct
**Rule:** LLVM IR generated must pass LLVM's type verification.

**Violation:** ICE0400 - LLVMTypeMismatch

### INV-L2: All external symbols are resolved
**Rule:** Before code generation, all external function references must be resolved.

**Violation:** ICE0401 - UnresolvedExternalSymbol

### INV-L3: Memory layout is correct
**Rule:** Struct and enum layouts must match the semantic analysis.

**Violation:** ICE0402 - MemoryLayoutMismatch

## Arena Invariants

### INV-A1: Arena indices are always valid
**Rule:** Every arena index must reference an existing allocation.

**Violation:** ICE0500 - ArenaCorruption

### INV-A2: Arena allocation never fails
**Rule:** Arena allocation must either succeed or return a proper error, never panic.

**Violation:** ICE0501 - ArenaAllocationFailure

## Diagnostic Invariants

### INV-D1: Every error has a valid span
**Rule:** All user-facing errors must include accurate source location information.

**Violation:** ICE0600 - DiagnosticSpanError

### INV-D2: Error messages are actionable
**Rule:** Every error message must suggest a concrete fix or explain the problem clearly.

**Violation:** ICE0601 - UnhelpfulDiagnostic

## General Invariants

### INV-G1: Compiler never crashes on valid input
**Rule:** Any syntactically and semantically valid program must compile without ICE.

**Violation:** Any P0 ICE

### INV-G2: Compiler never crashes on invalid input
**Rule:** Any invalid program must produce proper diagnostics, not crash.

**Violation:** Any reachable P0 ICE

### INV-G3: Deterministic compilation
**Rule:** Given the same input, the compiler must produce the same output every time.

**Violation:** ICE0900 - NonDeterministicBehavior

## Invariant Violation Process

When an ICE is discovered:

1. **Identify the invariant** - Which invariant was violated?
2. **Root cause analysis** - Why was the invariant violated?
3. **Fix the invariant** - Ensure the invariant can never be violated again
4. **Add regression test** - Test that specifically targets this invariant
5. **Document the fix** - Update this document if the invariant definition needs clarification

## Invariant Hierarchy

Invariants are prioritized by severity:

1. **Critical (P0):** INV-G1, INV-G2 - Compiler crashes
2. **High (P1):** INV-L1, INV-M1, INV-S1 - Wrong output
3. **Medium (P2):** INV-D1, INV-D2 - Wrong diagnostics
4. **Medium (P3):** INV-P1, INV-P2, INV-S2 - Impossible states
5. **Low (P4):** INV-A1, INV-A2 - Internal assertions

## Version History

- v1.0 (2026-07-19): Initial invariants document created
