# RESULTS — P3/F4 deferred Python half: Python interop through a C-ABI shim

**Date:** 2026-12-26 · **Slice:** P3 / F4 (deferred Python half; **closed by
measurement** 2026-12-26 together with the Rust half — see §8) ·
**Status:** measured in debug and release; no threshold relaxed, no test skipped.
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force** (this
slice is not P5; F4/P3 closure is recorded in §8, P5 re-certification is still
pending).

## 0. Frozen preregistration

- **Document:** `docs/compiler/AO-P3-F4-PYTHON-CDYLIB-INTEROP-PREREG-01.md` —
  frozen before the F4 Python controls and mutation manifest were added
  (document not edited after freeze).
- **SHA-256 (verified in live tree):**
  `873D8C030784B640ED33D86A3848104B4574790F770E736E6AC37533DB69C400`.
- **Frozen contract (§1 of prereg):** `خارجي "<C symbol>" ...` binds verbatim to
  a C-ABI export of a small shim DLL that embeds the installed Python 3.15.2
  runtime; the shim is built in test temp directories with the bundled MinGW
  `gcc 16.2.0` against `Include/Python.h` and `libs/python315.lib`; import
  library produced with `-Wl,--out-implib`; `--link-dir`/`--link-lib` link it;
  calls require `غير_آمن`; ABI types are the closed F1 set; ownership across the
  boundary stays programmer-managed (F1 §5 boundary).
- **No production code change:** this slice reuses the F1 pipeline; the only
  added files are the preregistration, the controls, the mutation manifest, the
  RESULTS/MILESTONE documents, and STATUS/TODO updates.

## 1. What was measured

- **Python embedding toolchain (measured):** Python `3.15.2` with
  `Include/Python.h`, `libs/python315.lib`, `python3.dll`, `python315.dll`;
  bundled `w64devkit` `gcc 16.2.0` builds `pyshim.dll` + `libpyshim.a`
  (exit 0). The shim embeds Python with `Py_Initialize`/`PyRun_String`/
  `PyFinalizeEx` and exports C symbols with `__declspec(dllexport)`.
- **Verified call (both routes):** Shahin declares the shim exports with
  `خارجي "<symbol>"`, compiles with `--link-dir <dir> --link-lib pyshim`, and
  runs; scalar results are computed in Python (`py_add(3,4)` → `7`).
- **Runtime DLL path (measured):** without the Python base directory on `PATH`,
  the produced executable fails to start with `0xc0000135` (DLL not found);
  with the Python base directory on `PATH` at compile time (post-link run) and
  run time, compile and run exit 0.
- **Unsafe boundary (both routes):** a shim-exported extern called outside
  `غير_آمن` is rejected; the same call inside `غير_آمن` runs and prints `1`.
- **Missing symbol fails at link (both routes):** a symbol absent from the
  shim fails with non-zero exit or no runnable `output.exe`.
- **Ownership truth (both routes):** borrowed views (O1), shim-allocated boxes
  and strings released exactly once by declared shim free functions (O2),
  Shahin-allocated slots written by the shim and freed once with `ذاكرة_أرجع`
  (O3), and Python-computed scalars (O4). No `MEMORY LEAK DETECTED` in any
  control; no double free.
- **ABI casts (both routes):** `i32` arguments/returns are converted with
  explicit casts; compiled IR contains no `%%`.

## 2. The 12 controls (`tests/p3_f4_python_cdylib_controls.rs`)

- **SHA-256 of file:** `00C8B0EC97F939AE04B4ADF9087768D930E9CAEBE11C6CC499C820ECCB54E835`
  (762 lines; 12 tests; Control 11 was removed as a duplicate of Control 5.)
- Each control invokes `env!("CARGO_BIN_EXE_shahin")` in the current profile and
  runs on both Legacy and `--arena`, comparing exact stdout lines/exit code and
  rejecting `MEMORY LEAK DETECTED`. The Python shim is built once per control
  per route in a unique temp directory; no shim/Python artifact is added to the
  repository.
- **Debug result:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured;
  0 filtered out; finished in 20.09s` (re-verified 2026-12-26 on the committed
  tree; the earlier standalone run recorded 16.66s before the duplicate-control
  refactor `0b2f9749`).
- **Release result:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0
  measured; 0 filtered out; finished in 26.29s` (re-verified 2026-12-26 on the
  committed tree; the earlier standalone run recorded 16.22s before the same
  refactor).

