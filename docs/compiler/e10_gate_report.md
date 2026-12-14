# E1.10 Collections — Gate Report

**Date:** 2026-08-25
**Status:** Semantic/type gates pass; Array/List element drops are generated recursively; Map value ownership remains incomplete.

---

## Summary

| Metric | Result |
|--------|--------|
| Last successful library run | 1825 passed / 0 failed / 7 ignored |
| E1.10 gates | 9/9 pass |
| Modified ownership integration tests | 7 targets passed (16 tests) |
| MIR collection drop lowering | Array/List nested owned values and Map handle routing covered by unit test |
| Rust regression | Stray source character removed; library and all integration targets compile |
| C array runtime safety harness | 5 checks pass |

---

## Gate Results

| Gate | Test | What it proves |
|------|------|----------------|
| e10_01 | Array annotation resolves to Array kind | `مصفوفه<عدد>` → `ArenaTypeKind::Array(Number, None)` |
| e10_02 | List is distinct from Array | `قائمة<نص>` → `ArenaTypeKind::List(Str)` ≠ Array |
| e10_03 | Map annotation resolves to Map kind | `خريطة<نص، عدد>` → `ArenaTypeKind::Map(Str, Number)` |
| e10_04 | Array MIR generation succeeds | Basic compilation path works |
| e10_05 | List variable declaration compiles | `قائمة<نص>` as variable type flows through pipeline |
| e10_06 | Different element types → different kinds | `مصفوفه<نص>` ≠ `مصفوفه<عدد>` (canonical identity) |
| e10_07 | Array annotation resolves to a collection type | Confirms semantic type resolution; type-specific drop lowering is additionally covered by MIR unit tests |
| e10_08 | Capstone: collection annotation → MIR | End-to-end: annotated variable + function compiles |
| e10_09 | Three collection types are distinct | Array, List, Map have three different repr strings |

---

## Implementation Summary

### Files Modified
- `src/semantic_arena.rs` — Added `ArenaTypeKind::List(TypeId)` and `ArenaTypeKind::Map(TypeId, TypeId)` variants; `register_builtin_generic_collections()`; `resolve_annotation_kind()` collection paths; `is_collection_base()` + `is_collection_type()` + `resolve_collection_annotation()` helpers; `MethodResolution::BuiltinCollectionMethod` variant; `visit_method_call` Path E
- `src/semantic/mod.rs` — Builtin collection name and arity checks
- `src/arena_to_mir.rs` — List/Map semantic-to-MIR mapping and static drop classification
- `src/ast_to_mir.rs` — Static drop classification recognizes only well-formed builtin collection arities
- `src/mir_to_ir.rs` / `src/runtime_abi.rs` — Array/List drops walk and recursively destroy owned elements; Map handles use `shahin_dict_free`
- `src/qamar/runtime.c` / `tests/qamar_array_runtime_safety.c` — Reject overflowing allocations and element-size mismatches, validate descriptors before access, and preserve aliased push input through growth
- `tests/e10_collection_contracts.rs` — 9 semantic/type gate tests; ownership traversal tests were repaired to use current AST syntax and recurse into function bodies

### Architecture Decisions Implemented
1. **Type identity via CanonicalTypeId** (element type), NOT element_size
2. **Ownership decisions are compiler-owned**: runtime stores raw bytes; MIR-to-IR emits recursive drops for owned Array/List elements. Map values remain opaque and are not recursively destroyed.
3. **Three DISTINCT semantic types**: Array, List, Map — NOT aliases
4. **مصفوفه is an alias** for existing `ArenaTypeKind::Array` (handled by `is_array_base`), NOT in `generic_structs`
5. **Runtime representation is not fully verified**: Array/List use the ShahinArray handle path. Map uses the linked-list dictionary runtime; dictionary keys and entries are destroyed, but values remain opaque.

---

## Pre-existing Failures (unchanged from E1.9)

- `differential_different_sources_produce_different_pipeline` — HEAD, pre-existing
- `foundation_audit::tests::check_c4_naming_convention_compliance` — HEAD
- `quality_stress_project_02` — HEAD (49.6s timeout)
- `intern::tests::doctest_inherent_impl` — gcc linker error

---

## What E1.10 Does NOT Cover

- Full collection methods beyond push/get/set/len/insert/remove
- Iterator protocol (will be in a future milestone)
- Nested generics `مصفوفه<خيار< عدد>>` (parser `>>` disambiguation needed)
- Map value ownership: the runtime has a callback-enabled pointer-value dictionary contract, but generic non-pointer Map values are not yet wired to it
- Runtime collection methods beyond the legacy array/dictionary APIs remain outside the E1.10 contract

---

## Next: E1.11 IO / E1.12 Stdlib Foundation
