# RESULTS — P3/F4: Rust cdylib interop (Shahin calls Rust `cdylib`)

**Date:** 2026-12-25 (live15 refresh 2026-12-26) · **Slice:** P3 / F4 (Rust half;
Python half is a separate slice) ·
**Status:** measured in debug and release; **F4 and P3 closed by measurement
2026-12-26** (see `RESULTS_P3_F4_PYTHON_CDYLIB.md` §8); **P5 is NOT closed**.
No threshold relaxed, no test skipped.
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force** (this
slice is not P5).

## 0. Frozen preregistration

- **Document:** `docs/compiler/AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01.md` — frozen before any
  production change for this slice and before F4 controls/mutation catalog.
- **SHA-256 (verified in live tree):**
  `F4D8701A7EC6B3D49ED32C4823A9C74AB1CBBDEC77C40E9C5ADCEFBFFCFCD5D0`
  (document not edited after freeze).
- **Frozen contract (§1 of prereg):** syntax `خارجي "sym" [دالة] name(params) [-> type]`
  reuses the F1 C-bound parser; the C symbol maps to the Rust exported symbol verbatim
  (no `w_` prefix, no `NameSanitizer`); `declare <ret> @<sym>(...)` emitted per used
  symbol; `--link-lib`/`--link-dir` repeated and propagated to `--pkg build|test`;
  calls require an explicit `unsafe { ... }` block; ABI casts are explicit
  (`trunc`/`zext`/`sext`); Rust ownership stays programmer-managed across the FFI
  boundary (F1 §5 boundary) — Shahin never auto-releases foreign pointers.
- **Separate slice:** Python cdylib interop is a separate P3/F4 slice and is not claimed here.

## 1. What was measured

- **Rust cdylib smoke (both routes):** Shahin compiles a program that calls
  `add (i64, i64) -> i64`, `mul (i64, i64) -> i64`, and `scale (i64) -> i64`
  exported by a Rust `cdylib` (`#[no_mangle] pub extern "C"`), via
  `--link-dir <dir> --link-lib <name>`, on both Legacy and Arena routes; output
  `7`, `14`, rc=0.
- **Unsafe boundary (both routes):** C-bound calls require an explicit `unsafe`
  block; calling without it fails on both routes with an error mentioning
  " Calling external function" / "unsafe block".
- **Missing symbol fails at link (both routes):** a program referencing a symbol
  absent from the cdylib fails at the linker step (fail-closed).
- **Ownership truth (both routes):** a Rust-allocated `*mut i64` returned to Shahin
  and freed exactly once via an `extern "C" fn dealloc` produces no
  `MEMORY LEAK DETECTED` and no double-free.
- **ABI casts (both routes):** `i32` arguments/returns are converted with explicit
  `trunc`/`zext` casts; no `%%` malformed IR.
- **Strings and borrowed memory (both routes):** Shahin `نص` ↔ Rust
  `*const c_char` read; Shahin passes a `*mut i64` that Rust writes through,
  and Shahin reads the updated value.
- **No production code change for F4 beyond tests:** F4 reuses the F1 pipeline
  (parser C-symbol, semantic C ABI table, MIR lowering, IR `declare`, link
  options). All F4 assertions are satisfied by the existing F1 implementation.

## 2. The 12 controls (`tests/p3_f4_rust_cdylib_controls.rs`)

- **SHA-256 of file:** `6A975E0AD1D8C94EFFA8EEB04FD5EB84463B0870A7CFF67D640CDB1601CC57E6`
  (638 lines; 12 tests).
- Each control invokes `env!("CARGO_BIN_EXE_shahin")` in the current profile and
  runs on both Legacy and `--arena`, comparing stdout/exit code and rejecting
  `MEMORY LEAK DETECTED`.
- **Debug result (full debug chain):** `test result: ok. 12 passed; 0 failed;
  0 ignored; 0 measured; 0 filtered out; finished in 25.00s`.
- **Release result (full release chain):** `test result: ok. 12 passed; 0 failed;
  0 ignored; 0 measured; 0 filtered out; finished in 13.12s`.

