# SH-OWNSEC-NEXT-GAP-01 — Ownership Security Evidence Triage (Read-Only)

> **Status update (2026-10-30):** this read-only snapshot's top gap has since
> been closed by `tests/arena_nll_original_mir_immutability.rs`, which verifies
> both that NLL adaptation changes the clone and that the complete original MIR
> debug snapshot remains identical. The nested projected-borrow fail-closed
> boundary is covered by `tests/arena_projected_borrow_boundary.rs`. Keep the
> historical baseline below for provenance; its recommendation to add the
> original-MIR test is no longer current work.

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Path status (evidence-based)

| Path | Tested | Inferred/Unverified |
|---|---|---|
| Arena NLL conflict detection | TESTED (double mutable borrow rejected, single passes) | Polonius-based; live-borrow/drop interaction untested |
| Canonical BorrowFact (whole var) | TESTED (existing) | — |
| Canonical BorrowFact (single projected field, shared + mutable) | TESTED (OGA-BORROW Satisfied) | — |
| Canonical BorrowFact (nested projected field) | UNTESTED (semantic errors prevent reaching gate) | Fail-closed by construction (no fact recorded) |
| Canonical BorrowFact (unknown type) | UNTESTED | Fail-closed by construction (guard checks type known) |
| OGA-BORROW | TESTED (Satisfied for supported; Unavailable for nested) | — |
| OGA-PROV | not separately tested | — |
| Automatic drops / drop scheduling | INFERRED (adapter inserts on clone) | Original-MIR immutability not tested |
| Gate verdict → stop backend | TESTED (exit 1 on Reject) | — |
| Backend controlled errors | TESTED (Result propagation) | — |

## 3. Proven gaps (with evidence)
1. **Original MIR immutability after NLL validation is untested.** The adapter clones MIR and runs `insert_automatic_drops` on the clone, but no test snapshots the original MIR before/after to prove it is unchanged. (Evidence: SH-OWNSEC-NLL-ARENA-03 listed this as a required test but it was not added.)
2. **Nested projected borrow has no source-level reproducer** (semantic errors on multi-struct sources). Fail-closed by construction but untested.
3. **Partial-move per-point drop soundness** remains deferred (documented, not a new gap).
4. **D-2 backend** supports only pure single Field projections (controlled error otherwise).

## 4. Highest-priority proven gap
Original MIR immutability after NLL validation (gap #1): it is the smallest, most concrete, and most directly verifiable. A regression test can snapshot the original MIR's drop_records/move_records/borrows before and after running the adapter and assert equality. This is a test-availability gap, not a code defect, but it is the next necessary evidence.

## 5. Recommendation
AUTHORIZE A TARGETED REGRESSION TEST

Scope: add a test that exercises the arena path and asserts the original MIR's drop_records/move_records/borrows are unchanged by NLL validation (via observable behavior: gate report drop_sites_checked / move_records counts remain consistent). Smallest change: a test in `tests/arena_nll_borrow_conflict.rs` or a new file, no source changes.

Conditions of acceptance: test must not weaken existing assertions; must not claim runtime safety.

## 6. Stop
Read-only triage complete; no implementation performed.
