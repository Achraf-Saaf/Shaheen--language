# P0 Correctness Findings — ADV01 / ADV05 / ADV06

Status: OPEN, assigned Team 1. Filed by Team 2 adversarial verification.
Mandate (director): fix NOW, in parallel with E1.10 Collections.
Forbidden fix shape: `if (...) { return error; }` to silence the gate.
Required shape per issue: Root cause → authority → invariant →
regression test → production fix.
Regression gates live in `tests/e1_or_adv.rs` (Team 2, black-box,
public pipeline, authoritative registry attached).

---

## ADV01 — use-after-move accepted silently 🔴

Program (compiles CLEAN today, gate `adv01_use_after_move_rejected`):

    متغير س = بعض(42)
    طابق س { بعض(ق) => {...} لا_شيء => {...} }
    طابق س { بعض(ص) => {...} لا_شيء => {...} }   ← second use

- Root cause hypothesis: ownership tracking exists semantically
  (E1.7/E1.8), but طابق destructuring binds the payload WITHOUT
  consuming/registering the scrutinee; the second طابق reads س as if
  untouched. The match-lowering path bypasses the move checker that
  plain assignments go through.
- Authority: move/borrow authority belongs to the Type Engine /
  semantic ownership layer (E1.7 lineage). Match lowering must feed it,
  never route around it.
- Invariant: after an arm binds by move out of the scrutinee, ANY later
  use of the scrutinee is a use-after-move diagnostic at the use site.
  Copy-type payloads (عدد) remain exempt (gate adv02 pins this).
- Regression test: `tests/e1_or_adv.rs::adv01_use_after_move_rejected`
  (+ negative control adv02 must stay green).
- Production fix direction: mark scrutinee consumed during pattern
  compilation; consult consumption state in name resolution.

## ADV05 — unresolved generic reaches pipeline silently 🔴

Program (compiles CLEAN today, gate `adv05_unresolved_generic_diagnosed`):

    دالة هوية<ت>(س: ت) -> ت { ارجع س }
    دالة main() -> عدد { ارجع هوية() }

- Root cause hypothesis: E1.7 proved unresolved inference variables
  cannot reach MIR — yet this call produces none: with zero arguments
  there is no constraint site for ت, and the arity mismatch against the
  generic signature is apparently not checked before instantiation/
  codegen, reopening the exact class E1.7 closed through a new seam.
- Authority: parameter binding + inference-variable creation belong to
  semantic call checking; monomorphization must refuse to run without a
  fully substituted signature (RequiredInstantiation precondition).
- Invariant: a call to a generic function whose type parameters are not
  fully determined (by args or turbofish) yields an
  unresolved-type-parameter diagnostic BEFORE MIR; arity mismatch is
  diagnosed independently.
- Regression test: `tests/e1_or_adv.rs::adv05_unresolved_generic_diagnosed`.
- Production fix direction: enforce full-substitution precondition in
  the RequiredInstantiation producer; add generic-callee arity check at
  call typing.

## ADV06 — divergent طابق arm types accepted silently 🔴

Program (compiles CLEAN today, gate `adv06_branch_type_divergence_diagnosed`):

    طابق س {
        بعض(ق) => { ارجع ق }        // عدد
        لا_شيء => { ارجع "نص" }     // نص
    }
    // enclosing fn declared -> عدد

- Root cause hypothesis: ارجع expressions inside طابق arm blocks are
  not unified against the enclosing function return type — arm-block
  returns bypass the return-type check that top-level bodies receive.
  Whether طابق is statement or expression, EVERY ارجع must unify with
  its function's declared return type.
- Authority: return-type unification belongs to the Type Engine;
  block nesting must be transparent to it (same rule that E1.x used for
  nested control flow).
- Invariant: for every function, the set of returned expression types
  across ALL syntactic positions (top-level body, if branches, match
  arms, nested blocks) unifies with the declared return type; violation
  = type-mismatch diagnostic spanning the offending return.
  If طابق is later promoted to an expression form, arms additionally
  require a unified arm type (or an explicit common-type rule) — silent
  acceptance remains forbidden either way.
- Regression test: `tests/e1_or_adv.rs::adv06_branch_type_divergence_diagnosed`.
- Production fix direction: route arm-block ارجع through the same
  return-type unification site as body-level ارجع.

---

## Verification protocol (Team 2)
Each fix lands → Team 2 reruns `e1_or_adv`; the named gate flips green;
adversarial variants around the fix (sibling spellings, nested forms,
turbofish combinations) get added within one cycle. A fix is CLOSED only
when root-cause documentation names the authority that now owns the
invariant.

---

# ROUND 2 VERDICT (director-approved): E1.10 remains OPEN

First fixes verified by Team 2: adv01/05/06 core green, negative controls
intact, ADV06 CLOSED including all siblings. Sibling bands exposed 5 new
violations => two follow-up issues now OPEN for Team 1:

## Verdict matrix
| Contract | Status |
|---|---|
| ADV01 core | PASS |
| ADV01 siblings s01-s03 | FAIL x3 (assignment-move / callee-arg move / nested reuse leak) |
| ADV05 core | PASS |
| s04 partial turbofish | FAIL |
| s06 generic arity | FAIL |
| ADV06 + BAND3 | CLOSED green |

## ADV01-b (P0, OPEN) - director mandate verbatim:
Generalize move-consumption authority. The current resolve_and_move in
visit_conditional_expression is only a syntax-local patch. Ensure non-Copy
consumption is tracked consistently through assignment, call arguments,
match-derived conditionals, and nested consumption, while preserving Copy
exemptions and ADV02.
Target shape: Expression produces non-Copy value -> consumed -> ownership
state updated -> any later use = use-after-move diagnostic. Place+consumption
is the authority, NOT the syntax node name. Locate the EXISTING canonical
consumption point and route bypassing cases into it; no ownership rewrite.

## ADV05-b (P0, OPEN) - director mandate verbatim:
Strengthen generic-call validation.
1. Partial turbofish must reject any unresolved GenericParam.
2. Generic arity mismatch must be rejected before MIR/RequiredInstantiation.
3. Treat full concrete substitution as a precondition for specialization.
Contract chain: generic call -> validate arity -> validate every param ->
all concrete? NO=diagnostic / YES->RequiredInstantiation->MIR. One fix for
the contract, not two patches.

## Rules
Do not modify ADV06 (closed). No unrelated redesigns. After each fix Team 2
runs the corresponding sibling band. E1.10 closes only when ALL sibling
bands + negative controls + full regression are green. E1.11 IO deferred.