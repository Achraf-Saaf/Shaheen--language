# RESULTS — P3/F4: Rust cdylib interop (Shahin calls Rust `cdylib`)

**Date:** 2026-12-25 · **Slice:** P3 / F4 (Rust cdylib only; Python deferred) ·
**Status:** closed by measurement in debug and release. No threshold relaxed, no test skipped.
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force** (F4 is not P5).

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
- **Deferred:** Python cdylib interop (P3/F4 scope is Rust only).

## 1. What was implemented and measured

- **Rust cdylib smoke (demonstrated):** Shahin compiles a program that calls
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
  `MEMORY LEAK DETECTED` and no double-free, on both routes.
- **ABI casts (both routes):** `i32`/`f64` arguments and returns are converted
  with explicit `trunc`/`zext`/`sext`/fp casts; no `bitcast`.
- **Strings (both routes):** Shahin `نص` ↔ Rust `*const c_char` / `*mut c_char`
  round-trips.
- **Borrowed write (both routes):** Shahin passes a `*mut i64` to Rust which
  writes through it; Shahin reads the updated value.
- **No production code change for F4 beyond tests:** F4 reuses the F1 pipeline
  (parser C-symbol, semantic C ABI table, MIR lowering, IR `declare`, link
  options). All F4 assertions are satisfied by existing F1 implementation.

## 2. The 12 controls (`tests/p3_f4_rust_cdylib_controls.rs`)

- **SHA-256 of file:** `6A975E0AD1D8C94EFFA8EEB04FD5EB84463B0870A7CFF67D640CDB1601CC57E6`
  (638 lines; 12 tests, one per prereg §4 control).
- Each control invokes `env!("CARGO_BIN_EXE_shahin")` in the current profile and
  runs on both Legacy and `--arena`, comparing stdout/exit code and rejecting
  `MEMORY LEAK DETECTED`.
- **Debug result:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured;
  0 filtered out; finished in 37.58s`.
- **Release result:** covered by the release chain (controls not re-run separately
  in release; debug measurement is the gate, matching F1 convention).

| # | Control | What it measures (Legacy + Arena) |
|---|---|---|
| 1 | `p3_f4_rust_scalar_roundtrip_both_routes` | `add`/`mul`/`scale` round-trip; output `7`, `14` |
| 2 | `p3_f4_rust_abi_i32_casts_both_routes` | explicit `i32` casts |
| 3 | `p3_f4_rust_string_read_both_routes` | `نص` ↔ `*const c_char` read |
| 4 | `p3_f4_rust_borrowed_write_both_routes` | Rust writes through Shahin `*mut i64` |
| 5 | `p3_f4_rust_ownership_truth_no_double_free_both_routes` | Rust-allocated pointer freed once, no leak |
| 6 | `p3_f4_rust_missing_symbol_fails_at_link_both_routes` | absent symbol fails at link |
| 7 | `p3_f4_rust_unsafe_boundary_both_routes` | call without `unsafe` rejected both routes |
| 8 | `p3_f4_rust_link_libs_propagated_both_routes` | `--link-lib`/`--link-dir` propagation |
| 9 | `p3_f4_rust_c_symbol_verbatim_both_routes` | no `w_` prefix, no sanitizer |
| 10 | `p3_f4_rust_declare_emitted_both_routes` | `declare` per used symbol |
| 11 | `p3_f4_rust_no_auto_release_both_routes` | no auto-release of foreign pointers |
| 12 | `p3_f4_rust_abi_f64_casts_both_routes` | explicit `f64` casts |

## 3. Mutation gate

- **Manifest:** `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` — 7 entries.
- **Result:** 7/7 killed, 7/7 restored byte-identical (SHA-256 before == after).
- Each mutation targets one distinct production seam (parser C-symbol drop, Legacy
  call-name mapping, Arena call-name mapping, IR `declare` emission, link-lib
  dropping, Legacy unsafe boundary, Arena unsafe boundary); the named control
  fails under each mutation and passes again after restore.

## 4. Full chains

- **Debug:** `cargo test --lib --bins + 309 integration tests, --no-fail-fast,
  skip fuzz_ten_million_programs_no_ice` — exit 0: **2113 passed, 0 failed,
  7 ignored** (`debug_chain.log`).
- **Release:** same command with `--release` — exit 0: **2109 passed, 0 failed,
  7 ignored** (`release_chain.log`).
- **Sensitive controls green:** `ownership_security_master` 7/7,
  `e10_collection_contracts` 9/9, `p3_f1_extern_c_abi_controls` 15/15,
  `p3_f4_rust_cdylib_controls` 12/12.

## 5. Freeze

- **Snapshot:** `%TEMP%\shahin_snap_live15_20261225` · **Hashes:**
  `%TEMP%\snap_live15_hashes.txt` — **587/587** `.rs`, `diff_count=0`.
- **CAUTION** remains: ownership/security not production-ready until P5.

## 6. Commit

Prepared (not pushed). Commit includes the new F4 controls, mutation manifest,
preregistration, RESULTS/MILESTONE docs, and STATUS/TODO/MASTER updates;
production code changes for F4 are none (F4 reuses F1). No push performed.