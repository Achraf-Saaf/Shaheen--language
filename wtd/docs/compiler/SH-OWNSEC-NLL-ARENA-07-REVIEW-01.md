# SH-OWNSEC-NLL-ARENA-07 — Test Validity Review + Next Gap (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests run in this review).
- New test file: `tests/arena_nll_borrow_conflict.rs` (2 tests, both passing per prior evidence).

## 2. Part A — Test trace

### `arena_double_mutable_borrow_fails_nll`
- Runs the real binary (`shahin`) with `--arena` on a source string containing two `&mut ن` borrows.
- Asserts: exit code != 0; stdout/stderr contains "NLL validation failed"; contains "تعارض استعارة متغيرة".
- Trace: arena path → `arena_to_mir::generate_mir` (registers two mutable borrows of local 0) → gate block → adapter clones MIR → `insert_automatic_drops` → `nll::validate_nll` → `PoloniusEngine::analyze` Phase 2 detects overlapping mutable borrows → returns errors → main prints "NLL validation failed on Arena MIR:" + errors → `process::exit(1)`.
- The failure is specifically NLL (Polonius), not gate/provenance/backend: the message "NLL validation failed" is only printed by the adapter block, and the error text is Polonius's borrow-conflict message. Gate and backend are never reached.
- Verdict: PROVEN BY SOURCE + TESTED.

### `arena_single_mutable_borrow_passes_nll`
- Runs the binary with `--arena` on a single `&mut ن` borrow.
- Asserts only that "NLL validation failed" is absent.
- Trace: NLL validation passes (no diagnostic); execution continues to the gate. The gate may Reject (provenance gap for the mutable borrow's fact=None) or reach backend. The test does not distinguish. So it proves NLL did not reject, but does NOT prove the borrow is semantically accepted or that a later stage passed.
- Verdict: TESTED (NLL non-rejection only); does not prove gate/backend success.

## 3. Part B — Closure classification

PARTIALLY VERIFIED.

- Proven: NLL validation on arena MIR rejects a real borrow conflict (double mutable borrow) and does not reject a valid single borrow.
- Not proven: gate acceptance of a valid borrow (blocked by OGA-BORROW provenance gap, see Part C); live-borrow/drop interaction on arena (no reproducer); runtime safety.

## 4. Part C — Next proven gap

**Gap: OGA-BORROW Unavailable for projected (field) borrows on both paths.**

- Location: `src/arena_to_mir.rs` ~line 5024 (borrow registration sets `fact = None` for projected borrows); `src/ownership_gate.rs` OGA-BORROW evaluation (fact None → Unavailable).
- Contract: `CanonicalBorrowTable` / `BorrowFact` provenance. A projected borrow (`&n.حقل`) has no canonical `BorrowFact`, so the gate marks OGA-BORROW `Unavailable`, which (per gate rules) makes the overall verdict `Reject`. This is why `b23_probe_field_borrow.sha` reaches NLL (passes) but is rejected at the gate.
- Expected vs actual: a shared borrow of a field should be a valid borrow; actual verdict is Reject due to missing provenance, not due to a borrow conflict.
- Existing evidence: `tests/b23_probe_field_borrow.sha` + gate report shows `OGA-BORROW ... Unavailable` and `verdict=Reject`. The NLL validation (SH-OWNSEC-NLL-ARENA-06) now passes for this case, isolating the gap to provenance.
- Smallest potential fix: generate a canonical `BorrowFact` for projected borrows in the semantic arena (B-1), or document projected borrows as an explicit Unsupported/Unavailable boundary (consistent with B-2 for projected moves).

## 5. Recommended next step

DEFINE EXPLICIT UNAVAILABLE BOUNDARY for projected borrows — document that `&obj.field` yields `OGA-BORROW = Unavailable` (Reject) by design until canonical BorrowFact generation for projections is implemented (B-1). This mirrors the B-2 boundary for projected moves and avoids overclaiming. Do not implement BorrowFact generation without a separate authorized scope.

## 6. Stop
Diagnostic review only; no implementation performed.
