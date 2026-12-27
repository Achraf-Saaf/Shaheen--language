# MILESTONE — P3/F4: Rust cdylib interop (Shahin calls Rust `cdylib`)

**Date:** 2026-12-25 (live15 refresh 2026-12-26; F4/P3 closure decision
2026-12-26) · **Status:** closed by measurement in debug and release (F4
closed together with the Python half; P3 closed by measurement); **P5 is not
closed** · **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in
force** (this slice is not P5).

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Rust cdylib smoke (add/mul/scale) on both routes | Measured | output `7`, `14`, rc=0 |
| Unsafe boundary enforced on both routes | Measured | `p3_f4_rust_unsafe_boundary_both_routes` |
| Missing symbol fails at link (fail-closed) | Measured | `p3_f4_rust_missing_symbol_fails_at_link_both_routes` |
| Ownership truth: one free, no leak, no double-free | Measured | `p3_f4_rust_ownership_truth_no_double_free_both_routes` |
| ABI `i32` casts explicit, no `%%` IR | Measured | `p3_f4_rust_abi_i32_casts_both_routes` |
| String read | Measured | `p3_f4_rust_string_read_both_routes` |
| Borrowed read/write through pointer | Measured | `p3_f4_rust_borrowed_read_both_routes`, `_borrowed_write_` |
| Ordinary extern unaffected | Measured | `p3_f4_rust_ordinary_extern_unaffected_both_routes` |
| 12 F4 controls, debug | 12/12 passed | 25.00s in the debug chain |
| 12 F4 controls, release | 12/12 passed | 13.12s in the release chain |
| Mutation gate | 7/7 killed, 7/7 restored byte-identical | `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` |
| Full debug chain (slice record) | 2113 passed, 0 failed, 7 ignored | as recorded |
| Full release chain (slice record) | 2109 passed, 0 failed, 7 ignored | as recorded |
| Latest full chains (post-review, clean tree) | debug 5106/0/51, 330 targets, exit 0 (`target/full_chain_debug_final.log`, 2026-12-27); release 5101/0/51, 330 targets, exit 0 | the earlier debug 5084/3/51 and release 5077/5/51 runs are superseded: the `m5` counts now match measured 34/8 and the `cli_drop_loss_injection` hook compiles in every profile (inert unless `SHAHIN_INJECT_DROP_LOSS` is set); no F4 failure |
| Sensitive controls | Green | ownership 7/7, collections 9/9, F1 12/12, F4 12/12 |
| Freeze | Done | `live15_20261226` — 589/589 `.rs`, `diff_count=0` |

## Declared limits

- Rust cdylib only; Python cdylib interop is a separate P3/F4 slice.
- Ownership across the FFI boundary stays programmer-managed (F1 §5 boundary);
  Shahin never auto-releases foreign pointers.
- No production code change for F4 beyond tests: F4 reuses the F1 pipeline.
- The live15 refresh snapshots the current working tree; it also contains
  uncommitted P3/F2 and P3/F4-Python work, so it is a tree freeze, not evidence
  that those slices are closed.
- **Closure:** F4 is closed by measurement together with the Python half
  (both halves 12/12 on both routes in debug and release, mutation gates
  7/7 + 7/7 killed/restored byte-identical), and P3 is closed by measurement
  (F1–F4 all closed; the F2 real-server gate is satisfied). P5 is not closed;
  `CAUTION` remains until P5 re-certification. The `m5` baseline counts and the
  `cli_drop_loss_injection` release behavior are recorded, not hidden; both were
  fixed on 2026-12-27 and the full release chain is green (5101/0/51).
  See `docs/compiler/RESULTS_P3_F4_PYTHON_CDYLIB.md` §8.

## Evidence

- Preregistration: `docs/compiler/AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01.md`
  (SHA-256 `F4D8701A7EC6B3D49ED32C4823A9C74AB1CBBDEC77C40E9C5ADCEFBFFCFCD5D0`).
- Controls: `tests/p3_f4_rust_cdylib_controls.rs` (SHA-256
  `6A975E0AD1D8C94EFFA8EEB04FD5EB84463B0870A7CFF67D640CDB1601CC57E6`, 638 lines).
- Mutation manifest: `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` (7 entries).
- Manifest SHA-256: `55b856c25162917c58f7b17923c776b69de1e3535d7db178ecefbd091c4833c8`.
- Fresh mutation report: `target/mutation_gate/p3_f4_rust_report.json` (7/7 killed, 7/7 restored).
- Snapshot: `%TEMP%\shahin_snap_live15_20261226` · hashes
  `%TEMP%\snap_live15_hashes_20261226.txt` (589/589 `.rs`, `diff_count=0`).
  The earlier `%TEMP%\shahin_snap_live15_20261225` snapshot (587/587) remains.
- Results: `docs/compiler/RESULTS_P3_F4_RUST_CDYLIB.md`.
