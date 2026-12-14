# RFC: I11 — Symbol Identity & Module System Architecture

> **Status:** Proposed
> **Author:** Shahin Compiler Team
> **Date:** 2026-07-31
> **Related:** I6 (Traits), I7 (Const Generics), I8 (Monomorphization), I9 (Specialization), I10 (Dynamic Dispatch)

---

## Abstract

This RFC proposes a fundamental architectural transformation for the Shahin compiler: transitioning from a **name-based compiler** to an **identity-based compiler**. The I11 milestone will introduce a canonical symbol identity system, module/package organization, and import resolution layer that serves as the foundation for future features like incremental compilation, IDE tooling, and parallel builds.

**Key Principle:** After canonical resolution, the compiler never reasons about names—only identities.

---

## Motivation

### Current State (Pre-I11)

The Shahin compiler (through I10) has successfully implemented:
- Complete type system (I6-I8)
- Static dispatch via specialization (I9)
- Dynamic dispatch via trait objects (I10)

However, the compiler remains **name-based**:
- Symbol resolution happens at multiple stages
- Registries own semantic identity
- File layout influences symbol identity
- Import order can affect semantics

### Problems with Name-Based Architecture

1. **Repeated Lookups:** Names are resolved multiple times across Semantic, Trait Resolution, and MIR lowering
2. **File System Coupling:** Symbol identity depends on file paths and layout
3. **Registry Fragmentation:** Separate registries (Trait, Type, Function) own identity independently
4. **Import Order Sensitivity:** Semantic meaning can depend on import order
5. **Refactoring Risk:** Moving definitions between files changes symbol identity

### Vision (Post-I11)

Transition to an **identity-based architecture**:

```
Source
  ↓
Parser
  ↓
AST (with identifiers)
  ↓
Name Resolution
  ↓
Identity World (SymbolId, TypeId, TraitId, FunctionId, ModuleId, PackageId)
  ↓
Semantic World (operates on identities only)
  ↓
Optimization World
  ↓
Codegen World
```

**Benefits:**
- Single resolution per identifier
- File layout independent of identity
- Single source of truth (CanonicalSymbolTable)
- Deterministic import resolution
- Safe refactoring
- Foundation for incremental compilation and IDE tooling

---

## Architectural Principle

### AP-01: Identity-Based Compilation

**Principle:** The compiler never reasons about names after canonical resolution. Every subsequent stage consumes canonical identities only.

**Enforcement:**
- No name lookups after Name Resolution phase
- All semantic decisions use SymbolId, TypeId, TraitId, FunctionId
- Display names used only for diagnostics, debugging, and IDE display

---

## Invariants

### INV-MD1: Symbol Identity Independent From Files

Moving a definition between files within the same module does not change its canonical identity.

**Verification:**
- Rename file → Same SymbolId
- Split file → Same SymbolId
- Merge files → Same SymbolId

### INV-MD2: Import Resolution Is Deterministic

Given the same workspace, import resolution always produces the same module graph.

**Verification:**
- Repeated builds produce identical graphs
- No dependence on file system ordering

### INV-MD3: Import Order Does Not Affect Semantics

```
import a
import b
```

vs.

```
import b
import a
```

Must produce identical symbol resolution and MIR.

### INV-MD4: No Duplicate Registration Across Modules

Every semantic entity is registered exactly once in the CanonicalSymbolTable.

**Verification:**
- No duplicate SymbolIds for the same entity
- Aliases resolve to the same SymbolId
- Imports do not create new symbols

### INV-MD5: Import Cycles Detected Before Semantic Analysis

Cycle detection happens during Module Graph construction, before Semantic Analysis.

**Pipeline:**
```
Package Discovery
  ↓
Module Graph
  ↓
Cycle Detection
  ↓
Semantic Analysis
```

### INV-MD6: File Layout Does Not Define Symbol Identity

Symbol identity is defined by:
- PackageId
- ModuleId
- SymbolName

NOT by:
- File path
- File name
- Directory structure

### INV-MD7: Semantic Analysis Never Performs Filesystem Lookup

