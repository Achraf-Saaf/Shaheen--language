# E1.7 Gate Report — Type Inference Authority

**Status:** PASSED
**Date:** 2026-08-24
**Suite:** `tests/e17_type_inference_authority.rs` — 10 gates
**Full regression:** 1899 passed / 0 failed
(lib 1664 · architecture 35 · certification_test 10 · E1.1 24 · E1.2 31 · E1.3 26 · E1.4 27 · E1.5 15 · E1.6 12 · **E1.7 10** · arena_e2e 45)

---

## THE ONE QUESTION

> هل يمكن الآن لبرنامج بمعاملات غير معنّنة أن يمر من الاستدلال إلى MIR متخصص دون ICE — عبر المحرك الموجود، وبمسار واحد؟

**Answer: نعم.**

```
دالة جمع(س، ص) { ارجع س + ص }
دالة main() { متغير ن = جمع(10، 20) }
```

compiles cleanly and emits the real specialization `جمع__ad_ad`. The historical
E0.3 failure chain (`Unresolved TypeVar → panic`) is replaced by:

```
untyped param → InferenceVar (TypeVar(id), allocated once per node)
body walk     → recorded constraints (α0 = α1, result var)
call site     → positional solve + constraint validation
              → InstantiationTarget::Function request
ArenaToMir    → SAME template/instance machinery as declared generics
              → جمع__ad_ad
```

No new solver was built (mandate). The semantic layer records the inference
problem; each solved call flows through the identical monomorphization
authority proven in E1.6.

---

## What E1.7 Found

### F1. Function parameters were visited twice, minting two vars (FIXED)
`visit_function_declaration` walks params once for the signature (registry +
inference recording) and again when the body scope is pushed. The second visit
allocated a **fresh** `TypeVar` per parameter, overwriting the first: the
signature knew `س=α0` while the body used `س=α2`. This is why the original
ICE reported *three* unresolved TypeVars for a two-parameter function.
**Fix:** parameter var allocation is now idempotent — an already-typed param
node reuses its existing var (`semantic_arena.rs`, `visit_function_parameter`).

### F2. Uncalled inferred functions leaked TypeVars into raw emission (FIXED)
An untyped-param function that was never called (or whose call could not be
solved) was still lowered raw, guaranteeing an E0.3.1 leak (previously an ICE).
**Fix (authority decision):** a function with inference-var params is a
template **always**, by the same uniform rule as declared generics — templates
are never emitted; only their specializations are. Unsolved calls fall back to
the runtime-name path exactly as E1.5 defined for declared generics.

### F3. MIR-level call sites ignored body constraints (FIXED)
The E1.5 call-site discovery path specialized any template from positional
argument types alone. For `جمع(10، "نص")` the semantic layer correctly raised
`تعارض أنواع… α0 حل إلى Number بينما α1 حل إلى Str`, yet the MIR layer still
enqueued instance `{0:Number, 1:Str}` — two authorities disagreeing.
**Fix:** before enqueueing, implicit templates validate their recorded
var equalities against the proposed mapping; violating calls are never
specialized (runtime-name fallback; the semantic diagnostic remains the user-
facing error).

### F4. INV-E1-6 pinned the bug as contract (UPDATED)
`inv_e1_6_untyped_params_trigger_typevar_ice` asserted that untyped params
MUST trigger an ICE — codifying the defect E1.7 exists to remove. Rewritten as
`inv_e1_6_untyped_params_never_reach_mir_unresolved`: no panic, clean
diagnostics, unsolved template not emitted. The invariant's guarantee ("no
unresolved TypeVar reaches MIR") is unchanged; its mechanism is now inference
templating instead of crash.

---

## Gates ↔ Mandates

| Gate | Proves |
|---|---|
| `e17_01_the_e03_program_compiles_to_specialized_mir` | THE target compiles, one specialization, solved type عدد |
| `e17_02_inference_chain_reaches_monomorphization_cache` | Solved calls flow through the SAME instance cache as declared generics |
| `e17_03_polymorphic_calls_two_solutions` | Same fn at عدد+عدد and نص+نص → two instances |
| `e17_04_conflicting_solution_is_diagnosed_never_specialized` | تعارض diagnostic; zero instances from a conflicting solution |
| `e17_05_solved_return_type_propagates` | Inferred return type is authoritative (عدد accepts, نص rejects) |
| `e17_06_single_param_identity_matches_declared_generic_shape` | Inferred and declared-generic forms share mangled identity |
| `e17_07_same_fn_two_types_two_instances` | Per-type specialization identity |
| `e17_08_annotated_functions_keep_legacy_emission` | Fully-annotated fns untouched (plain emission, no cache entries) |
| `e17_09_uncalled_untyped_function_unchanged` | No call ⇒ no emission ⇒ no leak |
| `e17_10_no_typevar_leak_and_determinism` | No `__unk`, no leak diagnostics, deterministic identity across runs |

## Invariants

- **[INV-E17-1]** A function whose parameters carry no annotations is a
  monomorphization template. It is never emitted raw; only solved
  specializations exist in MIR.
- **[INV-E17-2]** Every inference-var equality recorded from the body must be
  satisfied by any solution that reaches instantiation; violation = semantic
  error + no instance.
- **[INV-E17-3]** Inference allocates at most one TypeVar per parameter node;
  signature and body can never observe different vars for the same parameter.

## Deferred (explicitly out of scope)

- Legacy channel retirement (`ast_to_mir::AstToMir`) — belongs to its own
  deletion milestone (unchanged from E1.6 report).
- Recursive inferred functions calling themselves with their own inference
  vars: currently fall back to runtime-name path rather than specializing
  (termination-safe; true fix requires fixed-point solving).
- English diagnostic text `"Could not resolve concrete types for generic
  call"` — cosmetic unification deferred.
- Wiring the full `type_inference/` engine (ConstraintGen/TraitAwareSolver)
  behind the recorded-constraint model — the current per-call solve covers the
  mandate's target class; trait-aware inference is the natural E1.8 candidate.
