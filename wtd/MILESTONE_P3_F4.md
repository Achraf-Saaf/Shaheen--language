# MILESTONE — P3/F4: Rust cdylib interop (Shahin calls Rust `cdylib`)

**Date:** 2026-12-25 · **Status:** closed by measurement in debug and release ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force** (F4 is not P5).

## What closed

| Item | Status | Evidence |
|---|---|---|
| Rust cdylib smoke (add/mul/scale) on both routes | Closed | output `7`, `14`, rc=0 |
| Unsafe boundary enforced on both routes | Closed | `p3_f4_rust_unsafe_boundary_both_routes` |
| Missing symbol fails at link (fail-closed) | Closed | `p3_f4_rust_missing_symbol_fails_at_link_both_routes` |
| Ownership truth: one free, no leak, no double-free | Closed | `p3_f4_rust_ownership_truth_no_double_free_both_routes` |
| ABI casts (i32/f64) explicit, no bitcast | Closed | `p3_f4_rust_abi_i32_casts_both_routes`, `_f64_casts_` |
| Strings round-trip | Closed | `p3_f4_rust_string_read_both_routes` |
| Borrowed write through pointer | Closed | `p3_f4_rust_borrowed_write_both_routes` |
| `declare` emitted per used symbol | Closed | `p3_f4_rust_declare_emitted_both_routes` |
| C symbol verbatim (no `w_`/sanitizer) | Closed | `p3_f4_rust_c_symbol_verbatim_both_routes` |
| Link options propagated | Closed | `p3_f4_rust_link_libs_propagated_both_routes` |
| No auto-release of foreign pointers | Closed | `p3_f4_rust_no_auto_release_both_routes` |
| 12 F4 controls debug | Green | 12/12 (`37.58s`) |
| Mutation gate | 7/7 killed, 7/7 restored byte-identical | `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` |
| Full debug chain | Green | 2113 passed, 0 failed, 7 ignored |
| Full release chain | Green | 2109 passed, 0 failed, 7 ignored |
| Sensitive controls | Green | ownership 7/7, collections 9/9, F1 15/15, F4 12/12 |
| Freeze | Done | `live15` — 587/587 `.rs`, `diff_count=0` |

## Declared limits

- Rust cdylib only; Python deferred to a later slice.
- Ownership across the FFI boundary stays programmer-managed (F1 §5 boundary);
  Shahin never auto-releases foreign pointers.
- No production code change for F4 beyond tests: F4 reuses the F1 pipeline.
- CAUTION remains until P5.

## Evidence

- Preregistration: `docs/compiler/AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01.md`
  (SHA-256 `F4D8701A7EC6B3D49ED32C4823A9C74AB1CBBDEC77C40E9C5ADCEFBFFCFCD5D0`).
- Controls: `tests/p3_f4_rust_cdylib_controls.rs` (SHA-256
  `6A975E0AD1D8C94EFFA8EEB04FD5EB84463B0870A7CFF67D640CDB1601CC57E6`, 638 lines).
- Mutation manifest: `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` (7 entries).
- Snapshot: `%TEMP%\shahin_snap_live15_20261225` · hashes `%TEMP%\snap_live15_hashes.txt`
  (587/587 `.rs`, `diff_count=0`).
- Results: `docs/compiler/RESULTS_P3_F4_RUST_CDYLIB.md`.