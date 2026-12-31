# Formal Decision: Accepted Evidence-Drift Cases

Date: 2026-12-30.

## Decision

The 113 cases currently classified as `EVIDENCE-DRIFT` in the curated compare
corpus are accepted as expected text-only representation differences. They are
not compiler defects.

For each accepted case all of the following hold:

- Terminal stage is `ok/ok` on both routes.
- Semantic verdict is `valid=true` on both routes.
- Drift labels are `AST,MIR,LLVM IR` only.
- `VERDICT-DIFF` count for the corpus remains 0.

A real semantic disagreement would appear as `VERDICT-DIFF` (one route accepts
and the other refuses, or a verdict-axis section differs on an accepted
program). That count is pinned at 0 by the test below.

## Scope

Curated corpus: `.sha` files containing a parameterless entry `دالة رئيسية`,
excluding `target/` and `.build-temp/`. Total 124 files: 113 `EVIDENCE-DRIFT`
plus 11 `BOTH-FAILED`.

## Accepted case registry

The accepted (EVIDENCE-DRIFT) cases are listed, one path per line, in:

- `tests/phase4/evidence_drift_accepted.txt` (113 paths).

This file is the frozen registry. A case may be added only when it is measured
as `EVIDENCE-DRIFT` with the properties above; a case may be removed only when
it becomes `MATCH` or is deleted from the corpus.

## Test

`tests/evidence_drift_accepted.rs`:

- Runs `shahin --compare` on every curated `.sha` file.
- Asserts `VERDICT-DIFF` count is 0.
- Asserts the set of `EVIDENCE-DRIFT` outcomes equals the frozen registry in
  `tests/phase4/evidence_drift_accepted.txt`.

## Notes

- This decision records formal acceptance; it does not lift CAUTION. P0 gate
  conditions 1, 2, and 4 remain open. Condition 3 is done.
- No compiler source change is made by this decision.