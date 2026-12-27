# RESULTS — P3/F3: owned-sync (ownership-guarded mutable cell)

**Date:** 2026-12-26 · **Slice:** P3 / F3 · **Status:** closed by measurement in
debug and release on both routes; **P3 closed by measurement 2026-12-26 once F4
closed; P5 is NOT closed**. No threshold relaxed,
no test skipped. **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in
force**.

## 0. Frozen preregistration

- **Document:** `docs/compiler/AO-P3-F3-OWNED-SYNC-PREREG-01.md` — frozen before
  production changes.
- **Controls:** `tests/p3_f3_owned_sync_controls.rs` (SHA-256
  `C97BD7CC8F731AC87C51F60B6CDE7DBB84A68A7DB781CCEBF0EF20797EC6B904`,
  1633 lines, 12 tests).
- **Mutation manifest:** `tools/mutations/p3-f3-owned-sync-2026-12-26.json`
  (6 entries).

## 1. What was measured

- **Owned cell lifecycle (both routes):** new/lock/try_lock/read/write/add/unlock/
  release/valid builtins compile and run on both routes.
- **Mutual exclusion and ownership (both routes):** guard token required for
  read/write; stale/invalid guards fail-closed.
- **Mutation gate:** 6/6 killed, 6/6 restored byte-identical.
- **Full chains:** debug 5106 passed, 0 failed, 51 ignored, 330 targets, exit 0
(re-run 2026-12-27 after the m5 and `cli_drop_loss_injection` fixes, log
`target/full_chain_debug_final.log`; the earlier debug run was 5084 passed,
3 failed, 51 ignored); release 5101 passed, 0 failed,
51 ignored, 330 targets, exit 0 (`cargo test --release --offline
--no-fail-fast -j 6`, log `target/full_chain_release_final.log`). The five
release failures are fixed: the two `cli_drop_loss_injection` tests now pass
because the injection hook compiles in release too (inert unless
`SHAHIN_INJECT_DROP_LOSS` is set), and the three `m5_diagnostic_surface_baseline`
tests now pass with the measured lexer counts (34 lexer rows, 8 field-access
rows). The release chain includes the uncommitted P4/S1 LSP contract test file
(19 tests, all passed).

## 2. Controls

- `p3_f3_owned_sync_controls`: 12/12 debug and release, both routes.

## 3. Mutation gate

- Manifest: `tools/mutations/p3-f3-owned-sync-2026-12-26.json` (6 entries).
- Result: 6/6 killed, 6/6 restored byte-identical.
- Report: `target/mutation_gate/p3_f3_owned_sync_report.json`.

## 4. Freeze

- Snapshot: `%TEMP%\shahin_snap_live17_20261226` + hashes
  `%TEMP%\snap_live17_hashes_20261226.txt` — 590/590 `.rs`, `diff_count=0`.
- CAUTION remains until P5. P3 closure was decided separately on 2026-12-26
  once F4 (Rust + Python halves) closed by measurement; see
  `RESULTS_P3_F4_PYTHON_CDYLIB.md` §8. P5 is not closed.
