# Compiler Error Catalog

This document catalogs all error codes used in the Shahin compiler, following the SHA-XXXNNN format where XXX indicates the stage and NNN is a sequential number.

## Error Code Format

**Format:** SHA-XXXNNN

**Stage Codes:**
- L = Lexer
- P = Parser
- S = Semantic
- M = MIR
- V = LLVM (using 'V' to avoid conflict with Lexer)
- I = Internal

**Example:** SHA-P001 = Parser error #001

## Error Taxonomy

```
CompilerError
├── UserError
│     ├── LexError (SHA-LXXX)
│     ├── ParseError (SHA-PXXX)
│     ├── SemanticError (SHA-SXXX)
│     └── TypeError (SHA-TXXX)
│
├── InternalCompilerError
│     ├── ArenaInvariant (SHA-AXXX)
│     ├── MIRInvariant (SHA-MXXX)
│     ├── BackendInvariant (SHA-BXXX)
│     └── OptimizerInvariant (SHA-OXXX)
│
├── RecoverableError (SHA-RXXX)
│
└── FatalError (SHA-FXXX)
```

## Lexer Errors (SHA-LXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-L001 | Invalid UTF-8 sequence | No | ✅ |
| SHA-L002 | Unexpected byte sequence | No | ✅ |
| SHA-L003 | Invalid Arabic character | No | ✅ |
| SHA-L004 | Invalid numeric literal | No | ✅ |
| SHA-L005 | Invalid string literal | No | ✅ |

## Parser Errors (SHA-PXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-P001 | Expected identifier | Yes | ✅ |
| SHA-P002 | Expected semicolon | Yes | ✅ |
| SHA-P003 | Expected opening brace | Yes | ✅ |
| SHA-P004 | Expected closing brace | Yes | ✅ |
| SHA-P005 | Unexpected token | Yes | ✅ |
| SHA-P006 | Invalid expression syntax | Yes | ✅ |
| SHA-P007 | Invalid statement syntax | Yes | ✅ |
| SHA-P008 | Mismatched parentheses | Yes | ✅ |
| SHA-P009 | Invalid function declaration | Yes | ✅ |
| SHA-P010 | Invalid struct declaration | Yes | ✅ |

## Semantic Errors (SHA-SXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-S001 | Undefined variable | No | ✅ |
| SHA-S002 | Undefined function | No | ✅ |
| SHA-S003 | Undefined type | No | ✅ |
| SHA-S004 | Variable used before declaration | No | ✅ |
| SHA-S005 | Type mismatch in assignment | No | ✅ |
| SHA-S006 | Type mismatch in function call | No | ✅ |
| SHA-S007 | Wrong number of arguments | No | ✅ |
| SHA-S008 | Cannot move borrowed value | No | ✅ |
| SHA-S009 | Cannot borrow as mutable | No | ✅ |
| SHA-S010 | Lifetime error | No | ✅ |
| SHA-S011 | Duplicate variable definition | No | ✅ |
| SHA-S012 | Duplicate function definition | No | ✅ |

## Type Errors (SHA-TXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-T001 | Expected type, found different type | No | ✅ |
| SHA-T002 | Cannot infer type | No | ✅ |
| SHA-T003 | Type does not implement required trait | No | ✅ |
| SHA-T004 | Generic type parameter mismatch | No | ✅ |

## MIR Errors (SHA-MXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-M001 | Invalid MIR projection | No | ❌ |
| SHA-M002 | Invalid local reference | No | ❌ |
| SHA-M003 | Missing terminator in basic block | No | ❌ |
| SHA-M004 | SSA violation | No | ❌ |
| SHA-M005 | Invalid control flow | No | ❌ |

## LLVM Errors (SHA-VXXX)

