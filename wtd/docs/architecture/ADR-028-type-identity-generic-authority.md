# ADR-028: Type Identity & Generic Authority Contract

**Status:** Accepted

**Date:** 2026-08-24

**Context:** E1.0 Generics Architecture Audit revealed three competing TypeId definitions, four substitution implementations, two TypeVar representations, and a new type inference engine running in shadow mode. Before any generics syntax or type engine promotion, we must establish authoritative ownership of type identity.

## Problem Statement

The Shahin compiler has accumulated multiple type identity systems across phases:

| System | Definition | Scope | Used By |
|--------|-----------|-------|---------|
| `symbol_identity::TypeId(pub SymbolId)` | Cross-module semantic identity | Compiler-wide | `symbol_identity`, `trait_resolution`, `trait_checker`, `probe_tests` |
| `semantic_arena::TypeId(pub usize)` | Index into SemanticArena type table | Arena internals only | `semantic_arena`, `arena_to_mir` (via `sem_to_mir` cache) |
| `intern::TypeId(pub usize)` | Generic intern-pool index | Intern pool internals | `intern`, `arena_to_mir` (via `mir::TypeId`) |

Additionally, four independent substitution implementations exist:

1. `semantic::substitute_type_vars_in_type()` — `ShahinType::TypeVar(id) -> ShahinType`
2. `type_inference::generics::instantiate_type()` — `TypeTerm::Var(GenericParam(id)) -> TypeTerm`
3. `ast_to_mir::substitute_type_params()` / `substitute_type_vars()` — lowering
4. `arena_to_mir::current_type_mapping` — HashMap during monomorphization

And two TypeVar representations:

- `ShahinType::TypeVar(usize)` — flat, no kind distinction (legacy)
- `TypeVarKind::{InferenceVar, GenericParam, LifetimeVar}` — correct 3-way split (new engine)

Without an authority contract, E1 generics work risks compounding these into a larger inconsistency, mirroring the E0.3 problem that Arena vs Legacy authority took an entire phase to resolve.

## Decision

### 1. Canonical Type Identity

**`symbol_identity::TypeId` is the canonical cross-module type identity.**

```
Cross-module boundary
         |
    symbol_identity::TypeId (canonical)
         |
    ┌────┴─────────────────┐
    |                      |
CanonicalSymbolTable    SemanticArena
  (identity store)      (internal type table)
                         semantic_arena::TypeId
                         (implementation-local handle)
```

- `symbol_identity::TypeId(pub SymbolId)` crosses all module boundaries.
- `semantic_arena::TypeId(pub usize)` is an implementation-local handle inside SemanticArena. It does NOT cross module boundaries. External consumers see `symbol_identity::TypeId` via `CanonicalTypeId`.
- `intern::TypeId(pub usize)` is a generic intern-pool index unrelated to semantic type identity. It must not be used as a type identity.

**Bridge rule:** `semantic_arena` exposes `symbol_identity::TypeId` (via `CanonicalTypeId` alias, already imported at `semantic_arena.rs:17`) for cross-module queries. Internal `semantic_arena::TypeId` lookups stay inside `semantic_arena` and `arena_to_mir` (via `sem_to_mir` cache).

### 2. TypeVar Kind Authority

**`TypeVarKind` is the canonical representation for type variable kinds.**

```
TypeVarKind::InferenceVar(id)   — discovered by solver
TypeVarKind::GenericParam(id)   — declared by user
TypeVarKind::LifetimeVar(id)    — borrow checker
```

These are distinct namespaces. `GenericParam != InferenceVar != LifetimeVar`.

`ShahinType::TypeVar(usize)` is a legacy flat representation. It will be replaced incrementally (E1.2-E1.3). The bridge between `TypeVarKind` and `ShahinType::TypeVar` must preserve kind information — the current `pipeline_bridge.rs` conversion of `GenericParam(id) -> TypeVar(id)` is **lossy** and classified as legacy until E1.2 provides a lossless bridge.

### 3. Substitution Authority

**`type_inference::generics::instantiate_type()` is the designated canonical TypeTerm substitution authority.**

Current state: four independent substitution implementations exist. This ADR declares the architectural target. Enforcement happens incrementally:

| Phase | Action |
|-------|--------|
| E1.1 | Declare `instantiate_type()` as canonical authority |
| E1.2 | Build lossless TypeTerm <-> ShahinType bridge |
| E1.3 | Route pipeline through type engine |
| E1.4 | Eliminate competing substitution authority, make INV-E1-4 strict |

Existing lowering substitutions (`ast_to_mir`, `arena_to_mir`) are classified as legacy/derived until E1.4 removes their independent authority.

## Invariants

### INV-E1-1: One Canonical TypeId

`symbol_identity::TypeId` is the only TypeId that crosses module boundaries. Other TypeId definitions are implementation-local handles.

### INV-E1-2: TypeVarKind Separation

`TypeVarKind::GenericParam`, `TypeVarKind::InferenceVar`, and `TypeVarKind::LifetimeVar` are distinct types with distinct identities. They hash differently, compare differently, and display differently.

### INV-E1-3: No Lossy Bridge

The bridge from `TypeTerm` (with `TypeVarKind`) to `ShahinType` (flat `TypeVar(usize)`) must not silently discard kind information. The current `pipeline_bridge.rs` conversion is classified as legacy; E1.2 provides the lossless replacement.

### INV-E1-4: Designated Substitution Authority

`type_inference::generics::instantiate_type()` is the designated canonical substitution for `TypeTerm`. Lowering substitutions are legacy/derived until E1.4.

### INV-E1-5: Deterministic Instance Identity

Every monomorphization instance has deterministic identity: the same (function_name, type_arguments) pair produces the same mangled name across compilations.

### INV-E1-6: No Unresolved Variables in MIR

No MIR generated by `arena_to_mir` or `ast_to_mir` may contain unresolved `GenericParam` or `InferenceVar` TypeVars. This is already enforced by the E0.3.1 boundary (`assert_no_unresolved_typevars()` at `arena_to_mir.rs:1085`). This invariant extends that guarantee to cover `TypeVarKind` semantics once the bridge is in place.

### INV-E1-7: Type Engine Remains Shadow

The new type inference engine (`type_inference/`) runs in shadow mode. Compilation errors come exclusively from `SemanticArena`. The type engine produces comparison reports that are printed but never influence compilation output. Promotion to authority requires a separate ADR (E1.3).

## Relationship to E0.3

E0.3 established Arena as the semantic authority and legacy as a verification oracle. E1.1 applies the same pattern to type identity:

```
E0.3:  Arena Semantic  →  authority  |  Legacy Semantic  →  verification
E1.1:  symbol_identity::TypeId  →  cross-module authority
       TypeVarKind  →  canonical kind representation
       instantiate_type()  →  designated substitution authority
```

## Scope

This ADR is **contract-only**. It declares authority ownership without changing implementation. No code is modified, no tests are broken, no behavior changes. Implementation follows in E1.2 (lossless bridge), E1.3 (promotion), and E1.4 (substitution unification).

## Related

- ADR-024: Canonical Identity Architecture (SymbolId as sole identity owner)
- ADR-025: Dual Registration During Identity Migration
- E0.3.1: TypeVar Resolution Boundary
- E1.0: Generics Architecture Audit
