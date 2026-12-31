# AO-B1A-OWNER-CLOSURE-01 — owner closure record for B1a

**Date:** 2026-10-22.
**Decision authority:** owner architectural ruling (this document).
**Target:** `src/drop_elaboration.rs` (only file changed by B1a).
**Evidence base:** `AO-B1A-COPY-FIELD-READ-MOVE-MARK-CLOSURE-01.md` (verified
2026-10-22) and its artefacts under `A:\opencode_tmp\b1a*`.

## 1. Decision

**B1a is CLOSED — MEASURED, EXECUTION UNVERIFIED.**

The measured results of the closure report are adopted as recorded. The two
out-of-manifest repo rows (`compiler/diagnostic.sha`,
`tests/reproducers/debt002_type_mismatch.sha`) are accepted as **counter-only**
differences, backed by MIR evidence. The five scratch probes are accepted into
the evidence record, not as comprehensive safety proof. The compile/link/run
non-proof remains explicit and is carried forward as the standing boundary of
this closure.

Re-scoping the base change is **not** warranted: every deviation is bounded,
explained by one mechanism (field-level drop statements became whole-local drop
statements at the same sites), and no new risk flag appeared.

## 2. Closure-log conditions (all five checked against evidence)

| # | condition | where the evidence lives | status |
|---|---|---|---|
| 1 | facts vs inferences separated; the SHA-256 match proves restore-integrity of the verified file, not whole-system safety | closure report §1 (source/binary hashes, restore `matches_backup True`) and §9.4 | documented |
| 2 | the two out-of-manifest rows carry a MIR comparison proving verdict / obligation / diagnostic invariance | closure report §8.1; artefacts `A:\opencode_tmp\b1a_diag.txt`, `b1a_debt002.txt`, `b1a_mir\evidence_diagnostic.txt`, `evidence_debt002.txt` | documented |
| 3 | each of the five external probes recorded separately; Reject→Accept cases separated from disappearing `DROP-DOUBLE-DROP` reports; disappearance alone not treated as absence-of-double-drop proof | closure report §8.2 (per-probe table); the counter-witness is that `OGA-DBLFREE` stayed Satisfied with `dblfree_violation = 0` in both builds, and the MIR statement ids and drop counts are identical in A and B | documented |
| 4 | A/B test results pinned; the 4 `test_array_*` failures shown pre-existing in baseline A | closure report §2 (1,822/6/7 vs 1,824/4/7, set difference = exactly the 2 B1a tests) and §9.3 | documented |
| 5 | the boundary that no-leak / no-double-free is NOT proven by an executive observer or a full program run stays explicit | closure report §9.4 ("no program was executed"; accepted rows still exit non-zero after the gate) — reaffirmed here, and re-derived independently in `AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md` §6 | documented |

**Dependent condition verified during closure:** for condition 3, the
double-drop disappearance could have been an observer artefact. It is not:
the disappearance happens because the *predicate* stopped marking a read field
as moved, so the whole-local re-initialisation became visible to the
exactly-once analysis — and the independent DBLFREE authority graded both
builds Satisfied with zero violations. Disappearance-with-independent-witness
is accepted; disappearance-alone would not have been.

## 3. Standing non-claims after closure

1. Compile/link/run of the accepted rows was not exercised (rows still exit
   non-zero at the LLVM step).
2. No executive (runtime) observer ran; absence of leaks and of double frees at
   runtime is unproven and remains a tracked work item.
3. MIR drop-site counts are neither executed drops nor deallocations, and
   deallocation records are not proof of absence of leaks.

## 4. Actions recorded

* Tracker row for RC-2 in `AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` updated
  from "owner ack pending" to **CLOSED — MEASURED, EXECUTION UNVERIFIED**.
* No re-execution, re-scoping, or further source change was performed or
  authorised by this ruling.
* Next work item authorised at **evidence-stage only**: the limited ownership
  observability design/evidence report
  (`AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md`). No instrumentation
  code change is authorised by it.
