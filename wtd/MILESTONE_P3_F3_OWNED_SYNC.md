# MILESTONE — P3/F3: owned-sync (ownership-guarded mutable cell)

**Date:** 2026-12-26 · **Status:** closed by measurement in debug and release;
**P3 closed by measurement 2026-12-26; P5 is not closed** ·
**CAUTION remains until P5.**

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Owned cell builtins on both routes | Measured | `p3_f3_owned_sync_controls` 12/12 |
| Mutation gate | 6/6 killed, 6/6 restored | `tools/mutations/p3-f3-owned-sync-2026-12-26.json` |
| Full debug chain | 5106 passed, 0 failed, 51 ignored, 330 targets, exit 0 | re-run 2026-12-27 after the m5 and injection-hook fixes, log `target/full_chain_debug_final.log`; the earlier debug chain was 5084 passed, 3 failed, 51 ignored |
| Full release chain | 5101 passed, 0 failed, 51 ignored, 330 targets, exit 0 | `cargo test --release --offline --no-fail-fast -j 6`, log `target/full_chain_release_final.log`; the 2 `cli_drop_loss_injection` tests and 3 `m5_diagnostic_surface_baseline` tests now pass (includes the uncommitted P4/S1 LSP contract target, 19/19) |
| Freeze | Done | `live17_20261226` — 590/590 `.rs`, `diff_count=0` |

## Declared limits

- Ownership across the cell stays programmer-managed.
- No production code auto-releases foreign handles.
- Closure: F3 is closed by measurement; P3 was closed by measurement on
  2026-12-26 once F4 (Rust + Python halves) also closed; P5 is not closed and
  CAUTION remains until P5 re-certification.

## Evidence

- Preregistration: `docs/compiler/AO-P3-F3-OWNED-SYNC-PREREG-01.md`
- Controls: `tests/p3_f3_owned_sync_controls.rs` (SHA-256
  `C97BD7CC8F731AC87C51F60B6CDE7DBB84A68A7DB781CCEBF0EF20797EC6B904`, 1633 lines)
- Mutation manifest: `tools/mutations/p3-f3-owned-sync-2026-12-26.json` (6 entries)
- Mutation report: `target/mutation_gate/p3_f3_owned_sync_report.json`
- Snapshot: `%TEMP%\shahin_snap_live17_20261226` · hashes
  `%TEMP%\snap_live17_hashes_20261226.txt` (590/590 `.rs`, `diff_count=0`)
- Results: `docs/compiler/RESULTS_P3_F3_OWNED_SYNC.md`
