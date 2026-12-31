# AO-OWNERSHIP-PROGRAM-01 - Owner Rulings (D) - 01

**Scope:** the four remaining owner-blocked items carried by the program queue
(`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` items 5/7/8 and the WP-I/WP-C/WP-B+
closures):

| id  | item | package |
|-----|------|---------|
| D-1 | WP-I I5 - `pipeline_decision` unreachable / `--force` contract divergence | WP-I |
| D-2 | WP-C R-C1 - reading of the OGA-DBLFREE whole-local `Consumed -> Drop` exemption | WP-C |
| D-3 | WP-B+ O-B+1 / R-B+3 - false-confidence CSE test | WP-B+ |
| D-4 | WP-B+ O-B+2 / R-B+2 - GVN discarded-clone telemetry | WP-B+ |

**Status:** **RATIFIED by the owner (2026-10-17)** as proposed.
**Type:** decisions and acknowledgments. **Docs-only.** No production code, no
test, no verdict, no obligation, and no diagnostic is changed here. No Git
mutation.

---

## D-1 - WP-I I5: `--force` never overrides the ownership gate (contract amendment)

**Ruling (option (a) of WP-I I5):** amend the contract to state that `--force`
**never overrides the ownership gate**. The shipped, stricter driver behaviour
**is** the contract.

**Normative statement (this is the amended contract):**

> The production contract is: the driver computes the ownership verdict, renders
> it verbatim, and **halts on any non-`Accept` verdict** (`Reject` -> exit 1,
> `Unavailable` -> exit 2) **irrespective of `--force`**. `--force` never
> bypasses, skips, or short-circuits gate evaluation, and never converts a
> `Reject` or `Unavailable` into `Accept`.
>
> `ownership_gate::pipeline_decision(verdict, force)` and its `ContinueForce`
> labels (`"ACCEPT-BY-FORCE"` / `"CONTINUE-BY-FORCE"`) are **non-normative** and
> are not part of the production contract: the shipping driver has **no caller**
> for `pipeline_decision`. Those symbols are retained as-is solely because
> removing them is out of scope; their unit test describes a pathway the
> production driver does not exercise.
>
> This **supersedes** any earlier contract phrasing of the form
> "`Reject` -> exit 1 *unless* `--force`".

**Rationale:** the mandate is that no illegal program passes. Implementing the
documented `--force` continue would *introduce* a bypass of the gate, which is
contrary to the mandate. The shipped behaviour is the safe direction.

**Amends (by reference only; those documents are not edited here):**

* `AO-OWNERSHIP-GATE-INTEGRATION-CONTRACT.md` section P4 / AC-4.
* `docs/compiler/decisions/OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md`
  (the "`--force` changes only the downstream consequence" text).
* `docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_AMENDMENT_OEC03.md`
  (AC-5/AC-7 `ContinueForce` text).
* `docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (section 4.7
  is superseded for the `--force`-continue direction).

**No code change.** `pipeline_decision` and the driver are left untouched.

---

## D-2 - WP-C R-C1: the OGA-DBLFREE whole-local exemption is MIR-level (acknowledged)

**Ruling (owner acknowledgment):** confirmed.

> The OGA-DBLFREE whole-local `Consumed -> Drop` exemption is a **MIR-level**
> statement, and it is **necessary** in that form, because
> `nll::insert_automatic_drops` inserts `Drop(local)` right after the local's
> `last_use`; a source-level `let b = a;` lowers to `move a ; Drop(a)`.
> The **source-level** reading of a moved-variable use is carried by
> **OGA-UAM** (`Operand::Copy|Move` and call arguments), **not** by
> `Instruction::Drop`. WP-C pinned the behaviour and correctly did **not** decide
> the source-level semantics; the owner now confirms the reading above.

**No code change.**

---

## D-3 - WP-B+ O-B+1: false-confidence CSE test (acknowledged)

**Ruling (owner acknowledgment):** confirmed as documented.

> `test_common_subexpression_elimination` asserts only `changes > 0`, so it
> passes even when the pass removes nothing. The pre-existing test was
> **deliberately left untouched** (preserve-uncommitted-work rule); the true
> contract is documented by the `wpbplus_p3_*` characterisation cell. No action
> required for soundness.

**No code change.** (A future honest rewrite of that test is a separate,
explicitly-authorized change.)

---

## D-4 - WP-B+ O-B+2: GVN discarded-clone telemetry (decided)

**Ruling (owner decision):** the telemetry must not over-report.

> `create_gvn_pass_boxed` computes `changed` on a **clone that is thrown away**,
> so the pass reports optimization work the shipping MIR never received. This is
> record-safe today (the clone is discarded), but the report is misleading.
> **Decision:** stop reporting `changed` for work that is discarded - the pass
> must report "no change" unless a change is actually written back to the
> shipping MIR (if it is ever written back, it must maintain committed records,
> per R-B+2).

**No code change in this package.** The one-line fix in `create_gvn_pass_boxed`
is a separate change requiring its own explicit bounded-scope authorization.

---

## Effect on the queue

With D-1..D-4 ratified, the owner-blocked items in
`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` (items 5/7/8) are closed as
*decided/acknowledged*. The only remaining open item is the optional
**diagnostics-quality** follow-up (the reuse of `E40001` for NLL/Polonius
ownership errors; see `AO-ARENA-CARRIER-ADJUDICATION-01.md` section 11), which
requires its own bounded scope.

## Non-claims

* No production code, test, spec, registry, or fixture was modified.
* No verdict, obligation, diagnostic, or gate policy was changed.
* The contract amendment (D-1) is a documentation statement; it does not by
  itself alter `src/main.rs` or `src/ownership_gate.rs`.
* No Git mutation was performed.