| # | Control | What it measures (Legacy + Arena) |
|---|---|---|
| 1 | `p3_f4_rust_scalar_roundtrip_both_routes` | `add`/`mul`/`scale` round-trip; output `7`, `14`, rc=0 |
| 2 | `p3_f4_rust_borrowed_read_both_routes` | Rust reads a Shahin slot (42) through a borrowed pointer |
| 3 | `p3_f4_rust_borrowed_write_both_routes` | Rust writes 99 through a Shahin `*mut i64`; Shahin reads it back |
| 4 | `p3_f4_rust_string_read_both_routes` | `نص` "hello" read as length 5 and first byte 104 |
| 5 | `p3_f4_rust_allocated_result_owned_both_routes` | Rust `malloc` box (77) read by Shahin, freed once; no leak |
| 6 | `p3_f4_rust_pointer_ownership_no_leak_both_routes` | Shahin allocates/writes/reads 55 and frees once; no leak |
| 7 | `p3_f4_rust_borrowed_not_freed_both_routes` | Rust increments borrowed 10→11; Shahin frees once; no leak |
| 8 | `p3_f4_rust_missing_symbol_fails_at_link_both_routes` | absent symbol fails at link (non-zero or no `output.exe`) |
| 9 | `p3_f4_rust_unsafe_boundary_both_routes` | call without `unsafe` rejected; inside `unsafe` runs |
| 10 | `p3_f4_rust_abi_i32_casts_both_routes` | explicit `i32` casts; result 5; no `%%` IR |
| 11 | `p3_f4_rust_ownership_truth_no_double_free_both_routes` | Rust-allocated pointer freed once; no leak, no crash |
| 12 | `p3_f4_rust_ordinary_extern_unaffected_both_routes` | ordinary extern `طول_نص("abc")` = 3; legacy mapping unchanged |

## 3. Mutation gate

- **Manifest:** `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` — 7 entries.
- **Manifest SHA-256:** `55b856c25162917c58f7b17923c776b69de1e3535d7db178ecefbd091c4833c8`.
- **Result:** 7/7 killed, 7/7 restored byte-identical (SHA-256 before == after).
- **Fresh mutation report:** `target/mutation_gate/p3_f4_rust_report.json` (7/7 killed, 7/7 restored).
- Each mutation targets one distinct production seam (parser C-symbol drop, Legacy
  call-name mapping, Arena call-name mapping, IR `declare` emission, link-lib
  dropping, Legacy unsafe boundary, Arena unsafe boundary); the named control
  fails under each mutation and passes again after restore.

## 4. Full chains (recorded)

- **Slice record:** debug **2113 passed, 0 failed, 7 ignored**; release
  **2109 passed, 0 failed, 7 ignored** (as recorded for the F4 slice).
- **Latest full chains (post-review, clean committed tree):** debug **330 targets, 5106 passed,
  0 failed, 51 ignored, exit 0** (re-run 2026-12-27, log
  `target/full_chain_debug_final.log`; the earlier debug run was 328 result lines,
  5084 passed, 3 failed); release now **330 targets, 5101 passed, 0 failed,
  51 ignored, exit 0** (`target/full_chain_release_final.log`). The earlier
  release failures (three `m5_diagnostic_surface_baseline` tests and two
  `cli_drop_loss_injection` tests) are fixed on 2026-12-27. F4 Rust controls
  passed 12/12 in both chains; F1 controls passed 12/12 in both chains.
- **Sensitive controls (debug):** `ownership_security_master` 7/7,
  `e10_collection_contracts` 9/9, `p3_f1_extern_c_abi_controls` 12/12,
  `p3_f4_rust_cdylib_controls` 12/12.
- These counts are evidence, not a closure criterion.

## 5. Freeze

- **Live15 refresh (2026-12-26):** `%TEMP%\shahin_snap_live15_20261226` ·
  **Hashes:** `%TEMP%\snap_live15_hashes_20261226.txt` — **589/589** `.rs`,
  `diff_count=0`.
- The snapshot copies the current working tree's `.rs` files. That tree also
  contains uncommitted P3/F2 and P3/F4-Python work, so this is a tree freeze,
  not evidence that those slices are closed.
- The earlier `%TEMP%\shahin_snap_live15_20261225` snapshot (587/587) remains.
- **CAUTION** remains: ownership/security not production-ready until P5.

## 6. Commit and non-closure

- Commits `7dd7b792` and `0751a3a9` contain the F4 Rust slice and the live15
  refresh (local, not pushed).
- **Closure decision (2026-12-26):** F4 is closed by measurement together with
  the Python half; P3 is closed by measurement (F1–F4 all closed; F2
  real-server gate satisfied). P5 is not closed and `CAUTION` remains. No
  threshold was relaxed; the `m5` baseline counts and the
  `cli_drop_loss_injection` release behavior are recorded, not hidden (both fixed
  on 2026-12-27; full release chain green at 5101/0/51). See
  `docs/compiler/RESULTS_P3_F4_PYTHON_CDYLIB.md` §8.
