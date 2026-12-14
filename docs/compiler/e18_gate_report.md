# E1.8 Gate Report — Type System Completion

**Status:** PASSED
**Date:** 2026-08-24
**Suite:** `tests/e18_type_system_completion.rs` — 10 gates
**Full regression:** 1909 passed / 0 failed
(lib 1664 · architecture 35 · certification_test 10 · E1.1 24 · E1.2 31 · E1.3 26 · E1.4 27 · E1.5 15 · E1.6 12 · E1.7 10 · **E1.8 10** · arena_e2e 45)

---

## THE ONE QUESTION

> هل اكتمل عقد نظام الأنواع — recursion يتوقف، السمات تُحترم، التعليقات الصريحة تشارك في الاستدلال، والتشخيصات موحدة — دون فتح ما أثبتته E0.3–E1.7؟

**Answer: نعم — أربعة بنود، صفر تغيير معماري.**

---

## The four items, what was actually done

### 1. Recursion fixed-point — PROVEN, not rebuilt
The work-list + instance-cache dedup + dependency discovery **is** the fixed
point (bounded by [M-2]). Gates prove it:
- Self-recursion `قوة(أس، ع)` → exactly ONE instance `قوه__ad_ad`.
- Mutual recursion `زوجي ⇄ فردي` → both instances, no false cycle.
- Recursive result propagates as a SOLVED type (`عدد` annotation accepts,
  `نص` rejects).

One real defect found & fixed on the way (**F1** below): inside a template
body, recursive calls inherited the registry's Void placeholder and poisoned
operator validation (`العملية '*' تتطلب أرقاماً وليس Void`). Such calls now
type as Unknown until the instance is solved.

### 2. Trait-aware inference — EXISTING authority only
Body arithmetic over an inference var now records a **قابل_للجمع obligation**
`(var, trait, op)`. Validation happens at instantiation time through the SAME
impl-fact authority used by declared generic bounds
(`type_implements_trait` → authoritative TraitRegistry → legacy facts), with
one language rule: `نص + نص` is concat, exempt for `+` only.
- `اضرب(6، 7)` → clean specialization.
- `اضرب("أ"، "ب")` → `[E20001] النوع 'نص' لا يطبق السمة 'قابل_للجمع' المطلوبة`,
  zero instances, exactly one copy of the message.
- Supporting fix: `check_standard_trait` (the string SSOT) now covers
  قابل_للجمع over the six numerics, mirroring `populate_std_traits`, so
  registry-less consumers agree with the authoritative registry.

### 3. Explicit annotation ↔ inference consistency — REAL BUG FIXED
Mixed signatures (`مزيج(س: عدد، ص)`) previously solved through a positional
zip that bound the FIRST var to the FIRST argument regardless of position —
silently specializing wrong types. Now:
- `InferredFnInfo.var_positions` records each var's parameter index; solving
  aligns through positions in BOTH funnels.
- Annotated parameters participate directly: argument kind must equal the
  declared kind (`مزيج("نص"، 2)` → diagnosed).
- Body-imposed **unary bindings**: `س + ص` with س annotated عدد forces
  αص = عدد; violating calls are diagnosed, never specialized.

### 4. Diagnostics normalization
- English `"Could not resolve concrete types for generic call"` → unified
  Arabic `"تعذر حل الأنواع الملموسة للاستدعاء العام '{}'"`.
- Rejected solutions can surface from two funnels (drain + call-site);
  messages are deduplicated at merge time — each unique diagnostic reports
  once.

---

## Findings ledger

| # | Finding | Action |
|---|---|---|
| F1 | Recursive calls inside template bodies typed Void from pre-solve registry signature → spurious operator diagnostics | Call types Unknown until solved (semantic) |
| F2 | Mixed-signature solving aligned vars positionally from index 0 → wrong specializations possible | var_positions recorded; both funnels align via parameter index |
| F3 | Structural fallback could specialize calls the semantic layer rejected (annotated-param mismatch) — F3-class authority split again | Mismatch validation moved into the shared funnel `implicit_solution_violation`; both funnels reject identically |
| F4 | قابل_للجمع missing from the string SSOT → registry-less consumers disagreed with the registry | check_standard_trait extended to mirror populate_std_traits |

## Invariants

- **[INV-E18-1]** Recursion terminates by construction: cache dedup bounds
  instances per solution set; [M-2] bounds total processing. No cycle
  detection is needed or present on this path.
- **[INV-E18-2]** Every solution that reaches instantiation satisfies ALL
  body-recorded constraints: equalities, unary bindings, trait obligations,
  annotated-parameter kinds. Violation ⇒ diagnostic ⇒ no instance.
- **[INV-E18-3]** Trait impl facts come from ONE authority chain
  (`check_standard_trait` → authoritative TraitRegistry → legacy facts →
  generic impl unification). Inference never invents impl knowledge.
- **[INV-E18-4]** A diagnostic produced by a rejected solution appears at
  most once per compilation, regardless of how many funnels reject it.

## Deferred

- Polymorphic recursion (a recursive call at a DIFFERENT type than any
  external call site) — requires fixed-point iteration over solutions;
  currently falls back to runtime-name path, termination-safe.
- Struct/user-type impls satisfying قابل_للجمع obligations — the authority
  already supports them via generic impl unification; recording obligations
  over struct-typed vars awaits collections (E1.10).
- Option/Result interplay with inference — deliberately deferred to E1.9.

---

## E1 exit contract

| Contract item | Status |
|---|---|
| Type Identity | ✅ E1.1 |
| Generic Syntax | ✅ E1.2/E1.3 |
| Generic Instantiation | ✅ E1.4 |
| Monomorphization | ✅ E1.6 |
| Type Inference | ✅ E1.7 |
| Trait-aware inference | ✅ E1.8 |
| Option / Result | → E1.9 |
| Collections | → E1.10 |