Semantic Analysis has no knowledge of:
- File paths
- File names
- Import statements

It operates only on resolved identities.

### INV-MD8: Every Identifier Resolves Before Semantic Analysis

After Name Resolution, the following operations are forbidden:
- `lookup("name")` in Semantic Analysis
- `lookup("name")` in Trait Resolution
- `lookup("name")` in Specialization
- `lookup("name")` in MIR lowering

### INV-MD9: Every Semantic Entity Has One Canonical Identity

No entity has multiple SymbolIds. No aliases create new identities.

**Forbidden:**
```rust
SymbolId(10) // for "List"
SymbolId(99) // for "List" (duplicate)
```

### INV-MD10: Registries Never Own Identity

Registries are **Views** over the CanonicalSymbolTable, not owners.

**Architecture:**
```
CanonicalSymbolTable (Owner)
  ├── TypeRegistry (View)
  ├── TraitRegistry (View)
  ├── FunctionRegistry (View)
  ├── ConstantRegistry (View)
  ├── ModuleRegistry (View)
  └── PackageRegistry (View)
```

**Forbidden:**
```rust
TraitRegistry owns Trait // Wrong
```

**Correct:**
```rust
CanonicalSymbolTable
  +-- TraitRegistry(View)
```

### INV-MD11: Semantic Decisions Use Identities, Not Display Names

No semantic decision may depend on user-visible name strings after canonical resolution.

**Applies to:**
- Overload resolution
- Trait matching
- Specialization
- Monomorphization
- MIR lowering

---

## Architecture Decisions

### Decision 1: Identity Ownership

**Decision:** CanonicalSymbolTable is the sole owner of semantic identity.

**Flow:**
```
Parser
  ↓
Symbol Declaration
  ↓
CanonicalSymbolTable
  ↓
SymbolId
```

**Consumers:** TraitResolver, TypeChecker, MIR, LLVM all consume SymbolId only.

### Decision 2: SymbolId Scope

**Decision:** SymbolId is unique within a Compilation Session, but not a stable ABI.

**Rationale:** Future features (incremental compilation, cache, separate compilation) will need a separate stable identity.

**Architecture:**
```
SymbolId = Runtime compiler identity
StableSymbolHash = Persistent identity (future)
```

### Decision 3: Symbol Name Levels

**Three levels of naming:**

1. **User Name:** What the user wrote (e.g., `قائمة`)
2. **Canonical Path:** After resolution (e.g., `std::collections::قائمة`)
3. **Internal Identity:** SymbolId(1842)

**Usage:**
- User Name: Source code
- Canonical Path: Diagnostics, debugging, IDE display
- Internal Identity: All compiler operations

### Decision 4: Import Resolver Scope

**Decision:** Import Resolver performs no semantic analysis.

**Function:**
```
Import Path → ModuleId / SymbolId
```

**Forbidden:**
- Type checking in Import Resolver
- Trait resolution in Import Resolver
- Any semantic decisions in Import Resolver

### Decision 5: Name Resolution Output

**Decision:** After Name Resolution, no raw identifiers remain.

**Before:**
```rust
TypeName("قائمة")
```

**After:**
```rust
TypeRef(SymbolId(1842))
```

**Structure:**
```rust
ResolvedSymbol {
    symbol_id: SymbolId,
    span: Span,
}
```

### Decision 6: Migration Strategy

**Decision:** Incremental migration in phases (similar to I9 and I10).

**Phase A:** Add structure (SymbolId, CanonicalSymbolTable) without behavior change
**Phase B:** Connect registries (HashMap<String, Trait> → HashMap<SymbolId, TraitData>)
**Phase C:** Transform Trait Resolution (resolve("قابل_للوصف") → resolve(TraitId))
**Phase D:** Transform MIR (function_name: String → FunctionId)

---

## Implementation Order

### I11.0.1: Canonical Symbol Table

**Goal:** Create the foundation for identity-based compilation.

**Deliverables:**
- SymbolId, PackageId, ModuleId types
- CanonicalSymbolTable storage
- Basic registration API

### I11.0.2: Registry Migration

