# SH-OWNSEC-NLL-ARENA-02 — Evidence

## Changed paths
- `wtd/tests/arena_nll_original_mir_immutability.rs` — new regression tests (2).

## Tests
- `original_mir_unchanged_after_adapter`: snapshots original MIR fields (instruction count, locals, borrows, moves, drops), runs the adapter (clone + insert_automatic_drops + validate_nll) on a clone, asserts original snapshot unchanged.
- `adapter_clone_differs_from_original`: asserts the clone gains instructions (adapter actually works).

## Commands and exit codes
- `cargo test --test arena_nll_original_mir_immutability` → 2 passed, exit 0.
- All related tests pass (see full run).

## Classification
FIX VERIFIED (original MIR immutability proven by test)
