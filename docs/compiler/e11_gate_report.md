# E1.1 Gate Report — Type Identity & Generic Authority Contract

**Date:** 2026-08-24
**ADR:** ADR-028
**Gate tests:** `tests/e11_type_identity_contract.rs` (24 tests)
**Status:** ✅ PASSED — 0 regressions

---

## Invariant Results

### INV-E1-1: One Canonical TypeId
`symbol_identity::TypeId(SymbolId(u32))` is the sole cross-module type identity.
`semantic_arena::TypeId(usize)` is implementation-local. `intern::TypeId(usize)` is generic intern-pool.
All three are distinct Rust types that cannot be confused.

| Test | Result |
|------|--------|
| `inv_e1_1_canonical_typeid_is_symbol_identity` | ✅ |
| `inv_e1_1_arena_typeid_is_distinct_from_canonical` | ✅ |
| `inv_e1_1_intern_typeid_is_distinct` | ✅ |

### INV-E1-2: TypeVarKind Separation
`GenericParam(id)`, `InferenceVar(id)`, `LifetimeVar(id)` are structurally distinct:
- `PartialEq`: all cross-kind comparisons return `false`
- `Hash`: all cross-kind comparisons hash differently
- `Display`: `T#N` vs `α#N` vs `'l#N`

| Test | Result |
|------|--------|
| `inv_e1_2_generic_param_and_inference_var_are_distinct` | ✅ |
| `inv_e1_2_generic_param_and_lifetime_var_are_distinct` | ✅ |
| `inv_e1_2_inference_var_and_lifetime_var_are_distinct` | ✅ |
| `inv_e1_2_same_kind_same_id_are_equal` | ✅ |
| `inv_e1_2_different_ids_same_kind_are_distinct` | ✅ |
| `inv_e1_2_display_distinction` | ✅ |

### INV-E1-3: No Lossy Bridge
**Known legacy limitation.** `term_to_shahin_type(TypeTerm::Var(GenericParam(N)))` produces `ShahinType::TypeVar(N)`.
Kind information is lost. E1.2 must provide lossless bridge. Tests document current lossy state.

| Test | Result |
|------|--------|
| `inv_e1_3_bridge_lossy_generic_param_to_typevar` | ✅ (documented legacy) |
| `inv_e1_3_bridge_preserves_inference_var` | ✅ (documented legacy) |
| `inv_e1_3_bridge_lifetime_var_becomes_unknown` | ✅ (documented legacy) |

### INV-E1-4: Designated Substitution Authority
`instantiate_type(term, substitution_map)` exists, operates on `TypeTerm`, handles primitives, compounds, and empty substitutions correctly.

| Test | Result |
|------|--------|
| `inv_e1_4_instantiate_type_exists_and_operates` | ✅ |
| `inv_e1_4_instantiate_type_preserves_compound` | ✅ |
| `inv_e1_4_instantiate_type_no_subst_returns_original` | ✅ |

### INV-E1-5: Deterministic Instance Identity
`shahin_type_encoding()` is deterministic: same input → same output, different inputs → different outputs.

| Test | Result |
|------|--------|
| `inv_e1_5_same_inputs_produce_same_mangled_name` | ✅ |
| `inv_e1_5_different_types_produce_different_encodings` | ✅ |
| `inv_e1_5_generic_struct_encoding_deterministic` | ✅ |

### INV-E1-6: No Unresolved TypeVars in MIR
Untyped parameters trigger ICE at the TypeVar boundary. Already enforced by E0.3.1.

| Test | Result |
|------|--------|
| `inv_e1_6_untyped_params_trigger_typevar_ice` | ✅ |

### INV-E1-7: Type Engine Remains Shadow
Clean programs pass `check()`. Errors come from `SemanticArena`, not the type inference engine.

| Test | Result |
|------|--------|
| `inv_e1_7_check_errors_come_from_arena_not_type_engine` | ✅ |
| `inv_e1_7_type_engine_does_not_override_arena` | ✅ |
| `inv_e1_7_shadow_mode_does_not_abort_clean_program` | ✅ |

---

## Regression Gate

| Suite | Pre-E1.1 | Post-E1.1 | Delta |
|-------|----------|-----------|-------|
| lib | 1662/0 | 1662/0 | 0 |
| arena_e2e | 45/0 | 45/0 | 0 |
| parity | 9/0 | 9/0 | 0 |
| pipeline (e033) | 9/0 | 9/0 | 0 |
| architecture | 35/0 | 35/0 | 0 |
| C3.1 constant folding | 27/0 | 27/0 | 0 |
| C3.2 DCE | 23/0 | 23/0 | 0 |
| C3.3 canonicalization | 19/0 | 19/0 | 0 |
| C3.4 inlining | 18/0 | 18/0 | 0 |
| **e11_identity_contract** | — | **24/0** | **+24 new** |

**Total: 1871 passed, 0 failed (24 new)**
**Regressions: 0**

---

## Classification

| Artifact | Classification |
|----------|---------------|
| ADR-028 | Contract — truth baseline |
| `tests/e11_type_identity_contract.rs` | Contract tests — no behavior changes |
| INV-E1-3 lossy bridge | Known legacy — E1.2 scope |
| INV-E1-4 canonical authority | Architectural target — E1.4 scope |
| INV-E1-6 untyped params ICE | Enforced by E0.3.1 — no change |

---

## Decision: E1.1 PASSED ✅

Gate is clear. E1.1 artifacts are contract-only, zero regressions.
Proceed to **E1.2 Lossless Type Bridge** (replace INV-E1-3 legacy bridge).
