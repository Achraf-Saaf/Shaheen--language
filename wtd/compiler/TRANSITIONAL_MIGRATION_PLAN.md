# Transitional Paths Migration Plan

This document tracks the migration from transitional/fallback code paths to canonical implementations.

## Current State

| Category | Count | Priority |
|----------|-------|----------|
| 🔴 Critical (Identity/Registry) | 0 | - |
| 🟠 High (Legacy lookup/Adapter) | 33 | Remove first |
| 🟡 Medium (pending_*/Compatibility) | 92 | Migrate to canonical |
| 🟢 Low (Deprecated TODO) | 1 | Cleanup |
| **Total** | **126** | |

## Migration Strategy

1. **Do not remove transitional paths before replacing their usages with canonical equivalents.**
2. Each migration must: reproducer → canonical path → remove transitional → regression test.
3. Tests must remain green after each batch.

## Batch 1: Dead Code & Comments (Low Risk)

- [ ] Remove deprecated adapter comments in `src/lib.rs` (lines 16-17, 19-20, 22-23)
- [ ] Remove unused imports marked deprecated
- [ ] Remove `deprecated` TODOs that reference already-removed code

## Batch 2: High-Priority Legacy Adapters (Medium Risk)

- [ ] `legacy_type_adapter` in `src/ast_to_mir.rs` — replace with `SemanticArena::type_of()`
- [ ] `fallback_locals_count` tracking in `src/arena_to_mir.rs` — remove if unused by diagnostics
- [ ] `legacy_*` lookup functions in `src/arena_to_mir.rs` — replace with canonical symbol lookups

## Batch 3: Pending Buffers Migration (High Risk)

- [ ] Migrate `pending_functions` → `SemanticArena` function registry
- [ ] Migrate `pending_structs` → `SemanticArena` struct registry
- [ ] Migrate `pending_enums` → `SemanticArena` enum registry
- [ ] Migrate `pending_traits` → `SemanticArena` trait registry
- [ ] Migrate `pending_trait_impls` → `SemanticArena` trait impl registry
- [ ] Migrate `pending_struct_methods` → `SemanticArena` method registry
- [ ] Migrate `pending_generic_*` → `SemanticArena` generic registries

## Batch 4: Identity Migration Fallbacks (Critical)

- [ ] Remove `identity_migration` fallback paths
- [ ] Remove `migration_fallback` paths
- [ ] Canonicalize all identity lookups

## Tracking

Run `cargo run --bin xtask -- audit-transitional` to see current count.
Target: < 30 transitional paths by end of stabilization.

## Last Updated

2026-08-04
