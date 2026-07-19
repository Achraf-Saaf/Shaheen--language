# Compiler Pipeline — Specification

## Overview

Shahin is a self-hosted programming language with a **multi-stage compiler pipeline**:

```
Source Text (.sha)
    │
    ▼
┌─────────────┐
│   Lexer     │  Text → Tokens (with FileId, Span per token)
└─────────────┘
    │
    ▼
┌─────────────┐
│   Parser    │  Tokens → AST (Arena-backed, NodeId-based)
└─────────────┘
    │
    ▼
┌─────────────┐
│ Normalizer  │  Canonicalizes AST (desugars, folds constants,
└─────────────┘  resolves imports)
    │
    ▼
┌─────────────┐
│  Semantic   │  Phase 1: Name Resolution (scopes, symbols)
│  Analyzer   │  Phase 2: Type Resolution (Unknown → Concrete)
│             │  Phase 3: Type Checking
│  5 Phases   │  Phase 4: Ownership Analysis
│             │  Phase 5: Const Evaluation
└─────────────┘
    │
    ▼
┌─────────────┐
│  AST → MIR  │  Lowering to Mid-level IR (structured CFG)
└─────────────┘
    │
    ▼
┌─────────────┐
│ MIR Opt.    │  Constant folding, DCE, inlining
└─────────────┘
    │
    ▼
┌─────────────┐
│ MIR → IR    │  Lowering to LLVM IR text
└─────────────┘
    │
    ▼
┌─────────────┐
│  Codegen    │  Clang/MinGW → .exe / .so / .a
└─────────────┘
```

## Design Principles

1. **Immutable AST** — AST is never mutated after construction; all semantic data lives in side-maps indexed by NodeId.
2. **Incremental Lowering** — Each stage produces a new IR; no stage modifies its input.
3. **Error Recovery** — Every stage produces partial output on error; later stages degrade gracefully.
4. **ID-based Everything** — All entities (nodes, types, symbols, modules, spans) are addressed by integer IDs, not pointers or struct references.

## ID Types

| ID Type | Scope | Description |
|---------|-------|-------------|
| `NodeId` | AST | Index into `Arena<Node>` |
| `TypeId` | Semantic | Index into `TypeMap` |
| `SymbolId` | Semantic | Interned name (index into `InternPool`) |
| `ModuleId` | Modules | Index into `ModuleTable` |
| `ScopeId` | Semantic | Index into `ScopeMap` |
| `FileId` | Pipeline | Index into `SourceFileTable` |
| `SpanId` | AST | Index into `SpanTable` |

## Stage Contracts

### 1. Lexer
- **Input**: `&str` + `FileId`
- **Output**: `Vec<Token>` where each token includes `SpanId`
- **Errors**: Invalid characters, unterminated strings/blocks
- **No allocation of interned IDs** — the Lexer only produces raw text positions.

### 2. Parser
- **Input**: `Vec<Token>` + `InternPool`
- **Output**: `(Arena<Node>, SpanTable, Vec<Diagnostic>)`
  - `Arena<Node>` — flat array of all AST nodes
  - `SpanTable` — flat array of all spans
  - `Diagnostic` — parser errors/warnings
- **Rules**:
  - Every node has a `NodeId` parent (0 for root).
  - Every node has a `SpanId` (non-optional).
  - All identifiers are interned (`SymbolId`, not `String`).
  - `push_child(parent, child)` is the only way to set parent-child relationships.

### 3. Normalizer
- **Input**: `&Arena<Node>` + `&InternPool`
- **Output**: `Arena<Node>` (new arena, normalized)
- **Normalizations**:
  - Desugar `for` → `while` + iterator calls
  - Desugar compound operators (`+=` → `= x + y`)
  - Fold constant expressions (optional, controlled by flag)
  - Resolve `import` to `ModuleId`
  - No semantic analysis.

### 4. Semantic Analyzer (5 phases)

All phases share the same input: `&Arena<Node>` + `&InternPool`. Each phase produces a side-map:

| Phase | Map | Description |
|-------|-----|-------------|
| 1. Name Resolution | `SymbolMap: NodeId → ScopeId` | Links names to scopes |
| 2. Type Resolution | `TypeMap: NodeId → TypeId` | Resolves Unknown to concrete types |
| 3. Type Checking | `TypeErrors: Vec<Diagnostic>` | Validates type constraints |
| 4. Ownership | `OwnershipMap: NodeId → OwnershipState` | Tracks move/borrow/lifetime |
| 5. Const Eval | `ConstValueMap: NodeId → MirConstant` | Evaluates compile-time constants |

### 5. AST → MIR
- **Input**: `(&Arena<Node>, &TypeMap, &SymbolMap, &InternPool)`
- **Output**: `Vec<MirFunction>` + errors
- Each function body becomes a set of `BasicBlock`s.
- All type information is resolved before lowering.

### 6. MIR → IR
- **Input**: `(&[MirFunction], &TypeContext)`
- **Output**: `String` (LLVM IR text)
- No unresolved types allowed.

### 7. Codegen
- **Input**: LLVM IR text
- **Output**: Executable / library file
- Uses Clang + MinGW on Windows; system `cc` on Linux/macOS.

## File Format

All Shahin source files use UTF-8 encoding. File extension: `.sha`.

## Grammar Stability

The Shahin grammar is frozen at **Grammar 1.0** as of 2026-07-03. No new keywords or syntax changes will be accepted unless absolutely necessary for self-hosting.

## Naming Conventions

- Source files in `compiler/` use Arabic identifiers.
- Source files in `src/` use English identifiers (the Rust bootstrap compiler).
- Type names are PascalCase.
- Functions and variables are snake_case.
- Module names are snake_case.
