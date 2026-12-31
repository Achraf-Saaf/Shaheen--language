# E17-CONTRACT — Type Inference Authority Gate (milestone `i9.3`)

**Status:** DRAFT — for Director review. No src edits, no implementation, no commit yet.
**Baseline (proven clean, moved):** `3166cc6` — E16 14/14, A1 8/8, A2 3/3, A3 9/9, A4 10/10, lib 1681/0/7.
**Prior draft artifact (untracked, another wing — NOT touched):** `docs/compiler/e17_gate_report.md`,
`tests/e17_type_inference_authority.rs`. Those describe an **older, different lineage "E1.7"** that claimed
PASSED on a different baseline (1899: lib 1664 etc.). This document does **not** adopt that "PASSED" verdict;
the Director re-opens E17 for the current milestone with binding acceptance below.

---

## 0. Why E17 exists (the single question)

> Can an untyped-parameter function (e.g. `دالة جمع(س، ص) { ارجع س + ص }`) pass from inference
> to MIR specialization — through the existing engine, one path — without ICE, and with
> **authoritative conflict diagnosis**?

The historical E0.3 failure chain (`Unresolved TypeVar → panic`) must be gone. But the milestone's
stipulation — explicitly repeated by the Director — is:

> **وجود `جمع__ad_ad` وحده ليس دليل نجاح. F4 جزء جوهري من E17.**

A single green specialization is **necessary but not sufficient**. E17 succeeds only when all three
acceptance cases below hold together, and specifically when the **conflicting** case is proven to emit
**no instance and no MIR** (F4).

---

## 1. The three binding acceptance cases (unchanged, verbatim intent)

### A. `جمع(10، 20)` → ACCEPT
```
دالة جمع(س، ص) { ارجع س + ص }
دالة main() { متغير ن = جمع(10، 20) }
```
- Inference binds `{س: Number, ص: Number}`.
- Emitted specialization is the **actual** mangled name `جمع__ad_ad` (encoding Number×Number).
- No diagnostics, no ICE, no `__unk`.

### B. `جمع("أ"، "ب")` → ACCEPT (different specialization)
```
دالة جمع(س، ص) { ارجع س + ص }
دالة main() { متغير ت = جمع("أ"، "ب") }
```
- Binds `{س: Str, ص: Str}` → a **different** specialization than A (e.g. `جمع__ns_ns`).
- Two call sites in one program must yield **two distinct instances** (proves per-type monomorphization,
  not a single hardcoded ad).

### C. `جمع(10، "نص")` → F4 — CONFLICT, NO instance, NO MIR
```
دالة جمع(س، ص) { ارجع س + ص }
دالة main() { متغير ن = جمع(10، "نص") }
```
- Body forces `α0 = α1` (the `+` constraint), but the args solve them to different types.
- **Required outcome:**
  1. A user-facing `تعارض`-type diagnostic is produced in the semantic phase.
  2. **No instance is created** for this call (`cache_keys` contains no `جمع` key).
  3. **No (corrupt/leaky) MIR is emitted** for this call; `__unk` absent.
  4. No ICE / no panic / no `unresolved TypeVar` leak.
- **F4 is a hard gate**: `جمع__ad_ad` existing elsewhere in the program must NOT mask C. The assertion
  must verify C's own absence of MIR, not merely a green overall compile.

---

## 2. Acceptance criteria (auditable, test-shaped)

| # | Criterion | Proves | Hard? |
|---|---|---|---|
| AC-1 | A emits exactly one `جمع` specialization, name contains `__ad_ad`, no errors | core path | yes |
| AC-2 | A's solved call flows through the SAME instance-cache authority as declared generics | one path | yes |
| AC-3 | A + B in one program ⇒ two instances (ad + ns) in cache, both in MIR | per-type polymorphism | yes |
| AC-4 | C emits `تعارض` diagnostic, no `جمع` cache key, no MIR leak, no `__unk`, no ICE | **F4 binding** | yes |
| AC-5 | Solved return type is authoritative: `متغير ن: عدد = جمع(10،20)` accepted; `متغير ن: نص = ...` rejected | return-type authority | yes |
| AC-6 | Inferred identity shares the declared-generic mangled shape (`الهوية(س)` vs `الهوية<ت>` at same type) | identity unification | yes |
| AC-7 | Fully-annotated fn (`س: عدد، ص: عدد -> عدد`) emits under plain name `جمع`, no cache keys (legacy untouched) | no regressions | yes |
| AC-8 | Uncalled untyped fn ⇒ no call ⇒ no specialization, no cache keys, no leak | no phantom emission | yes |
| AC-9 | Determinism: identical program compiled twice ⇒ identical MIR names + cache keys | determinism | yes |
| AC-10 | Full committed-tree baseline stays green (A1–A4, E16, lib) on the same commit | no cross-gate regression | yes |

