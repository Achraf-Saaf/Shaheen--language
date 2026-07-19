# Compiler Stage Contracts

This document defines the formal contracts for each compiler stage, specifying inputs, outputs, and guarantees. These contracts serve as the foundation for compiler reliability and enable systematic error handling.

## Lexer Contract

### Input
- **Type:** `&str` (UTF-8 text)
- **Requirements:** 
  - Valid UTF-8 encoding
  - May contain Arabic characters
  - May be empty

### Output
- **Type:** `Vec<Token>`
- **Requirements:**
  - Valid token stream
  - Each token has accurate span information
  - Tokens preserve source order

### Guarantees
- **Never:** panic on valid UTF-8 input
- **Never:** produce invalid token stream
- **Always:** return proper error for invalid UTF-8 (SHA-L001)
- **Always:** maintain accurate line/column information
- **Always:** handle Arabic characters correctly

### Error Conditions
- SHA-L001: Invalid UTF-8 sequence
- SHA-L002: Unexpected byte sequence
- SHA-L003: Invalid Arabic character
- SHA-L004: Invalid numeric literal
- SHA-L005: Invalid string literal

### Invariants
- **INV-L1:** Every token has a valid SourceSpan
- **INV-L2:** Token stream is always valid UTF-8
- **INV-L3:** Token positions are monotonic (never go backwards)

---

## Parser Contract

### Input
- **Type:** `Vec<Token>` from Lexer
- **Requirements:**
  - Valid token stream
  - Tokens have valid span information

### Output
- **Type:** `Arena<Node>` (Arena-based AST)
- **Requirements:**
  - Well-formed AST structure
  - All nodes have valid spans
  - No orphaned nodes

### Guarantees
- **Never:** return invalid AST structure
- **Never:** panic on syntactically invalid input
- **Always:** produce proper error for syntax errors (SHA-PXXX)
- **Always:** attempt error recovery to find multiple errors
- **Always:** maintain span information through AST

### Error Conditions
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

### Invariants
- **INV-P1:** Every AST node owns a valid SourceSpan
- **INV-P2:** Parser never assumes token exists without EOF verification
- **INV-P3:** AST structure is always well-formed (no cycles, no orphans)

### Recovery Strategy
- On syntax error: Skip to next synchronization point (semicolon, closing brace)
- Continue parsing to find additional errors
- Report all errors found, not just the first

---

## Semantic Analysis Contract

### Input
- **Type:** `Arena<Node>` from Parser
- **Requirements:**
  - Well-formed AST structure
  - All nodes have valid spans

### Output
- **Type:** `TypedArena<Node>` (AST with type annotations)
- **Requirements:**
  - Every expression has exactly one resolved type
  - All variable references are in scope
  - Type system is consistent
  - Borrow checker invariants are satisfied

### Guarantees
- **Never:** produce expression without type
- **Never:** allow out-of-scope variable access
- **Never:** violate type system consistency
- **Always:** produce proper error for semantic errors (SHA-SXXX)
- **Always:** maintain borrow checker invariants

### Error Conditions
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

### Invariants
- **INV-S1:** Every expression has exactly one type
- **INV-S2:** All variable references are in scope
- **INV-S3:** Type system is consistent
- **INV-S4:** Borrow checker invariants are maintained

### Recovery Strategy
- On semantic error: Continue analysis to find all errors
- Report all type errors, not just the first
- Allow multiple errors in same scope

---

## MIR Generation Contract

### Input
- **Type:** `TypedArena<Node>` from Semantic Analysis
- **Requirements:**
  - All expressions have resolved types
  - Borrow checker invariants satisfied

### Output
- **Type:** `MIR` (Mid-level Intermediate Representation)
- **Requirements:**
  - Valid MIR structure
  - All Places reference existing Locals
  - Basic blocks are well-formed
  - SSA form is maintained
  - Control flow is valid

### Guarantees
- **Never:** produce invalid MIR structure
- **Never:** reference non-existent Local
- **Never:** produce basic block without terminator
- **Never:** violate SSA form
- **Always:** produce proper error for MIR errors (SHA-MXXX)

### Error Conditions
- SHA-M001: Invalid MIR projection
- SHA-M002: Invalid local reference
- SHA-M003: Missing terminator in basic block
- SHA-M004: SSA violation
- SHA-M005: Invalid control flow

### Invariants
- **INV-M1:** Every Place references an existing Local
- **INV-M2:** Basic blocks are well-formed (end with terminator)
- **INV-M3:** SSA form is maintained (single assignment)
- **INV-M4:** Control flow is valid (branches target valid blocks)

### Recovery Strategy
- On MIR error: Stop compilation (MIR errors are non-recoverable)
- Generate detailed error report with location in source

---

## LLVM Backend Contract

### Input
- **Type:** `MIR` from MIR Generation
- **Requirements:**
  - Valid MIR structure
  - All invariants satisfied

### Output
- **Type:** LLVM IR (String or Module)
- **Requirements:**
  - Valid LLVM IR
  - Passes LLVM type verification
  - All external symbols resolved
  - Memory layout matches semantic analysis

### Guarantees
- **Never:** produce invalid LLVM IR
- **Never:** emit type-incorrect LLVM code
- **Never:** leave external symbols unresolved
- **Always:** produce proper error for LLVM errors (SHA-VXXX)
- **Always:** pass LLVM verifier

### Error Conditions
- SHA-V001: LLVM type mismatch
- SHA-V002: Unresolved external symbol
- SHA-V003: Memory layout mismatch
- SHA-V004: LLVM verification failed

### Invariants
- **INV-L1:** Every emitted function is type-correct
- **INV-L2:** All external symbols are resolved
- **INV-L3:** Memory layout is correct

### Recovery Strategy
- On LLVM error: Stop compilation (LLVM errors are non-recoverable)
- Generate detailed error report with LLVM diagnostics

---

## Contract Enforcement

### Pre-conditions
Each stage must verify its input meets requirements before processing:
- Validate input structure
- Check invariants from previous stage
- Return proper error if input is invalid

### Post-conditions
Each stage must guarantee its output meets requirements:
- Validate output structure
- Verify invariants for current stage
- Return proper error if output is invalid

### Error Propagation
Errors must propagate through the pipeline with full context:
- Source location (span)
- Stage where error occurred
- Suggested fixes
- Related errors

### Contract Testing
Each contract must have comprehensive tests:
- Valid input → valid output
- Invalid input → proper error
- Edge cases and boundary conditions
- Integration tests with adjacent stages

---

## Contract Violation Process

When a contract is violated:

1. **Identify the violation** - Which contract/invariant was violated?
2. **Root cause analysis** - Why did the violation occur?
3. **Fix the violation** - Ensure the contract cannot be violated again
4. **Add regression test** - Test that specifically targets this contract
5. **Update documentation** - Update this document if contract definition needs clarification

## Version History

- v1.0 (2026-07-19): Initial stage contracts defined
