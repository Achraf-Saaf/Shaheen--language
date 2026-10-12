# E0.3.6 / UNKNOWN-CONCAT-01 — Semantic Typing Investigation

**Status: OBSERVED**
**Classification: Semantic typing policy (not an E4 defect)**
**Scope: position-independent**
**Fix performed: none (investigation only)**
**Date: 2026-08-28**

Discovered by Team 2 sibling probe `c8_16` (and confirmed by `c8_21` / `c8_22`)
during the E4 adversarial closure. Split into an independent finding per
director direction: E4 must not become a container for general typing fixes.

---

## 1. The observed symptom

```shahin
دالة main() -> عدد {
  متغير س = 0;
  س = س + "نص";   // mixed concat — silently accepted
  ارجع 0
}
```

A mixed-concat result assigned to a numeric variable is accepted without any
diagnostic. The same acceptance occurs **outside any loop** (`c8_22`), **inside
a loop body** (`c8_21`), and **in the C-style-for update clause** (`c8_16`) —
identical behavior in all positions.

## 2. Root cause (verified by code trace + probes)

The chain that makes `س = س + "نص"` pass:

```
semantic_arena.rs:4493   operand diagnostic SKIPPED for mixed + (E0.3.6 parity)
semantic_arena.rs:3043-58 result_type_for_operator:
                         Str+Str → Str; num+num → numeric; ANY OTHER MIX → Unknown
semantic_arena.rs:4529-36 visit_infix_expression fallback:
                         result == Unknown  →  Node type := left operand type (FORGED)
                         (if lt also Unknown → rt; else node stays Unknown)
semantic_arena.rs:4481-84 outer "=" checks check_type_compatible(عدد, عدد)
                         → forged number matches → no diagnostic
```

**Correction note.** The earlier E4 draft summary described the mechanism as
"Unknown enters `check_type_compatible`". Precise reading of `:4529-4536` shows
the operative channel is different: when the operator result is `Unknown`, the
fallback **forges the node type from the left operand** (`:4532`). For
`س + "نص"` the concat node is typed `عدد` (left), so the outer assignment check
compares `عدد` vs forged-`عدد` and passes **without Unknown ever reaching the
compat check**. The `Unknown → true` short-circuit (`:2948`) is a distinct,
secondary channel that fires when the forged side is itself `Unknown`.

### 2.1 Order-dependence (asymmetric forgery)

Because the forge takes the **left** operand type, the outcome flips with
operand order:

| Expression | Forged type | Assigned to `س: عدد` | Result |
|---|---|---|---|
| `س + "نص"` | `عدد` (left) | `عدد` vs `عدد` | ACCEPTED (bug) |
| `"نص" + س` | `Str` (left) | `عدد` vs `Str` | REJECTED |

This asymmetry is the fingerprint of the fallback-forge and distinguishes it
from a coherent concatenation rule.

## 3. The two silent-acceptance channels

| Channel | Location | Effect |
|---|---|---|
| (i) Result-forge | semantic_arena.rs:4532-4533 | Unknown-result node is typed as one operand; downstream compares against a definite (wrong) type |
| (ii) Unknown-compat | semantic_arena.rs:2948-2953 (and :4476-77, :2973) | `Unknown` treated as compatible with everything; `lt_unresolved`/`rt_unresolved` skip operator checks; conditions Unknown → allowed |

Both are position-independent and loop-agnostic.

## 4. Operator coverage matrix (Known+Known → Unknown → accepted)

| Operator | Result when mixed | Operand diagnostic | Silent? |
|---|---|---|---|
| `+` Str+Str / num+num | concrete (Str / numeric) | — | no |
| `+` **mixed** (e.g. عدد+نص, Char+نص) | **Unknown** | SKIPPED (E0.3.6 parity, :4493) | **YES — the only fully-silent case** |
| `-` `*` `/` `%` non-numeric mix | Unknown | EMITTED (:4502-4508) | no (error already fired) |
| comparisons `== != < > <= >=` | always Boolean | — | no |
| logical `و أو && \|\|` | always Boolean | — | no |
| `=` (as expression value) | Unknown (`_` default :3075) | compat uses lt/rt directly (:4483) | partial — only if value consumed downstream |
| any unlisted operator | Unknown | none | yes (no such operator in the fixed grammar) |

