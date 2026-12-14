# E-Series Post-E16 Review — Full Picture & Next-Phase Options

**Status:** INVESTIGATION-ONLY review (no code, no commits). Baseline = `3b2e018` (E16 CLOSED).
**Scope:** F1–F8 findings + E15 runtime evaluation (NEW) + complete E-series snapshot → candidate
next phases for the Director's decision.

---

## 1. Baseline snapshot (official)

Verified against `3b2e018` this review:
- E16 gate 14/14; G1–G9 86/86; E11–E14 89/89; `cargo test --lib` 1681/0/7. No `src/` change.
- **New this review:** E15 runtime evaluation executed (draft was "builds; runtime pending").

### E-series status table (current truth)

| E | Status | Evidence basis |
|---|---|---|
| E3 (G1–G9) | CLOSED | committed gates |
| E11 | CLOSED | `b06aee0` |
| E12 | CLOSED | `2fb13c5` |
| E13 | CLOSED | `4f6439a` |
| E14 | CLOSED | `b7ecb25` |
| **E16 (Core)** | **CLOSED** | `b17f66b` + `3b2e018` — provable subset only |
| **E15** | **RE-CLASSIFY → DEFERRED (feature claims absent)** | runtime eval = **9/15** — see §2 |
| E17 | DEFERRED / feature gap | untyped inference not implemented |
| E18 | DEFERRED / feature gap | traversal/mixed/trait not implemented |
| E19 | DEFERRED / qamar uncommitted | 0% tracked artifact |
| E10 | DEFERRED / real gap | no List/Map kernel kinds |

---

## 2. E15 runtime evaluation against baseline (`3b2e018`)

Ran the draft `tests/e15_generic_function_semantics.rs` (untracked) on the committed API:
**9 passed / 6 failed.** Compiles clean (the map's "builds" claim is true; its "runtime pending"
was never resolved).

The 6 failures are EXACTLY the features E15's gate report claims as done but which are
**absent from the committed tree**:

| Failed e15 test | Draft report claim | Committed reality |
|---|---|---|
| `identity_explicit_argument` | "Removed spurious متغير غير معرّف on valid turbofish" | spurious diag STILL present (F6) |
| `same_type_twice_single_specialization` | same | same (F6) |
| `recursion_guard_terminates` | "call-site dependency discovery makes dependent chains work" | inner callee never specialized (F3/F1) |
| `two_specs_have_distinct_concrete_signatures` | "Boolean seam widened (منطقي)" | `::<منطقي>` does not resolve → 1 spec only |
| `wrong_arity_is_diagnostic_not_ice` | Arabic arity diagnostic | message absent from all `src/` |
| `incompatible_explicit_argument_is_diagnostic` | compatibility diagnostic | message absent from all `src/` |

The 9 that pass are purely direct-call identity/count/IR assertions — the same subset E16
Core already proves. **Governance note:** E15's gate report describes a tree that does not exist
committed (like `qamar`/`type_resolution_pilot`). It is an **uncommitted-feature claim**, not a
buildable-but-pending gate. Recommendation: reclassify E15 with E17/E18 (feature phase owners),
and treat its report as reference material for the phase that will land those features.

---

## 3. Findings F1–F8 — architectural classification

| Finding | Class | Owns the fix | Retires which E-goals |
|---|---|---|---|
| F1 dead dependency edges (`add_dependency` never fires; edges==nodes) | **architectural** (work-list) | monomorphization feature phase | e16_05/06/07 (EXT), E15 #10 |
| F2 no `[M-2]` 4096 ceiling | **architectural/policy** (bound) | monomorphization feature phase | e16_10 |
| F3 untyped-param inference absent | **architectural** (inference) | inference phase | E17 whole; e18_03 result type |
| F4 `جمع(10,"نص")` silent (no conflict diag) | **architectural** (inference diagnostics) | inference phase | E17_04 |
| F5 trait obligations absent (`اضرب("أ","ب")` no `[E20001]`) | **architectural** (trait-aware solving) | trait-aware solver phase | E18_08 |
| F6 turbofish spurious "متغير غير معرّف" | **mechanical** (semantic layer) | semantic-analysis phase | E15 #1/#8; e16 (any sema-harness) |
| F7 Void leakage into operator/assign validation | **architectural** (partially-evaluated types) | inference + partial resolution | E18_01/03 |
| F8 English "Could not resolve..." vs Arabic unification tension | **policy** (diagnostics language) | diagnostics normalization (coordinated with e16_09 re-anchor) | e18_10 intent |

**Cut:** F1/F2/F3/F4/F5/F7 + E15-failures + E17 + E18 form **ONE architectural cluster**:
"Monomorphization Feature Completion" (discovery → structural inference → inference →
obligations → bounded processing → no-Void). F6 and the two missing semantic diagnostics
(arity/compat) are a **smaller semantic-layer cluster**. F8 is a **policy** decision.

---

## 4. Candidate next phases (all gated on Director decision; no code now)

### Option A — Monomorphization Feature Completion (architectural, largest value)
Lands as ONE feature phase (own src changes, its own contract, its own gates), consumed
afterwards by E15/E16-EXT/E17/E18:
- A1 call-site dependency discovery across generic bodies + structural inference (F1, F3-chain,
  E15 #10, e16_05/06/07, real edges)
- A2 `[M-2]` 4096 ceiling + Arabic diagnostic (F2, e16_10)
- A3 untyped-param per-call-site inference → specialization (F3, E17; F4 conflict diag)
- A4 trait-obligation solving on operator solutions via existing authority (F5, E18_08)
- A5 solved-return validation, Void cleanup (F7, E18_01/03)
Retires five defers with one coherent contract. Risk: largest scope; needs strong phase split.

### Option B — Semantic-layer diagnostics completion (small, independent)
- B1 remove spurious turbofish "متغير غير معرّف" (F6; unblocks E15 #1/#8 and any sema-harness)
- B2 add Arabic arity + explicit-arg-compat diagnostics (E15 #6/#7)
- B3 rebuild Boolean seam (`منطقي` turbofish resolution) (E15 #9b)
F6 alone currently corrupts ANY test harness that appends `sema.diagnostics` on explicit
turbofish — small but high-leverage. Independent of A.

### Option C — Diagnostics language policy (F8, tiny decision first)
Decide Arabic unification of English "Could not resolve...", coordinated with re-anchoring
e16_09 to presence-not-language. Pure policy + small test re-anchor.

### Option D — Collections kernel (E10)
List/Map kernel kinds — separate dimension, unaffected by A/B/C.

### Option E — E19/qamar
Deferred until the artifact becomes consumable from integration tests.

---

## 5. Recommendation

The architecture-faithful next step is **Investigation-only scoping of Option A** (the
monomorphization feature master plan): precisely map the committed enqueue path
(`instantiation_cache`, `required_instantiations`, phase ordering in `generate_mir`), the
discovery gap, and where A1–A5 attach — then a Contract, then implementation. Because A1–A5
retire E15's 6 failures + E16-EXT + E17 + E18 together, it is the true next architecture
server for the generics core, without inventing APIs for old fixtures.

Meanwhile **Option B is small and orthogonal**; its pieces are semantic-layer glue that any
future phase (A included) will need. **F8 is a policy decision** that can be taken at any time.

**No code has been written or committed in this review.** Awaiting the Director's choice of
next phase.