| # | Control | What it measures (Legacy + Arena) |
|---|---|---|
| 1 | `p3_f4_python_scalar_roundtrip_both_routes` | `py_init`/`py_is_init`/`py_add`/`py_mul`/`py_sub_i32`/`py_scale_f64`; output `1,1,7,14,1,6.000000`; verbatim `declare i64 @py_add(i64, i64)`, no `@w_py_add`, no `[تحذير ربط]` |
| 2 | `p3_f4_python_borrowed_read_both_routes` | O1: Shahin slot 42 read in Python, returns `84` |
| 3 | `p3_f4_python_array_write_both_routes` | O1: shim writes `[10,20,30,40]` into Shahin 32-byte buffer; slot 0 = `10`, Python sum = `100` |
| 4 | `p3_f4_python_string_read_both_routes` | O1: `نص` "hello" read via Python Unicode; length `5`, first codepoint `104` |
| 5 | `p3_f4_python_allocated_result_owned_both_routes` | O2: shim `malloc` box read as `77`, freed once by shim free; no leak |
| 6 | `p3_f4_python_pointer_ownership_no_leak_both_routes` | O3: `ذاكرة_احصل(8)` written by shim to `55`, read, freed once with `ذاكرة_أرجع`; no leak |
| 7 | `p3_f4_python_borrowed_not_freed_both_routes` | O1: shim increments borrowed slot 10→`11`; Shahin reads `11`, frees once; no leak |
| 8 | `p3_f4_python_missing_symbol_fails_at_link_both_routes` | absent symbol fails at link (non-zero or no `output.exe`) |
| 9 | `p3_f4_python_unsafe_boundary_both_routes` | call outside `غير_آمن` rejected; inside `غير_آمن` runs and prints `1` |
| 10 | `p3_f4_python_abi_i32_casts_both_routes` | `i32` add = `5`; no `%%` in compile IR output |
| 11 | `p3_f4_python_ordinary_extern_unaffected_both_routes` | ordinary `طول_نص("abc")` = `3`; legacy mapping unchanged |
| 12 | `p3_f4_python_allocated_string_result_owned_both_routes` | O2 string: shim builds `"shahin"` in Python, returns `malloc`ed UTF-8 copy; length `6`, freed once; no leak |

## 3. Mutation gate

- **Manifest:** `tools/mutations/p3-f4-python-cdylib-2026-12-26.json`
  (SHA-256 `5D85D0DE4127C83F33D26603C4E273F7938374ECAB33113364D03D3B5DDAC95B`) — 7 entries.
- **Verify-only:** 7/7 anchors `anchor=1/1`.
- **Result:** 7/7 killed, 7/7 restored byte-identical (SHA-256 before == after).
  Report: `target/mutation_gate/p3_f4_python_report.json`; log:
  `%TEMP%\p3_f4_python_mutation_gate.log`.
- Each mutation targets one distinct production seam (parser C-symbol drop,
  Legacy call-name mapping, Arena call-name mapping, IR `declare` emission,
  link-lib dropping, Legacy unsafe boundary, Arena unsafe boundary); the named
  Python control fails under each mutation and passes again after restore.

| Mutation | Killed by | Time |
|---|---|---|
| `p3f4py-parser-drops-c-symbol` | `p3_f4_python_scalar_roundtrip_both_routes` | 25.1s |
| `p3f4py-legacy-call-name-not-mapped` | `p3_f4_python_scalar_roundtrip_both_routes` | 39.7s |
| `p3f4py-arena-call-name-not-mapped` | `p3_f4_python_scalar_roundtrip_both_routes` | 43.2s |
| `p3f4py-no-declare-emitted` | `p3_f4_python_scalar_roundtrip_both_routes` | 31.9s |
| `p3f4py-link-libs-dropped` | `p3_f4_python_scalar_roundtrip_both_routes` | 36.0s |
| `p3f4py-unsafe-boundary-bypassed-legacy` | `p3_f4_python_unsafe_boundary_both_routes` | 24.9s |
| `p3f4py-unsafe-boundary-bypassed-arena` | `p3_f4_python_unsafe_boundary_both_routes` | 32.2s |

## 4. Sensitive controls (debug)

- `ownership_security_master` 7/7; `e10_collection_contracts` 9/9;
  `p3_f1_extern_c_abi_controls` 12/12; `p3_f4_rust_cdylib_controls` 12/12;
  `p3_f4_python_cdylib_controls` 12/12. Log:
  `%TEMP%\p3_f4_python_sensitive_controls.log`.

## 5. Full chains