---

## 3. Contract boundary (what E17 will NOT touch)

- **No new solver.** The semantic layer records the inference problem (param vars + equalities +
  result var) and each solved call flows through the **same** monomorphization authority as declared
  generics. (This was the mandate in the prior E1.7 report, and it stands.)
- **WIP stays out.** `src/convert.rs`, `src/ownership_pass.rs`, `src/type_inference/constraint_gen.rs`,
  untracked `src/type_inference/type_resolution_pilot.rs`, and the other-wing E17 drafts must remain
  untouched.
- **Legacy `AstToMir` channel** retirement, **recursive self-inference fixed-point**, and
  **trait-aware solve** are explicitly deferred (out of scope), matching prior deferrals.
- **No broad TypeVar rewrite**, **no lowering changes outside the inference/instantiation seam**.

---

## 4. Acceptance is per-case, not aggregate (the F4 guard)

An implementation that makes A pass but lets C produce *any* instance/MIR is NOT accepted. The E17
verification must:
1. Run each acceptance case as an **independent** assertion (compile the C program alone — not in the
   same compile as A).
2. For C specifically, assert on the **C-only** output: `cache_keys` empty of `جمع`, MIR names contain
   no `جمع__*`, no `__unk`, `ارشادات` contains `تعارض`.
3. Only after A, B, C all independently green, aggregate sanity (AC-10) is a bonus gate, not a substitute.

---

## 5. Implementation plan (ordered, auditable) — NOT to be executed yet

> The Director approves the execution GO separately, after reviewing THE FINAL contract. Nothing below
> runs in this documentation phase.

1. **P0 — Re-baseline proof in a clean worktree** at `3166cc6`: build + full MFC/lib gate, and capture
   the draft `e17_*` tests' current outcome (expected: they describe the older lineage and may not run /
   not be wired into `i9.3`). Record as the pre-state.
2. **P1 — Pin the three acceptance cases as a new, milestone-scoped test module** (distinct name from the
   other-wing `e17_type_inference_authority.rs` to avoid collision) asserting AC-1..AC-9 independently.
   This module is written first and its failures define the work. **C-only isolation is mandatory (F4).**
3. **P2 — Semantics gap**: ensure an untyped-param function is a template under the uniform rule; param
   var allocation idempotent (one TypeVar per param node — INV-E17-3); body constraints recorded → equalities.
4. **P3 — Call-site solve seam**: per-call positional solve + equality validation BEFORE enqueue; any
   violation ⇒ semantic diagnostic (F4) + no instance + runtime-name fallback (INV-E17-2), never a raw
   leak (INV-E17-1).
5. **P4 — Identity/mangling**: solved specializations share declared-generic mangled shape; determinism.
6. **P5 — Full regression** on the committing worktree: E16/A1/A2/A3/A4 + lib + new module all green.

---

## 6. Final contract text to be approved

**FINAL (single-block, for Director sign-off):**

> A function with at least one unannotated parameter is a monomorphization template under the same
> uniform rule as declared generics. Its body records inference equalities; each resolved call is solved
> against those equalities and instantiated through the shared cache. A resolved call emits the proper
> per-type specialization (`جمع__ad_ad` for Number×Number, `جمع__ns_ns` for Str×Str). A call whose
> argument types contradict a recorded body equality is diagnosed with a `تعارض`-type semantic error and
> produces NO instance and NO MIR — this conflict path (F4) is a first-class, individually-tested
> requirement, not a side effect of the green path. `جمع__ad_ad` alone is not success.
