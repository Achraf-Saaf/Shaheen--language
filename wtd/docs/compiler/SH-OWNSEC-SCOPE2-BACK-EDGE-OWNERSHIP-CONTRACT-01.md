# SH-OWNSEC SCOPE 2 — BACK-EDGE OWNERSHIP CONTRACT 01

**Contract ID:** SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01
**Subject:** Scope 2 — Loop-sensitive ownership dataflow (Arena path): the `BACK-EDGE-PRECISE` rule
**Authority:** Architectural lead — *TEAM 2 — FINAL DIRECTIVE (Scope 2 / Repository Identity Correction + Back-Edge Ownership Contract)*
**Decision status:** **RATIFIED (C2 — Bug Fix), Amendment 01** — the `BACK-EDGE-PRECISE` rule and its accept/reject conditions (§2, §4, §5) are ratified as the Scope 2 contract (see §13). *(Original status: "AUTHORIZED — documentation and contract reconciliation only"; preserved as history.)*
**Implementation status:** **NOT AUTHORIZED**
**Mode:** READ-ONLY. No source, test, fixture, spec, or contract file was modified by the producing task; no build, no test execution, no Git mutation, no GitHub write. Amendment 01 adds documentation only.
**Date:** 2026-10-11 (Amendment 01: 2026-10-11)

### Amendment history

| # | Date | Authority | Change | Sections affected |
|---|---|---|---|---|
| **01** | 2026-10-11 | Architectural lead — *TEAM 2 — Scope 2 Contract Ratification / Implementation Readiness* | Ratify the contract in place under classification **C2 (Bug Fix)**; add the adjudicated `ownsec_10`/`v04` outcome, the single-execution-break-control-vs-reachable-violation distinction, testable acceptance criteria (minimal in-tree corpus contract), proof obligations, and the Scope 1 enforcement-authority dependency. **§0-§12 are preserved verbatim.** | header; **§13** (new) |

---

## 0. Provenance and scope of this contract

This document is the **Scope 2 contract**. It adopts the architectural decision **`BACK-EDGE-PRECISE`** as a
*decision* (not an implementation authorization). It is a **contract artifact**, not an exploration report
and not a parallel copy of an existing contract.

**Was there an existing Scope 2 contract to update?** No. Identification by evidence:

| Candidate examined | Evidence | Why it is not "the existing Scope 2 contract" |
|---|---|---|
| `SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md` §6 "Scope 2 — Loop-sensitive ownership dataflow" | plan lines 195-206 | This is the *plan/scope definition* (mode: "READ-ONLY INVESTIGATION AND PLANNING — implementation authorization: NONE"). It is a delivered planning artifact, not a contract, and it is not modified here. |
| `decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` | full read | A **frozen-candidate gate-centric** contract (sole verdict authority = the Gate). It does not define loop/back-edge move rules and MUST NOT be modified. |
| `spec/04_ownership.md` (FROZEN), `spec/04_ownership_freeze.md` (FROZEN) | full read | The frozen language contract. It defines INV-MEM-05 and move semantics but is **silent on loop back-edge** semantics. Not modified; used as the conformance baseline (§11). |

No dedicated, non-frozen Scope 2 *contract* document could be identified by evidence. Per the directive
("create or update the existing Scope 2 contract document … instead of creating a new exploration report or
a parallel copy"), this document is therefore **created** as the single Scope 2 contract — it is a contract,
not an exploration report, and it does not duplicate a pre-existing contract.

---

## 1. Authority, repository, and account identity (mandatory correction)

Every statement below is bound to the local evidence that proves it. Values were measured **read-only** in
this task; no Git setting was changed.

| Role | Value (as proven) | Source of the evidence |
|---|---|---|
| **Local working repository** (git toplevel) | `A:\wtd` | `git -C A:\wtd rev-parse --show-toplevel` → `A:/wtd` |
| **Compiler crate** | `A:\wtd\wtd` (`A:\wtd\wtd\.git` is a gitfile; not an independent repo) | `git ls-files --error-unmatch wtd/src/ownership_pass.rs` succeeds at toplevel `A:/wtd` |
| **Observed branch** | `milestone/i9.3` | `git -C A:\wtd rev-parse --abbrev-ref HEAD` |
| **Observed HEAD** (full id) | `7642a685245effb5ac69594dc9ac4ac165b52bfe` | `git -C A:\wtd rev-parse HEAD` |
| **Observed local origin** | `https://github.com/GoldenCodeSaaf/wtd.git` (fetch + push) | `git -C A:\wtd remote -v` |
| **Separate migration target** | `Shahin-Programming-Language/shahin-language` | Migration-path identity documented in `AO10-…`/`AO11-…`; **not** a remote of `A:\wtd` |

**Mandatory separation (non-interchangeable identities):**

- `A:\wtd` / `milestone/i9.3` / `7642a68…` is the **local working repository** and the **only** execution
  context for Scope 2.
- `GoldenCodeSaaf/wtd` is the **observed local origin only** — *local context, not an approved push
  destination*.
- `Shahin-Programming-Language/shahin-language` is a **separate migration target** — *not the Scope 2
  execution repository*.

**Discrepancy check.** The directive's supplied identity data (`A:\wtd`, branch `milestone/i9.3`, HEAD
`7642a68`, origin `GoldenCodeSaaf/wtd`, target `Shahin-Programming-Language/shahin-language`) **match the
measured evidence exactly**. No discrepancy was found; nothing was "corrected" by changing a Git setting or
assuming an alternative name.

