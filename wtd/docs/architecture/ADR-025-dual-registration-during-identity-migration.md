# ADR-025: Dual Registration During Identity Migration

**Status:** Accepted

**Date:** 2026-08-01

**Context:** I11 introduces a canonical identity system (`CanonicalSymbolTable`, `SymbolId`, `TraitId`, `TypeId`, `FunctionId`). The current compiler registries are string-keyed (`HashMap<String, ...>`), and are consumed by frozen stages such as `arena_to_mir.rs` (I9 specialization) and `trait_checker.rs` (coherence). These consumers must keep working unchanged until the canonical pipeline replaces them (I11.0.5 Phase 4.4). The canonical identity system and the arena pipeline currently use two independent identity systems with no bridge; Phase 4.2A established that bridge.

## Problem Statement

A naive replacement migration — swapping the internal storage of a registry from string keys to canonical identities — is impossible today without either:

1. Modifying frozen consumers (`arena_to_mir.rs`, I9 candidate providers), or
2. Deriving the legacy string-keyed view from the canonical store.

Option 2 is rejected because the canonical store intentionally loses information (see Rejected Alternative below).

## Decision

**Canonical registries are write-through during migration. Legacy registries remain read-only consumers until decommissioned.**

During the I11 identity migration, every semantic entity is registered into both:

- **Legacy registries** — temporary compatibility storage consumed by the old pipeline.
- **Canonical registries** — the future source of identity.

The **semantic analyzer is the single producer** of this information. Both registries are populated from the same analysis event; neither is derived from the other.

```
Semantic Analysis (single producer)
        |
        +----------------+----------------+
        |                |                |
        v                v                v
Legacy Registry     Canonical Registry  (identity bridge)
(compatibility)     (future pipeline)   CanonicalSymbolTable
```

Consequences:

- `get_trait_impls()` continues to return the string-keyed `TraitImplRegistry` unchanged until Phase 4.4.
- `arena_to_mir.rs`, candidate providers, and `trait_checker.rs` require no modification during migration.
- The canonical registry is the migration target; the legacy registry is deleted in I11.0.5 Phase 4.4 once all consumers read canonical identity directly.

## Rejected Alternative

### Canonical → Legacy reconstruction

Deriving the legacy string-keyed registry from the canonical store (e.g., rebuilding `ShahinType` from canonical `TypeId`s) was considered and rejected.

**Reasons:**
- **Information loss:** The canonical store does not retain the full `ShahinType` representation (struct field lists, `TypeVar` identity, generic structure) or registry metadata such as `ImplOrigin`.
- **Semantic divergence risk:** Reconstruction can silently change values, producing a different view than the original analysis.
- **Violates INV-MD9 / INV-MD10:** Reconstruction would make the canonical store appear to own data it cannot faithfully reproduce.

The only safe direction is: source of truth (semantic analysis) → both registries. This is the write-through rule.

## Migration Phases

- **4.2A (done):** Bridge Identity Systems — wire `CanonicalSymbolTable` into `SemanticArena`; `TraitInfo.trait_id` carries a real `TraitId`.
- **4.2B:** Function and Method Identity Bridging — methods, `struct_methods`, function metadata, generic metadata.
- **4.2C:** Dual Registration — write both registries from the same analysis events.
- **4.4 (future):** Remove legacy registry once all consumers read canonical identity.