| Code | Description | Recoverable | Test |
|------|-------------|-------------|------|
| SHA-V001 | LLVM type mismatch | No | ❌ |
| SHA-V002 | Unresolved external symbol | No | ❌ |
| SHA-V003 | Memory layout mismatch | No | ❌ |
| SHA-V004 | LLVM verification failed | No | ❌ |

## Internal Compiler Errors (SHA-IXXX)

| Code | Description | Invariant | Test |
|------|-------------|-----------|------|
| SHA-I001 | Arena index corrupted | INV-A1 | ❌ |
| SHA-I002 | Arena allocation failed | INV-A2 | ❌ |
| SHA-I003 | Parser state corruption | INV-P2 | ❌ |
| SHA-I004 | Expression has no type | INV-S1 | ❌ |
| SHA-I005 | Variable not in scope | INV-S2 | ❌ |
| SHA-I006 | Type system inconsistency | INV-S3 | ❌ |
| SHA-I007 | Borrow checker invariant | INV-S4 | ❌ |
| SHA-I008 | Invalid MIR place reference | INV-M1 | ❌ |
| SHA-I009 | Missing MIR terminator | INV-M2 | ❌ |
| SHA-I010 | SSA violation | INV-M3 | ❌ |
| SHA-I011 | Invalid MIR control flow | INV-M4 | ❌ |
| SHA-I012 | LLVM type mismatch | INV-L1 | ❌ |
| SHA-I013 | Unresolved external symbol | INV-L2 | ❌ |
| SHA-I014 | Memory layout mismatch | INV-L3 | ❌ |
| SHA-I015 | Diagnostic span error | INV-D1 | ❌ |

## Recoverable Errors (SHA-RXXX)

| Code | Description | Can Continue | Test |
|------|-------------|--------------|------|
| SHA-R001 | Syntax error - continuing | Yes | ❌ |
| SHA-R002 | Warning - deprecated feature | Yes | ❌ |
| SHA-R003 | Warning - unused variable | Yes | ❌ |

## Fatal Errors (SHA-FXXX)

| Code | Description | Reason | Test |
|------|-------------|--------|------|
| SHA-F001 | Out of memory | System resource limit | ❌ |
| SHA-F002 | Stack overflow | Recursion depth exceeded | ❌ |
| SHA-F003 | File system error | Cannot read source file | ❌ |

## Error Severity Levels

**Critical (P0):** Compiler crash, user-reachable
- All SHA-IXXX (Internal Compiler Errors)

**High (P1):** Wrong output
- SHA-V001, SHA-V002, SHA-V003, SHA-V004 (LLVM errors)
- SHA-M001, SHA-M002, SHA-M003, SHA-M004, SHA-M005 (MIR errors)

**Medium (P2):** Wrong diagnostics
- SHA-S001 through SHA-S012 (Semantic errors)
- SHA-T001 through SHA-T004 (Type errors)

**Medium (P3):** Impossible states
- SHA-P001 through SHA-P010 (Parser errors)
- SHA-L001 through SHA-L005 (Lexer errors)

**Low (P4):** Developer assertions
- SHA-R001 through SHA-R003 (Recoverable errors)
- SHA-F001 through SHA-F003 (Fatal errors)

## Error Recovery Strategy

**Recoverable Errors:**
- Parser errors: Continue parsing to find multiple errors
- Warnings: Continue compilation, report at end
- Type errors: Continue type checking to find all errors

**Non-Recoverable Errors:**
- Internal Compiler Errors: Stop compilation, generate ICE report
- Fatal Errors: Stop compilation immediately
- Semantic errors: Stop after semantic analysis phase

## Error Documentation Requirements

Every error must include:
1. **Unique SHA code** (e.g., SHA-P001)
2. **Clear description** in Arabic and English
3. **Stage** where error occurs
4. **Recoverability** (can compilation continue?)
5. **Test** that reproduces the error
6. **Suggestion** for fixing the error (when applicable)

## Version History

- v1.0 (2026-07-19): Initial error catalog created with SHA code system