### 1.1 Preservation state (read-only, measured this task)

| Item | Measured value |
|---|---|
| `git status --porcelain` | **226** = **54** modified/deleted + **172** untracked |
| staged entries | **0** |
| `git stash list` | **2** |
| `git show-ref` count | **38** refs |

These match the directive's stated baseline; all pre-existing dirty and untracked work is preserved.

---

## 2. The adopted decision — `BACK-EDGE-PRECISE`

**`BACK-EDGE-PRECISE`**

1. A move is **NOT rejected merely because it occurs inside a loop.**
2. A case **must be rejected** when ownership-flow evidence proves that the moved value **can cross a loop
   back-edge and then be used or moved again** without correct re-initialization on the relevant path.
3. A case **must be accepted** when the evidence proves there is **no violation**, including moves that are
   correct both inside and outside a loop.
4. The Arena path **must not silently accept** a back-edge re-move that the Legacy path rejects with
   `E40001` (`Use of moved value`).
5. The **v04 single-iteration decision** is preserved as established in the prior record (§6). It is **not**
   reinterpreted or changed without evidence and a documented conflict.

This decision is a *rule*. It does **not** by itself authorize implementation, and it does **not** choose the
enforcement mechanism (see §10 and §11).

---

## 3. Ownership and control-flow invariants

### 3.1 Ownership invariants (from the FROZEN spec `spec/04_ownership.md`)

| ID | Invariant (frozen) | Relevance to Scope 2 |
|---|---|---|
| **INV-MEM-05** | No Use-After-Move — using a value after it has been moved is a compile-time error (`spec/04_ownership.md:28,335`) | The invariant Scope 2 refines at loop back-edges. |
| **INV-MOVE-02** | Reassignment of a moved variable is allowed only when the variable is **re-initialized** (`:173,342`) | The "correct re-initialization" clause in §5. |
| **INV-MEM-02** | Ownership is explicit — a single owner at any point in time (`:25`) | Basis for "one moved state per place". |
| **INV-MEM-09** | No double-free (`:32,339`) | The historical runtime symptom; note the correct attribution (§6). |

The frozen spec contains **no rule that a move inside a loop is intrinsically invalid**. `BACK-EDGE-PRECISE`
is a **precision of INV-MEM-05 at loop back-edges**, not a new ownership semantic (§11).

### 3.2 Control-flow (back-edge) definition

- A **loop** `L` has a header node and at least one **back-edge** `b → h` (a CFG edge that returns to `h`).
- A program point `M` (a move of place `p`) is **repeatable** iff `h` dominates `M` and `M` can reach `b`
  (equivalently: `M` lies on a CFG cycle of `L`).
- A move `M` is **back-edge reachable** iff there exists a CFG path from `M` back to `M` that traverses a
  back-edge of `L`.
- A loop **re-executes** `M` iff `M` is repeatable and no `break`/`return`/`continue`-to-exit (or any
  control transfer that leaves `L`) **dominates the back-edge** on every path from `M` to `b`.

### 3.3 As-built analysis state (CURRENTLY IMPLEMENTED — not correctness)

Verified read-only in this task:

| Fact | Anchor (current tree) |
|---|---|
| The while-loop body is walked **exactly once** (visit condition → enter scope → visit body → exit scope); no fixpoint, no back-edge re-walk | `wtd/src/ownership_pass.rs:561-569` (`fn visit_while_statement`) |
| The general loop expression body is likewise walked **once** | `wtd/src/ownership_pass.rs:729-745` (`fn visit_loop_expression`) |
| Ownership diagnostics are **advisory** on `--arena`: the block prints `✅ تحليل الملكية ناجح!` on success, else prints `⚠️ نتائج تحليل الملكية:` + diagnostics, and **does not exit** | `wtd/src/main.rs:1403` (`ownership.run`), `:1405` (`if ownership.valid()`), `:1411-1419` (advisory print, no `exit`) |
| The arena pipeline (thus the OwnershipPass) runs only under `--arena` | `wtd/src/main.rs:1281` (`if use_arena {`), `:783` (`use_arena` detection) |

**Consequence:** the OwnershipPass cannot see a second iteration's move today, because it never models the
back-edge. This is the *mechanistic* statement of GAP-01.

---

## 4. Precise accept/reject conditions at the loop back-edge

For a move `M` of a **non-Copy** place `p` (including a struct/enum field/place) inside a loop `L`:

### 4.1 REJECT conditions (all of R1–R3 must be proven by ownership-flow evidence)

- **R1 — Move of a non-Copy place.** `M` moves `p`; `p`'s type does not implement Copy (`نسخ_مباشر`) and is
  not Copy-derived (§3.8/§3.9 constituent rule). Copy moves are out of scope (see A4).
