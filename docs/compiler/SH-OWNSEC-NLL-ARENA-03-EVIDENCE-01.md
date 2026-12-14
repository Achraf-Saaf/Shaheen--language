# SH-OWNSEC-NLL-ARENA-03 — Evidence

## Changed paths
- `wtd/tests/arena_nll_original_mir_immutability.rs` — strengthened snapshot to full `Debug` representation of `MirFunction` (all fields), plus clone-differs assertion on full Debug.

## Commands and exit codes
- `cargo test --test arena_nll_original_mir_immutability` → 2 passed, exit 0.
- Full focused suite → all pass.

## Classification
FIX VERIFIED