Consequence: among the currently implemented operators, **mixed `+` is the only
producer of silent Known+Known→Unknown acceptance**. `Char` counts as numeric
(`is_numeric`, :3040), so `Char + "نص"` is also a silent mixed case.

## 5. Downstream consumers hollowed out by the hole

All four are funnels into `check_type_compatible` (`Unknown → true`), so any
`Unknown`-or-forged value flows past them:

| Consumer | Call site |
|---|---|
| infix `=` compatibility | semantic_arena.rs:4483 |
| `ارجع` return-type check | semantic_arena.rs:3944 |
| call argument check | semantic_arena.rs:4442 |
| variable initializer check | semantic_arena.rs:4912 |
| condition-type check | semantic_arena.rs:2973 (not via check_type_compatible) |

## 6. Design questions (for the architecture decision)

### 6.1 Is `Unknown` intended as a recovery mechanism?

Yes — it is seeded liberally as the "no information" sentinel
(`unwrap_or(ArenaTypeKind::Unknown)` at :4470-71, :4547; unknown-name /
unresolved fallbacks). The problem is its **downstream semantic**: the arena
phase treats `Unknown` as *universally compatible* (option B), which turns the
recovery sentinel into silent acceptance.

### 6.2 Is a deferred mechanism available? (the A/B question)

- `ArenaTypeKind::TypeVar(id)` is the *deferred* variant (option A spirit):
  a `TypeTerm`-based constraint system exists in
  `type_inference/constraint_gen.rs` (`emit_eq`, `fresh`, `TypeTerm::Unknown`,
  solver resolution). 
- However, during the arena phase even `TypeVar` accepts everything
  (`:2951-2953`, deferred to monomorphization). 
- So today **both** Unknown and TypeVar behave as option B at check time; the
  deferred subsystem exists but is not fed by arena-phase unknown operator
  results.

The architecture decision "What does Unknown mean?" is therefore real:
A) *"not yet inferred"* (must not silently accept — should defer or error), or
B) *"accept anything for now"* (current behavior, documented as recovery).

### 6.3 Would a fix break E0.3.6 parity?

The parity guarantee (`:4489-4492`) is that the **mixed-concat expression itself
is diagnostic-free** (legacy accepted `اطبع("نص" + 1)`).

- **Option F1** (type mixed `+` as `Str`): keeps the expression valid (it is a
  string) but newly rejects mixed concat *used where a definite non-string type
  is expected* (numeric assignment / numeric return / numeric arg). Those uses
  were previously accepted only via the forge channel — legacy behavior there
  is UNCONFIRMED and needs an oracle probe → **parity risk: MEDIUM, contingent
  on oracle**.
- **Option F2** (stop forging at :4532; leave `Unknown` and decide its meaning):
  full A/B decision, far-reaching across all consumers in §5 → **risk: HIGH**.

### 6.4 Options table (no implementation this round)

| Option | Change | Risk | Notes |
|---|---|---|---|
| F1 | mixed `+` → `Str` in `result_type_for_operator` | MEDIUM | Minimal; surfaces downstream mismatches naturally; concat validity preserved; needs oracle probe for numeric-context parity |
| F2 | remove forge fallback (:4532) | HIGH | Depends on late Unknown semantics decision (A vs B) |
| F3 | error-type for Unknown-result ops | HIGH | New `ErrorType` concept ripples through the type algebra |
| F4 | keep current behavior + document | none | Hole remains; honest recovery semantics (option B) |
| F5 | feed unknown-result ops into `constraint_gen` deferred terms | MEDIUM-HIGH | Unhooks arena from decision; needs arena↔TypeTerm bridge |

## 7. Evidence

- `tests/sh_audit_e4_control_flow.rs`: `c8_16` (update), `c8_21` (body),
  `c8_22` (flat) → ACCEPTED; `c8_23` (plain Str RHS in update) → correctly
  REJECTED, proving update-clause `=` typing is intact.
- MIR continue-semantics proof: unaffected (`sh_audit_cfor_continue_semantics` PASS).

## 8. Recommendation (pending director decision)

1. Do not reopen E4; treat this as an independent semantic-typing finding.
2. Before any fix: run an **oracle probe** against the legacy analyzer for
   mixed-concat used in numeric contexts (assignment / return / argument) to
   establish the parity contract precisely — this determines whether F1 is
   parity-safe.