- **R2 — Repeatable / back-edge reachable.** `M` is repeatable in `L` and **can reach `M` again across a
  back-edge** (no guaranteed single-pass exit dominates the back-edge from `M`). This is exactly the
  condition that separates v01/v02 (reject) from v04/`ownsec_10` (accept).
- **R3 — No correct re-initialization on the returning path.** Along the back-edge path from `M` back to
  `M`, `p` is **not** provably re-initialized (INV-MOVE-02) before `M` re-executes; therefore on
  re-execution `p` is in the *moved* state and is moved (or used) again.

**Effect of REJECT:** ≥ 1 `UseAfterMove` diagnostic; non-zero process exit when `--force` is absent; **no MIR
emission and no executable produced** (§8).

### 4.2 ACCEPT conditions (any one suffices; emits no `UseAfterMove` for `p`)

- **A1 — Not in a repeatable loop.** `M` is outside any loop, or the enclosing construct cannot re-execute
  `M`.
- **A2 — Single-iteration / back-edge unreachable from `M`.** A control transfer that leaves `L`
  (`break`/`return`, i.e. `اكسر`/`ارجع`) **dominates the back-edge** on every path from `M`, so `M` executes
  at most once. *(This is the v04 / `ownsec_10` class.)*
- **A3 — Correct re-initialization.** On every path that returns to `M` across the back-edge, `p` is
  provably re-initialized (INV-MOVE-02) before `M` re-executes.
- **A4 — Copy place.** `p`'s type is Copy; no move occurs (INV-MEM-05 is not engaged).

### 4.3 Explicit non-conditions (must NOT trigger rejection)

1. **Loop membership alone.** "The move is inside a loop `{ … }`" is **not**, by itself, a rejection reason.
   This is the defining difference from the rejected *conservative loop-move rejection* alternative.
2. **Statically-false-or-once condition without back-edge traversal.** If evidence shows the back-edge is not
   traversed after `M` (A2) — even if the loop header's condition is not a literal constant — the case is
   accepted.
3. **Copy moves inside a loop** (A4), e.g. `v03_bounded_num.sha`.

### 4.4 Legacy parity requirement

Whenever the conditions of §4.1 hold, the Arena path's verdict class must equal the Legacy path's class. In
particular, Arena **must not** silently accept a back-edge re-move that Legacy rejects with `E40001`
(decision clause §2.4).

---

## 5. Correct re-initialization handling

A moved place may become valid again only by **re-initialization**, never by a mere read (frozen
INV-MOVE-02, `spec/04_ownership.md:164-173`):

- **Valid re-initialization** (clears the moved state for the return path): assignment of a fresh,
  well-defined value into the whole place (`p = <expr>`), or a whole-place rebinding that re-establishes
  ownership.
- **Invalid "re-initialization"**: conditional re-initialization that does not dominate the back-edge path to
  `M`; partial re-initialization of a different field; a read of `p` (which is itself a use-after-move).

**Paths that prove validity (required evidence shape for A3):**

1. **Unconditional pre-reinit on the cycle:** the move `M`, then an unconditional `p = <fresh>` that
   dominates the loop back-edge, then the back-edge returns to `M`. → A3 accept.
2. **Reinit on every branch to the back-edge:** all CFG paths from `M` to the back-edge contain a `p = <fresh>`
   assignment dominating the back-edge. → A3 accept.
3. **No path to the back-edge after `M`:** every path from `M` leaves `L` before the back-edge (A2). →
   accept.
4. **A path to the back-edge without reinit:** ∃ a path `M → … → back-edge` with no `p = <fresh>`
   dominating the back-edge, and `M` dominated by the loop header. → R3 reject.

*(These path shapes are the contract's obligation. No CFG/dominator analysis implementing them exists in the
current tree; see §9 proof obligations.)*

---

## 6. Reconciliation with the `v04` single-iteration decision

**The established `v04` record (preserved, not reinterpreted).** The fixture
`v04_bounded_break.sha` is:

```shahin
دالة main() -> عدد { متغير س = "نص"; متغير ت = 0; طالما (ت < 2) { متغير ص = س; اكسر } ارجع 0 }
```

It is recorded in the prior plan as *"string move + `اكسر`, **one iteration**"*
(`SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md:66`). Its **ownership verdict is accept**; its historical
runtime crash `0xC0000374` was attributed — with the corrected root cause — to the **Scope 6 arena-path
aliased-drop double-free (moved-from source dropped), i.e. NOT a loop re-move** (plan §2.3 item 3, §2.4,
N1/N4; §3). Scope 6 is **CLOSED — RECONCILED** (`AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md`), and the v04
fixture runs clean afterward (`SH-OWNSEC-S6-CLOSURE-REVIEW-01.md:163`).

**Reconciliation.**

- `v04` executes its body **exactly once** (unconditional `اكسر` precedes any back-edge). Under
  `BACK-EDGE-PRECISE` this is **A2 (accept)**. The v04 ownership verdict therefore stays **accept**, exactly as
  the prior record establishes.
- The v04 *crash* attribution to Scope 6 is **preserved**; `BACK-EDGE-PRECISE` does **not** move, absorb, or
  reinterpret the v04 double-free finding. Scope 6 is not reopened (§9).
