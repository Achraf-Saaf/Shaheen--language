# SH-OWNSEC-NLL-ARENA-06 — Evidence

## Result
NLL validation on Arena MIR is effective: Polonius detects a double mutable borrow and rejects (exit 1, "NLL validation failed", "تعارض استعارة متغيرة"). A single mutable borrow passes NLL.

## Tests
- `tests/arena_nll_borrow_conflict.rs` (new): 2 passed.
  - `arena_double_mutable_borrow_fails_nll`: double mutable borrow → NLL rejection.
  - `arena_single_mutable_borrow_passes_nll`: single borrow → NLL passes.

## Commands
- `cargo test --test arena_nll_borrow_conflict` → 2 passed, exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed.
- `cargo test --test b6_arena_gate_report` → 3 passed.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed.

## Classification
FIX VERIFIED