3. Gate the A/B «meaning of Unknown» decision separately from any operator-level
   fix.

## 9. Oracle Probe (2026-08-28) — RESULT ESTABLISHED

Differential run: legacy `SemanticAnalyzer` (oracle) vs arena, same parse +
normalize, semantic phase (test: `tests/unknown_concat_oracle_probe.rs`).

| Probe | Context | Legacy (oracle) | Arena | |
|---|---|---|---|---|
| p1a | `س = س + "نص"` (عدد+نص→عدد) | **REJECT(1)** | ACCEPT | c8_16 shape |
| p1b | `س = "نص" + س` (نص+عدد→عدد) | **REJECT(1)** | REJECT(1) | order-swapped |
| p1c | `ع = "نص" + س` (untyped decl) | **REJECT(1)** | ACCEPT | |
| p3a | `أ = أ + ب` (Str+Str) | ACCEPT | ACCEPT | valid concat ✓ |
| p3b | `ع = "نص" + "سطر"` (decl) | ACCEPT | ACCEPT | valid concat ✓ |
| p2a | `ع = س + "نص"` (untyped decl) | **REJECT(1)** | ACCEPT | |
| p2b | `ارجع س + "نص"` (→عدد) | **REJECT(1)** | ACCEPT | |
| p2c | `خذ(س + "نص")` (param عدد) | **REJECT(1)** | ACCEPT | |
| p2d | `اذا (س + "نص")` (condition) | REJECT(3) | REJECT(1) | both reject |
| p2e | `س + "نص";` (expr stmt) | **REJECT(1)** | ACCEPT | |
| p5a | `ع: عدد = (ص = س)` (`=`-expr) | ACCEPT | ACCEPT | `=` channel NOT a deviation |
| p5b | `ع = (ص = س)` (`=`-expr untyped) | ACCEPT | ACCEPT | `=` channel NOT a deviation |

### Conclusions (evidence-based)

1. **The legacy oracle REJECTS mixed concat in every numeric-consumed context**
   (`تضارب في الأنواع: عدد لا يتطابق مع نص`). Pure Str+Str concat (p3a/p3b) and
   `=`-as-expression (p5a/p5b) are accepted by both — the `=` Unknown channel is
   **not** a deviation and must not be conflated with mixed `+`.
2. **The E0.3.6 parity comment at semantic_arena.rs:4489-4492 is refuted for
   consumed contexts**: legacy did NOT silently accept mixed concat feeding
   numeric expectations. Arena's diagnostic-bypass at :4493 therefore preserves
   a parity that never existed — the arena is the deviating side.
3. **Order-dependence**: arena's p1a ACCEPT / p1b REJECT asymmetry is purely the
   forge artifact (forge takes LEFT type). The oracle rejects BOTH orders.
4. **Condition context** is already aligned (both reject) because the forged
   type is non-Boolean and `check_condition_boolean` (:2973) fires — this is why
   c8_16-style slippage did not extend into conditions.

### Updated decision input

The fork the director set is now resolved by evidence: **oracle confirms mixed
concat is NOT a silently-accepted language behavior.** The arena must align.
Among F1-F5, **F1 (mixed `+` → Str)** is the minimal, oracle-consistent option:
- Pure concat stays valid (p3a/p3b unchanged).
- Numeric-consumed contexts then emit `عدم تطابق النوع` (parity restored for
  p1a/p1c/p2a/p2b/p2c/p2e).
- Order artifact disappears (both orders → Str → identical verdicts).
- `=`-expr channel untouched (p5a/p5b unaffected).

Remaining risk before implementation: confirm the narrow expression-only usage
(legacy may have accepted mixed concat where its result is *discarded* in a
concat-only position — p2e shows even expr-statement is rejected, so risk is
low). **Still deferred — no implementation, per director order.**

## 10. Status

```
E0.3.6 / UNKNOWN-CONCAT-01
Status: OBSERVED — oracle established (2026-08-28)
Classification: Semantic typing policy — arena deviation from legacy oracle
Implementation: NONE
Decision: DEFERRED — F1 recommended, pending director go-ahead
Scope: position-independent; NOT an E4 defect; not a `=`-channel issue
```