- The v04 single-iteration behavior is **not** re-interpreted as a loop re-move, and it is **not** flagged as
  a Scope 2 defect.

**Documented conflict (test-encoded, not a frozen contract).** The retained adversarial test fixture
`ownsec_10_move_in_loop_body_rejected` (`tests/sh_ownsec_01_adversarial.rs`) asserts **reject** for:

```shahin
دالة main() -> عدد { متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }
```

This program shape is the **same single-iteration class as v04** (an unconditional `اكسر` follows the move),
so under `BACK-EDGE-PRECISE` its correct disposition is **accept (A2)** — which is also what **both**
production engines currently do (`SH-AUDIT-OWNSEC-02-evidence-triage.md` §3.1, §3.3, §3.4; ownsec_10 =
`ACCEPT_INVALID`). The test's **"must reject" expectation therefore conflicts with the ratified rule**.

- This is a **test-expectation conflict, not a conflict with a frozen contract** (the frozen spec is silent
  on loops; the test is not a frozen contract).
- It is **documented and left OPEN** — it is **not** resolved here. Re-ratifying `ownsec_10`'s expectation is
  part of a **separate implementation authorization**; **no test is modified in this task**.
- This is precisely the "documented accept" branch anticipated by the plan's Scope 2 acceptance criterion
  (`SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md:202-203`, "ownsec_10 disposition ratified … or documented
  accept"). Under `BACK-EDGE-PRECISE` the ruling is: **documented accept**.

---

## 7. Evidence map (acceptance criterion ↔ fixture / existing evidence)

All verdicts below are **retained prior evidence** (not re-run in this task). Locations under
`…\validation_p0\` denote `C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\validation_p0\`
(**untracked, external to the repository**).

| # | Criterion | Fixture / evidence | Location | Status |
|---|---|---|---|---|
| E1 | R1/R2/R3 — repeatable loop re-move must REJECT | `v01_no_break.sha` (`طالما (1 == 1) { متغير ص = س }`) | `…\validation_p0\v01_no_break.sha` | **PARTIAL** — Legacy REJECTS (`E40001`, triage §3.3 L1); Arena ACCEPTS (defect, A1). Fixture is **not tracked**. |
| E2 | R1/R2/R3 — bounded repeatable re-move must REJECT | `v02_bounded.sha` (`طالما (ت < 2) { … ص = س; ت = ت + 1 }`) | `…\validation_p0\v02_bounded.sha` | **PARTIAL** — Legacy REJECTS (`E40001`, L2); Arena ACCEPTS (defect, A2). Fixture **not tracked**. |
| E3 | A4 — Copy move in loop must ACCEPT | `v03_bounded_num.sha` (Copy `عدد`) | `…\validation_p0\v03_bounded_num.sha` | **PARTIAL** — both accept (plan §2.2 C1); fixture **not tracked**. |
| E4 | A2 — single-iteration (break) must ACCEPT | `v04_bounded_break.sha` | `…\validation_p0\v04_bounded_break.sha` | **ESTABLISHED (record)** — accept; legacy `repro_break` accept (triage §3.3); post-S6 clean exit 0 (`SH-OWNSEC-S6-CLOSURE-REVIEW-01.md:163`). Fixture **not tracked**. |
| E5 | A1/A4 controls — no-loop accept | `v00a_single_string.sha`, `v00b_move_once.sha`, `v00c_no_string.sha` | `…\validation_p0\` | **ESTABLISHED (record)** — legacy `v00b` runs clean (plan §2.2 L3). Fixtures **not tracked**. |
| E6 | A2 — `ownsec_10` disposition | `ownsec_10_move_in_loop_body_rejected` (test) | `wtd/tests/sh_ownsec_01_adversarial.rs` | **CONFLICT (documented, OPEN)** — test asserts reject; rule says accept (see §6). Not modified. |
| E7 | R2 — mechanism: loop body visited once | `fn visit_while_statement`, `fn visit_loop_expression` | `wtd/src/ownership_pass.rs:561-569`, `:729-745` | **ESTABLISHED (re-verified read-only this task)**. |
| E8 | §8 — Arena OwnershipPass is advisory (no non-zero exit) | `ownership.run`; advisory print, no `exit` | `wtd/src/main.rs:1403`, `:1405`, `:1411-1419` | **ESTABLISHED (re-verified read-only this task)** — confirms the guarantee in §8 is **CONTRACT REQUIRED, not currently met**. |
| E9 | R1/R2/R3 — missing tracked-in-repo fixture | — | — | **MISSING** — no S2 fixture exists under `wtd/tests/`; the v0x fixtures live only in the external temp probe dir. |
| E10 | R2/A3 — nested loops, `اكمل` (continue), `لكل` (for), c-style for | — | — | **MISSING** — no probe; keyword-drift-corrected probes called for by the plan are not yet authored. |
| E11 | A3 — re-initialization on the returning path | — | — | **MISSING** — no reinit-in-loop probe; no CFG/dominator evidence. |
| E12 | §8 — Arena non-zero exit + no MIR/executable on reject | — | — | **MISSING** — not implemented; no demonstration exists. |
| E13 | R2 — CFG/back-edge/dominator analysis | — | — | **MISSING** — OwnershipPass is an AST walk; no CFG/back-edge model present. |

**Honesty note.** No coverage is invented. Where an acceptance criterion has no supporting artifact, the row
is marked **MISSING** or **PARTIAL** rather than claimed satisfied.

---

## 8. Diagnostic, termination, and no-artifact guarantee (on REJECT)

When the §4.1 conditions hold, the required behavior (**CONTRACT REQUIRED**) is:

1. **Diagnostic:** at least one `UseAfterMove` diagnostic naming the moved place and the move location.
2. **Termination:** the driver exits **non-zero** when `--force` is absent (and the diagnostic is never
   silently ignored on a non-`--force` `--arena` run).
3. **No artifacts:** **no MIR** is materialized for the rejected unit and **no executable** is produced.

**Current status (honest):** on the Arena path today the OwnershipPass is **advisory** (`main.rs:1411-1419`,
no `exit`), so these three guarantees are **not met** (E8, E12). This is a **CONTRACT REQUIRED** item, not a
current behavior. Note that *how* the guarantee is enforced (OwnershipPass made fatal vs. the Gate) is a
**mechanism/authority** question owned by **Scope 1** and the frozen gate contract — it is **out of Scope 2**
(§9, §11).

---

## 9. Scope exclusions and unresolved proof obligations

### 9.1 Exclusions (explicit)

- **Scope 6 — drop scheduling / double-free:** excluded; CLOSED/RECONCILED; **not reopened**. The v04 crash
  attribution stays with Scope 6.
- **Scope 1 — enforcement authority / diagnostic termination:** excluded from Scope 2 *as a rule*; Scope 2
  defines the verdict classes only. The authority mechanism is Scope 1 (plan §7).
- **S1 — MIR→IR cast reconciliation:** excluded (separate emitter policy).
- **A1 — arena entry-point name:** excluded; CLOSED/VERIFIED/FROZEN; **not reopened**.
- **Scope 3 — `Option<عدد>` Copy contract:** excluded (separate ADR); `v05_opt_copy.sha` is **not** a Scope 2
  fixture (it is a Scope 3 artifact).
- **Legacy NLL/borrow rewrite (Scope 4):** excluded.
- **New ownership algorithms** beyond loop back-edge dataflow: excluded.
- **Runtime loop semantics:** unchanged; no runtime/IR change.

### 9.2 Unresolved proof obligations (OPEN)

1. **CFG/back-edge model.** OwnershipPass is an AST walk (`ownership_pass.rs`); R2/A2/A3 require a
   CFG/dominator notion of "can reach the move again across a back-edge". How that is obtained (arena CFG vs.
   MIR CFG vs. an AST-structured approximation) is **unresolved**.
2. **Classification of the decision.** Whether `BACK-EDGE-PRECISE` is a **C1 clarification + C2 bug-fix**
   (detection alignment; the legacy path already conforms) or a **C3 semantic change** requiring an **ADR +
   RFC + certification re-run** under `spec/04_ownership.md` §9.2 is **not decided here** (§11).
3. **Authority boundary.** Whether the verdict is produced by OwnershipPass (advisory path) or the Gate
   (frozen gate contract) is **unresolved**; tied to Scope 1.
4. **`continue` / nested / unbounded loops.** The accept/reject conditions for `اكمل` (continue), nested
   loops, and loops with multiple back-edges are **not yet evidenced** (E10).
5. **"Single-execution" static criterion.** A precise static predicate for A2 (back-edge unreachable from
   `M`) that is sound for all loop forms is **not yet specified**.
6. **`ownsec_10` re-ratification** (§6) is OPEN and belongs to implementation authorization.

---

## 10. Approval separation

| Gate | Meaning | State |
|---|---|---|
| **CONTRACT APPROVAL** | The `BACK-EDGE-PRECISE` rule and the accept/reject conditions (§2, §4, §5) are ratified as the Scope 2 contract. | **PENDING ARCHITECT REVIEW** (this document). |
| **IMPLEMENTATION APPROVAL** | Authorization to change compiler source/tests, choose the enforcement mechanism, re-ratify `ownsec_10`, and add fixtures. | **NOT GRANTED.** Requires an explicit, separate authorization and (if §11.2 resolves to C3) an ADR per `spec/04_ownership.md` §9. |

Approving this contract **does not** approve implementation. No source, test, fixture, spec, or contract file
is modified by this document.

---

## 11. Frozen-contract conflict assessment

### 11.1 `spec/04_ownership.md` (FROZEN) and `spec/04_ownership_freeze.md` (FROZEN)

- The frozen spec defines INV-MEM-05, move semantics, and INV-MOVE-02, but is **silent on loop back-edge
  behavior**. `BACK-EDGE-PRECISE` **refines where "after it has been moved" is judged** at back-edges; it does
  not remove or weaken a frozen guarantee, and it does not alter RULE 4 or Copy classification.
- Therefore **no textual contradiction** exists. A conflict would only arise if the ruling required *accepting*
  a proven use-after-move (it does not) or *rejecting* a proven-safe move (it does not).

### 11.2 Classification risk (OPEN — flagged, not resolved)

- Enforcing Arena rejection on v01/v02 **aligns detection with the legacy path** (which already rejects) →
  prima facie **C1/C2**.
- If the architect classifies the back-edge precision as altering observable accept/reject behavior → **C3**,
  and the **frozen-spec §9.2 procedure applies** (ADR in `docs/compiler/decisions/`, regression test,
  certification re-run, version bump). This is an **open obligation**, **not** decided or bypassed here.

### 11.3 `decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (frozen candidate)

- That contract assigns the use-after-move **verdict authority to the Gate**, and treats `OwnershipPass` as
  **oracle/differential only**. Scope 2 defines a **rule** and does **not** wire authority; it must not make
  `OwnershipPass` the sole authority. This is a **boundary**, respected by §8/§9, **not a contradiction**.

**Assessment:** **No conflict with a frozen contract** that would force modification of a frozen artifact or
a stop-before-delivery. The one conflict found — `ownsec_10`'s test expectation (§6) — is a **test-encoded
expectation**, not a frozen contract; it is **documented and left OPEN** per the directive ("do not resolve
the conflict implicitly").

---

## 12. Acceptance-criteria self-review (directive §5)

| Directive acceptance criterion | Result |
|---|---|
| Repository/account identity corrected **without any Git setting change** | **Met** — §1; read-only measurement; no Git mutation. |
| Branch/HEAD/remote info based on **actual local evidence** | **Met** — §1 table, each row sourced. |
| All **uncommitted work preserved** | **Met** — §1.1 (54 + 172; 2 stashes; 38 refs; 0 staged; unchanged). |
| `BACK-EDGE-PRECISE` **applicable and verifiable without material ambiguity** | **Met (rule level)** — §2, §4, §5. Residual proof obligations in §9.2 are declared, not hidden. |
| `ownsec_10` status **and** Arena/Legacy difference documented **without claiming resolution** | **Met** — §6, §7 (E6, E1/E2). |
| Evidence gaps **assigned** rather than invented | **Met** — §7 MISSING/PARTIAL rows (E9–E13). |
| Source/test/fixture/frozen refs **unchanged** | **Met** — no such file modified. |
| **No tests or write Git ops** executed | **Met** — read-only only. |

### 12.1 Open items carried forward

1. `ownsec_10` test expectation vs. the ratified rule (documented accept) — §6.
2. C1/C2 vs. C3 classification of the decision (frozen-spec §9) — §11.2.
3. CFG/back-edge analysis mechanism and authority boundary (Scope 1) — §9.2.
4. Missing fixtures/probes for nested/continue/reinit/unbounded loops — §7 (E9–E13).

---

## 13. Ratification Amendment 01 — C2 adoption, acceptance criteria, and proof obligations

**Status.** Amendment 01 **ratifies** the `BACK-EDGE-PRECISE` rule and its accept/reject conditions (§2, §4, §5)
as the Scope 2 contract, and **adds** the testable acceptance criteria (§13.5) and proof obligations (§13.6).
It does **not** modify §0-§12 (preserved verbatim), does **not** modify the review addendum
(`SH-OWNSEC-SCOPE2-REVIEW-ADDENDUM-01.md`) or the architectural decision note
(`SH-OWNSEC-SCOPE2-ARCHITECTURAL-DECISION-NOTE-01.md`), and does **not** authorize implementation. The
architectural direction recorded here is: `ownsec_10` rule-level expectation = **ACCEPT (A2)**; the test artifact
is **unchanged**.

### 13.1 Classification: C2 — Bug Fix (adopted)

**Exact clauses used** (FROZEN `spec/04_ownership.md`):

- **§9.1 `:305`** — `C2 — Bug Fix | Aligns behavior with this contract | Bug report + regression test.`
- **§9.2 `:309-317`** — titled **"Procedure for C3/C4"**; it is **not** invoked by C2.
- **§9.3 `:321`** — `No silent changes. Any behavioral deviation must be traceable to an approved ADR.`
- **§9.3 `:322`** — `Certification coupling: Any ownership bug found after freeze → certification failure → must be fixed or explicitly waived via C4.`

**Basis.** The frozen contract states **INV-MEM-05 (No Use-After-Move)** as a property of *executing* the
program (`spec/04_ownership.md:28,335`). A repeatable loop re-move without re-initialization **is** a
use-after-move on the second iteration; and the **Legacy path already rejects** those cases with `E40001`
(triage §3.3 L1/L2; retained `…\ownsec02\legacy_bounded.txt:73`). Enforcing the same rejection on the Arena path
therefore **aligns behavior with this contract** — the C2 description. Corroborating: `spec/04_ownership.md §11`
lists `src/ownership_pass.rs` among the passes that enforce this contract, so the Arena path's acceptance is its
**non-conformance**, not a contract silence.

**ADR determination (checked against the directive's stop condition).**

- Does the enforcement **change a frozen guarantee**? **No.** It *enforces* INV-MEM-05 / INV-MOVE-02 and removes
  or alters **no** frozen invariant (not C4).
- Does the **cited procedure require an ADR**? **No clause does.** §9.1 assigns C2 the approval **"Bug report +
  regression test"** (no ADR); §9.2's ADR procedure applies to **C3/C4 only**. §9.3 ("No silent changes") is
  satisfied by the C2 traceability artifact — a **bug report** *and* a **regression test**; a fix that *removes*
  a deviation is not itself a "behavioral deviation."
- **Candidate clause if the classification is later changed.** The only clause that could be read as requiring
  an ADR is **§9.3 `:321`** ("any behavioral deviation must be traceable to an approved ADR"). That reading would
  be a **C3** classification and would then invoke **§9.2**. **This amendment does not adopt that reading**; it
  records §9.3 as the single clause to cite in that event. **No ADR is opened.**

**Scope of the ratification.** C2 covers the **rule** (what must be accepted/rejected). It does **not** select
the enforcement mechanism or authority (§13.4).

### 13.2 Adjudicated `ownsec_10` / `v04` outcome (with evidence limitations)

- **Rule-level outcome:** `ownsec_10` and `v04` are **ACCEPT (A2)**. Their **complete-program ownership
  semantics are equivalent** (one non-Copy move of root `س`; no later read/move/borrow; no re-initialization
  required). Basis: `SH-OWNSEC-SCOPE2-ARCHITECTURAL-DECISION-NOTE-01.md` §A/§C; addendum §3.
- **`ownsec_10` test artifact:** **unchanged**; its "must reject" expectation is **not** the contract. Its
  re-ratification as an **accept-control candidate** is deferred to implementation authorization (§13.7).
- **Evidence limitations (explicit):** `v04` is **not** in the tracked tree (read byte-exactly from the external
  retained artifact `…\validation_p0\v04_bounded_break.sha`); there is **no** dedicated retained arena CFG/MIR
  dump for `ownsec_10`; there is **no** driver-level E2E artifact for `ownsec_10`; `E40001` is the rendered
  `MIR_INVALID_BLOCK` code (dynamically formatted), not a source literal.

### 13.3 Single-execution break **control** vs. reachable repeated-use/re-move **violation**

| Dimension | Single-execution break **control** → accept | Reachable repeated-use / re-move **violation** → reject |
|---|---|---|
| Control transfer leaving `L` | an **unconditional** `اكسر`/`ارجع` **dominates the back-edge** on every path from `M` | **no** such dominating transfer; the back-edge is reachable after `M` |
| Executions of `M` | exactly one | ≥ 2, or a later use after `M` on a reachable path |
| Ownership at the back-edge | `M` is not re-reached | `p` is in the **moved** state when re-used/re-moved |
| Re-initialization | not required (no returning path) | required and **absent** on some returning path (INV-MOVE-02) |
| Disposition | **A2 accept** | **R1 ∧ R2 ∧ R3 reject** |

The distinguishing fact is the **reachability of the back-edge from `M`** — not loop membership (contract
§4.3.1) and not the one-time AST visitor (§13.6).

### 13.4 Enforcement-authority dependency (Scope 1 — unresolved here)

Scope 2 specifies **required behavior and observable acceptance criteria** only; it does **not** select or
modify the production enforcement path. Today the Arena `OwnershipPass` is **advisory** on `--arena`
(`main.rs:1403`, `:1405`, `:1411-1419`; §8), and the frozen-candidate gate contract
(`decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md`) assigns use-after-move **verdict authority to the Gate**,
treating `OwnershipPass` as oracle/differential only. **Whether** the rule is enforced by making `OwnershipPass`
fatal or by the Gate is **Scope 1** and is **unresolved** (§9.2 item 3, §11.3). This is a **blocker for
enforcement, not for the rule.**

### 13.5 Testable acceptance criteria — minimal in-tree corpus contract

The eventual implementation must ship a minimal **in-tree** corpus (one tracked file is sufficient) under
`wtd/tests/`, with one case per row below. Each row states the source-level shape, the **ownership
disposition**, and the **evidence** that distinguishes a correct ownership result from an unrelated diagnostic.
Keyword forms follow the corrected lexer mapping (Break = `اكسر`, Continue = `اكمل`, print = `اطبع`). **These
fixtures are a contract obligation; none is created in this amendment.**

| Case | Source-level shape | Expected ownership disposition | Distinguishing evidence | Unrelated-diagnostic guard |
|---|---|---|---|---|
| **T1** unconditional break after one move | `متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0` | **Accept (A2)** — no ownership diagnostic for `س` | no ownership/`UseAfterMove` diagnostic is produced; `M` executes once | the case must **parse and type-check clean**; it must not be "accepted" only because an unrelated diagnostic is absent |
| **T2** reachable later use after move, no reinit | `متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اطبع(س); } ارجع 0` (use of `س` after `M`) | **Reject (INV-MEM-05 / R3)** | an **ownership** diagnostic naming `س` and the move location exists | must be an **ownership** diagnostic — not a parse/type error |
| **T3** reachable repeated move across the back-edge, no reinit | `متغير س = "نص"; طالما (1 == 1) { متغير ص = س; } ارجع 0` (nothing leaves `L`) | **Reject (R1 ∧ R2 ∧ R3)** | an **ownership** diagnostic exists; on re-execution `س` is moved again | must be an **ownership** diagnostic — not an unrelated one |
| **T4** valid reinit on every relevant path before subsequent use | `متغير س = "نص"; متغير ت = 0; طالما (ت < 2) { متغير ص = س; س = "جديد"; ت = ت + 1; } ارجع 0` (reinit of `س` dominates the back-edge on all paths) | **Accept (A3)** — *where language semantics permit assign-after-move as re-initialization* (frozen INV-MOVE-02, `spec/04_ownership.md:164-173`) | no ownership diagnostic is produced | the accept must **not** be an artifact of a suppressed diagnostic; must parse/type-check clean |
| **T5** `اكمل` (continue) / nested loops | **DEFERRED** — reasoned boundary (§13.6 P4) | **Not yet specified** | requires multiple back-edges / continue-target analysis | deferred to avoid an unsound predicate (blocker) |

**Cross-cutting criterion (mandatory).** Because `audit_probe` is **in-process** and `assert_rejected`
(`tests/sh_ownsec_01_adversarial.rs:32-74`, `:99-110`) merely checks diagnostic *presence*, **no row above may
be used as evidence of driver-level rejection, exit codes, or MIR/executable suppression.** A "reject" row is
satisfied **only** by an **ownership** diagnostic (so the intended condition is distinguished from an unrelated
diagnostic); a "suppress-MIR/executable" claim requires a **separate driver-level** artifact and is **not**
asserted by Scope 2 (see §8; enforcement authority is Scope 1, §13.4).

### 13.6 Proof obligations (to be established by any future implementation)

> **Overriding rule.** A one-time AST traversal by `OwnershipPass` (§3.3) is an **analysis** property and does
> **NOT** prove runtime behavior. Runtime single execution must be established from **control flow** (a transfer
> that leaves `L` dominating the back-edge), as corroborated by `v04`'s retained IR (`c2_break_arena.log`).

| # | Obligation | Status |
|---|---|---|
| **P1** | Establish a **genuinely reachable** back-edge from `M` (a CFG edge `b → h` with `h` dominating `M` and `M` reaching `b`) | **IMPLEMENTATION BLOCKER** — no CFG/back-edge/dominator model exists (`ownership_pass.rs` is an AST walk; §9.2 item 1, E13) |
| **P2** | Establish whether the moved place/root `p` **remains unavailable (moved)** at that edge | **BLOCKER** — no place/root dataflow across a CFG edge exists |
| **P3** | Establish whether a **subsequent use** can occur before valid re-initialization on a returning path | **BLOCKER** — depends on P1/P2 |
| **P4** | Account for **branch joins and loop exits**: reinit must dominate **every** returning path; any path without reinit ⇒ reject (R3) | **BLOCKER** for multi-exit / join / `اكمل` / nested loops (T5 deferred) |
| **P5** | Explain why an **unconditional break** prevents a repeated-iteration finding **for that path** (A2), via dominance of the back-edge — not the visitor | **Determinable from control flow**; must be encoded as a predicate, not inferred from traversal |

If **P1-P4** cannot be reduced to a reliable predicate from available evidence, they **remain implementation
blockers**; no CFG algorithm is invented in this contract.

### 13.7 Deferred / excluded (explicit)

- **`ownsec_10` test artifact:** unchanged; re-ratification deferred to implementation authorization.
- **T5** (`اكمل` continue, nested loops, multiple back-edges): **deferred** (P4 blocker).
- **Enforcement mechanism/authority:** **Scope 1** (§13.4).
- **Driver-level rejection / exit code / MIR-executable suppression:** **not** asserted by Scope 2 (§13.5, §8).
- **Runtime loop semantics; Scope 3 (`Option<عدد>`), Scope 4 (NLL rewrite), Scope 6 (drops):** unchanged /
  excluded (§9.1).

### 13.8 Ratification status and remaining blockers

- **Contract status:** **RATIFIED (C2)** at the **rule** level — the `BACK-EDGE-PRECISE` rule and its
  accept/reject conditions (§2, §4, §5) are the Scope 2 contract.
- **Implementation:** **NOT AUTHORIZED.**
- **Remaining blockers (explicit):**
  1. **P1-P4** — CFG/back-edge/dominator predicate absent (implementation blocker, §13.6).
  2. **Scope 1 enforcement authority** — advisory `OwnershipPass` vs. the Gate (unresolved, §13.4).
  3. **T5** — `اكمل` / nested-loop semantics deferred (P4, §13.5).
  4. **`ownsec_10` re-ratification** — deferred test-artifact change (§13.2, §13.7).
  5. **`v04` in-tree absence / missing corpus** — E9-E13 (§7).

---

## Terminal state

**Amendment 00 terminal state (preserved):** `REPOSITORY IDENTITY RECONCILED / CONTRACT READY FOR ARCHITECT REVIEW / IMPLEMENTATION NOT AUTHORIZED / STOP`

**Amendment 01 terminal state (current):** `SCOPE 2 CONTRACT RATIFIED OR BLOCKER EXPLICIT / ACCEPTANCE CRITERIA TRACEABLE / IMPLEMENTATION NOT AUTHORIZED / STOP`

*Stop here. Awaiting architectural instruction. No implementation, no test execution, and no staging, commit,
or any other Git mutation is authorized or performed.*
