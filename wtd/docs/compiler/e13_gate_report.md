# E1.3 Gate Report — Type Engine Pilot Authority (Incremental Promotion)

**Date:** 2026-08-24
**Gate tests:** `tests/e13_type_engine_authority.rs` (26 tests)
**Status:** ✅ PASSED — 0 regressions

---

## What E1.3 Delivered

### Classification System

Per-fact comparison of legacy vs engine results:

| Classification | Meaning | Blocks Promotion? |
|---------------|---------|-------------------|
| `Match` | Identical representation | No |
| `LegacyOnly` | Only legacy has this fact | No |
| `EngineOnly` | Only engine has this fact | No |
| `SemanticEquivalent` | Different surface, same meaning | No |
| `RealDivergence` | Real disagreement | **YES** |

### TypeResolutionPilot

Dual-execution pilot that:
1. Runs both legacy SemanticArena and new Type Engine
2. Classifies every fact per-fact
3. Exposes `promotion_safe()` — true only when zero REAL_DIVERGENCE
4. Does NOT change any compilation behavior (observation only)

### Semantic Equivalence Rules

| Pattern | Why Equivalent |
|---------|---------------|
| `TypeVar(N)` ↔ `αN` | Same variable, different notation |
| `TypeVar(N)` ↔ `InferenceVar(N)` | Same variable, different notation |
| `Void` ↔ `Unknown` | Empty function return inferred vs unresolved |
| Arabic ↔ English type names | `عدد` = `Number`, `نص` = `Str`, etc. |

---

## Authority Matrix (Post-E1.3)

This is the authority state after E1.3 pilot infrastructure is in place.

### Type Engine Authority Status

| Domain | Engine Authority? | Legacy Role | Evidence |
|--------|------------------|-------------|----------|
| **Error detection (semantic)** | ❌ Shadow | ✅ Authority | SemanticArena is sole error source (E0.3.6) |
| **Variable type resolution** | ⚠️ Pilot observation | ✅ Authority | Engine resolves explicit annotations; legacy sometimes misses |
| **Function signature resolution** | ⚠️ Pilot observation | ✅ Authority | Both produce signatures; different naming conventions |
| **Struct/enum type resolution** | ❌ Shadow | ✅ Authority | Engine doesn't populate struct field types |
| **Trait impl tracking** | ❌ Shadow | ✅ Authority | TraitRegistry is authoritative (E0.3.2+) |
| **Generic param representation** | ✅ Lossless (E1.2) | N/A | BridgeType preserves TypeVarKind |
| **TypeVarKind separation** | ✅ Proven (E1.1) | N/A | GenericParam ≠ InferenceVar ≠ LifetimeVar |
| **MIR generation** | ❌ | ✅ Authority | arena_to_mir is sole MIR source |
| **Monomorphization** | ❌ | ✅ Authority | arena_to_mir handles generics |
| **LLVM IR generation** | ❌ | ✅ Authority | mir_to_ir is sole IR source |

### Key Finding

The type engine is **more precise** than legacy for explicit type annotations:

```
Source:  متغير س: منطقي = صحيح;
Legacy:  VariableType { name: "س", type_str: "Unknown" }
Engine:  VariableType { name: "س", type_str: "Boolean" }   ← CORRECT
```

The legacy SemanticAnalyzer doesn't track variable types from explicit annotations in all cases. The new engine correctly resolves them. This is `BugOldEngine` territory.

### Promotion Decision

**E1.3 does NOT promote any domain to engine authority.** It establishes the observation infrastructure. Promotion requires:

1. ClassificationReport with zero REAL_DIVERGENCE on a representative test suite
2. Explicit gate approving which domain(s) to promote
3. Fallback mechanism if engine authority causes regressions

**Next: E1.4** will evaluate which domain(s) to promote first based on this classification data.

---

## Files Modified

| File | Change |
|------|--------|
| `src/type_inference/pipeline_bridge.rs` | Added `FactClassification`, `ClassificationReport`, `classify_fact()`, `classify_all()`, semantic equivalence rules |
| `src/type_inference/type_resolution_pilot.rs` | NEW: `TypeResolutionPilot` with `run_pilot()` and `run_pilot_from_source()` |
| `src/type_inference/mod.rs` | Added re-exports + `type_resolution_pilot` module |
| `tests/e13_type_engine_authority.rs` | NEW: 26 gate tests |

---

## Regression Gate

| Suite | Pre-E1.3 | Post-E1.3 | Delta |
|-------|----------|-----------|-------|
| lib | 1662/0 | 1664/0 | +2 (pilot unit tests) |
| arena_e2e | 45/0 | 45/0 | 0 |
| parity | 9/0 | 9/0 | 0 |
| pipeline (e033) | 9/0 | 9/0 | 0 |
| architecture | 35/0 | 35/0 | 0 |
| C3.1 | 27/0 | 27/0 | 0 |
| C3.2 | 23/0 | 23/0 | 0 |
| C3.3 | 19/0 | 19/0 | 0 |
| C3.4 | 18/0 | 18/0 | 0 |
| e11_identity_contract | 24/0 | 24/0 | 0 |
| e12_lossless_bridge | 31/0 | 31/0 | 0 |
| **e13_engine_authority** | — | **26/0** | **+26 new** |

**Total: 1936 passed, 0 failed (28 new)**
**Regressions: 0**

---

## Decision: E1.3 PASSED ✅

Classification infrastructure operational. Pilot proves both engines run side-by-side without conflict. Authority Matrix documented. No authority has been switched — E1.4 will decide which domain to promote first.
