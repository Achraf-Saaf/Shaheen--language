# MILESTONE — P3/F4 deferred Python half: Python interop through a C-ABI shim

**Date:** 2026-12-26 · **Status:** closed by measurement in debug and release
(F4 closed with the Rust half; P3 closed by measurement); P5 not closed ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force** (this
slice is not P5).

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Python 3.15.2 embeddable via C-ABI shim built with bundled gcc | Measured | prereg §0 B3; shim build exit 0 |
| Shahin calls shim exports through F1 `خارجي` + `--link-lib`/`--link-dir` | Measured | control 1 (both routes, debug + release) |
| Unsafe boundary enforced on both routes | Measured | `p3_f4_python_unsafe_boundary_both_routes` |
| Missing symbol fails at link (fail-closed) | Measured | `p3_f4_python_missing_symbol_fails_at_link_both_routes` |
| Ownership O1 borrowed views (slot/array/string/increment) | Measured | controls 2, 3, 4, 7 |
| Ownership O2 shim-allocated box and string freed once | Measured | controls 5, 12 |
| Ownership O3 Shahin-allocated slot written by shim, freed once | Measured | control 6 |
| ABI casts (i32) explicit; no `%%` IR | Measured | control 10 |
| Verbatim C symbol + `declare` emitted | Measured | control 1 (`declare i64 @py_add(i64, i64)`, no `@w_py_add`) |
| Ordinary extern unaffected | Measured | control 12 |
| 12 controls debug (both routes) | 12/12 passed | 20.09s re-verified on committed tree (16.66s pre-refactor) |
| 12 controls release (both routes) | 12/12 passed | 26.29s re-verified on committed tree (16.22s pre-refactor) |
| Mutation gate | 7/7 killed, 7/7 restored byte-identical | `tools/mutations/p3-f4-python-cdylib-2026-12-26.json` |
| Sensitive controls | Green | ownership 7/7, e10 9/9, F1 12/12, Rust F4 12/12, Python 12/12 |
| Full debug chain (post-review, clean tree) | 330 result lines, 5106 passed, 0 failed, 51 ignored, exit 0 (re-run 2026-12-27 after the m5 and injection-hook fixes; earlier run was 328 result lines, 5084 passed, 3 failed) | `target/full_chain_debug_final.log`; earlier log `%TEMP%\full_chain_debug_python_final.log` |
| Full release chain (post-review, clean tree) | earlier 328 result lines, 5077 passed, 5 failed, 51 ignored; now 330 targets, 5101 passed, 0 failed, 51 ignored, exit 0 (m5 counts and release-safe injection hook fixed 2026-12-27) | `target/full_chain_release_final.log` |
| Freeze | `%TEMP%\shahin_snap_live16_20261226` | `%TEMP%\snap_live16_hashes_20261226.txt` |

## Declared limits

- Python stays external: the test builds a C-ABI shim DLL against the installed
  Python with the bundled gcc; the compiler does not invoke Python, parse
  `Python.h`, or generate bindings.
- `python315.dll` must be on `PATH` at compile (post-link run) and run time;
  without it the executable fails with `0xc0000135`.
- Ownership across the FFI boundary stays programmer-managed (F1 §5 boundary);
  no automatic finalizer/GC. Python allocations are outside Shahin's leak
  tracker; controls assert exact-once explicit release and no
  `MEMORY LEAK DETECTED`.
- No production code change: this slice reuses the F1 pipeline.
- **Closure:** F4 is closed by measurement together with the Rust half, and
  P3 is closed by measurement (F1–F4 all closed; F2 real-server gate
  satisfied). P5 is not closed; `CAUTION` remains until P5 re-certification.
  The `m5` diagnostic-surface counts and the `cli_drop_loss_injection` release
  behavior are recorded, not hidden; both were fixed on 2026-12-27 and the
  release chain is green. See
  `docs/compiler/RESULTS_P3_F4_PYTHON_CDYLIB.md` §8.

## Evidence

- Preregistration: `docs/compiler/AO-P3-F4-PYTHON-CDYLIB-INTEROP-PREREG-01.md`
  (SHA-256 `873D8C030784B640ED33D86A3848104B4574790F770E736E6AC37533DB69C400`).
- Controls: `tests/p3_f4_python_cdylib_controls.rs` (SHA-256
  `00C8B0EC97F939AE04B4ADF9087768D930E9CAEBE11C6CC499C820ECCB54E835`, 762 lines).
- Mutation manifest: `tools/mutations/p3-f4-python-cdylib-2026-12-26.json` (7 entries).
- Results: `docs/compiler/RESULTS_P3_F4_PYTHON_CDYLIB.md`.
- Snapshot: `%TEMP%\shahin_snap_live16_20261226` · hashes `%TEMP%\snap_live16_hashes_20261226.txt`
  (590/590 `.rs`, `diff_count=0`).