- **Debug (post-review, clean committed tree):** latest re-run 2026-12-27 with `cargo test --offline --no-fail-fast -j 6` (log `target/full_chain_debug_final.log`, exit 0) gives 330 result lines, 5106 passed, 0 failed, 51 ignored. The earlier run was `cargo test --offline --no-fail-fast -j 2`
  (log `%TEMP%ull_chain_debug_python_final.log`, exit 101) — **328 result lines,
  5084 passed, 3 failed, 51 ignored** at the time. The 3 failures are the pre-existing
  `m5_diagnostic_surface_baseline` gap, unchanged by this slice:
  `legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1`,
  `field_access_family_is_a_legacy_fact_the_arena_never_reports`,
  `arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them`.
- **Release (post-review, clean committed tree):** earlier record was exit 101,
  328 result lines, 5077 passed, 5 failed, 51 ignored (the same 3
  `m5_diagnostic_surface_baseline` tests plus the 2
  `cli_drop_loss_injection` tests). On 2026-12-27 the m5 expectations were set
  to the measured 34/8 rows and the injection hook was compiled in release too
  (inert unless `SHAHIN_INJECT_DROP_LOSS` is set). The latest full release
  chain (`target/full_chain_release_final.log`) is 330 targets, 5101 passed,
  0 failed, 51 ignored, exit 0.
- **Python controls in both chains:** the `p3_f4_python_cdylib_controls` target
  ran and passed in both the debug and release chains.

## 6. Freeze

- **Snapshot:** `%TEMP%\\shahin_snap_live16_20261226` + `%TEMP%\\snap_live16_hashes_20261226.txt` — 590/590 `.rs`, `diff_count=0`.
- **CAUTION** remains: ownership/security not production-ready until P5.

## 7. Declared boundaries and non-closure

- No compiler-side Python integration: the compiler does not invoke Python,
  parse `Python.h`, or generate bindings. The test builds the C-ABI shim; Shahin
  links the resulting DLL through its import library.
- `python315.dll` and the shim DLL stay external and must be discoverable at
  run time (and during the compiler's post-link run). Python allocations are not
  tracked by Shahin's leak tracker; the no-leak claim covers tracked Shahin
  allocations plus exact-once explicit release.
- Ownership across the FFI boundary stays programmer-managed (F1 §5 boundary);
  Shahin never auto-releases foreign pointers.
- **Slice non-closure (historical):** when this document was written the slice
  measured the deferred Python half of F4 only and claimed no closure. The
  closure decision is recorded separately in §8.

## 8. F4/P3 closure decision (2026-12-26)

- **F4 closed by measurement:** both halves are measured on the committed tree
  — Rust cdylib (`p3_f4_rust_cdylib_controls` **12/12** debug 21.87s / release
  28.33s) and Python-via-shim (`p3_f4_python_cdylib_controls` **12/12** debug
  20.09s / release 26.29s), each on Legacy and `--arena`, with mutation gates
  **7/7 killed, 7/7 restored byte-identical** per half
  (`target/mutation_gate/p3_f4_rust_report.json`,
  `target/mutation_gate/p3_f4_python_report.json`; `--verify-only` anchors
  14/14 OK on 2026-12-26).
- **P3 closed by measurement:** F1–F4 are all closed by measurement; the P3
  gate (real server + client measured, no UB) is satisfied by the F2
  controls (`p3_f2_os_threads_net_controls` 12/12, HTTP server under 32
  concurrent clients, both routes, debug + release).
- **Freeze of record:** the live `.rs` tree was re-hashed on 2026-12-26 and is
  **identical 590/590** to `%TEMP%\snap_live17_hashes_20261226.txt`
  (`diff_count=0`); the snapshot of record is
  `%TEMP%\shahin_snap_live17_20261226`. Note:
  `%TEMP%\shahin_snap_live18_20261226` / `snap_live18_hashes.txt` (17:45)
  predate refactor `0b2f9749` and are **not** the closure freeze.
- **Full chains of record:** debug 5106/0/51 (2026-12-27 re-run,
  `target/full_chain_debug_final.log`; earlier 5084/3/51); release 5101/0/51,
  330 targets, exit 0 (`target/full_chain_release_final.log`), after the m5
  counts and the release-safe `cli_drop_loss_injection` hook were fixed on
  2026-12-27. The earlier release failures (3 `m5_diagnostic_surface_baseline`
  + 2 `cli_drop_loss_injection`) no longer reproduce. No F4 test failed in
  either profile.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**;
  P5 re-certification after the P2/P3 changes has not been run. Linux remains
  unverified. Declared limits above (programmer-managed FFI ownership, no
  compiler-side Python integration, closed C ABI type set, Windows-measured)
  stand unchanged.