**Goal:** Transform registries into views over CanonicalSymbolTable.

**Deliverables:**
- TraitRegistry as View
- TypeRegistry as View
- FunctionRegistry as View
- No API changes, only ownership changes

### I11.0.3: Module Graph

**Goal:** Build module/package dependency graph.

**Deliverables:**
- ModuleNode, PackageNode, DependencyEdge
- Cycle detection
- Topological ordering

### I11.0.4: Import Resolver

**Goal:** Resolve import paths to ModuleId/SymbolId.

**Deliverables:**
- Import path parsing
- Path → ModuleId/SymbolId resolution
- No semantic analysis

### I11.0.5: Name Resolver

**Goal:** Transform all identifiers to resolved symbols.

**Deliverables:**
- Identifier → ResolvedSymbol transformation
- Span preservation
- Error reporting for unresolved symbols

---

## Crown Test

### Test: `test_i11_identity_stability_crown`

**Purpose:** Verify that symbol identity is independent of file layout and import order.

**Scenarios:**

#### Scenario 1: Rename File
```
list.sha → array.sha
```
**Expected:** Same SymbolId, Same MIR, Same LLVM IR

#### Scenario 2: Split File
```
collections.sha → list.sha + map.sha + set.sha
```
**Expected:** Same semantic graph

#### Scenario 3: Import Reorder
```
import a
import b
```
vs.
```
import b
import a
```
**Expected:** Same MIR hash

#### Scenario 4: Unused Package
```
Add Package C (unused)
```
**Expected:** No semantic changes

#### Scenario 5: Double Rebuild
```
Build #1
Build #2
```
**Expected:** Identical IR

#### Scenario 6: Symbol Identity Under Refactoring
```
Version A:
  package app
  module math
  struct Vector

Version B:
  package app
  module geometry
  struct Vector
```
**Expected:** Same StableSymbolHash, Same semantic graph, Same MIR

---

## Definition of Done

I11 is complete when the following statement is true:

> After Name Resolution, no operation in the compiler performs text-based name lookup or depends on file location or import order to make semantic decisions.

---

## Impact Analysis

### Positive Impacts

1. **Refactoring Safety:** Moving definitions between files is safe
2. **Deterministic Builds:** Import order does not affect output
3. **Performance:** Single resolution per identifier
4. **Testability:** Semantic analysis independent of file system
5. **Future Foundation:** Enables incremental compilation, IDE tooling, parallel builds

### Risks

1. **Migration Complexity:** Large-scale refactoring of existing code
2. **Breaking Changes:** Potential API changes in registries
3. **Testing Burden:** Need comprehensive regression tests

### Mitigation

- Incremental migration (Phase A-D)
- Comprehensive Crown Test
- Maintain backward compatibility where possible

---

## Related Documents

- `COMPILER_INVARIANTS.md` (INV-MD1..MD11)
- `ROADMAP.md` (I11 milestone)
- `ARCHITECTURE_DECISIONS.md` (AP-01)
- History: I6 (Traits), I7 (Const Generics), I8 (Monomorphization), I9 (Specialization), I10 (Dynamic Dispatch)

---

## Open Questions

1. Should SymbolId be globally unique or session-unique? (Decision: Session-unique)
2. How to handle symbol identity across incremental builds? (Future: StableSymbolHash)
3. Should canonical paths use Arabic or English names? (Decision: User's original language)
4. How to integrate with existing trait resolution? (Phase C migration)

---

## Appendix: Architecture Diagram

```
Filesystem
    ↓
Workspace Discovery
    ↓
Package Discovery
    ↓
Module Graph
    ↓
Import Resolver
    ↓
Name Resolver
    ↓
Canonical Symbol Table
    ↓
Semantic Analysis
    ↓
Trait Resolution
    ↓
Specialization
    ↓
Monomorphization
    ↓
MIR
    ↓
LLVM IR
```

**Key Boundaries:**
- **INV-VC1:** Compile-time vs Runtime (from I10)
- **INV-MD7:** Semantic vs Filesystem (new in I11)
- **INV-MD8:** Name Resolution vs Semantic (new in I11)
