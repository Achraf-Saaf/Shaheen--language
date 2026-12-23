# Compiler Status

## P1

- Targeted P1 controls passed in debug and release on both routes.
- Full suite result recorded on 2026-12-21: 306 targets, 4911 passed, 0 failed, 46 ignored.
- No compiler behavior changed in the documentation pass.

## P2 (2026-12-22 Progress)

- **S1 (`collections`):** `p2_s1_collections_controls` **28/28** in both debug and release (with `stdlib_authority_axis` 6/6, `stdlib_unsupported_boundary` 7/7 in both debug and release); mutations 7/7 killed and restored. Full debug suite (prior to S2–S4 wiring): 306 targets, 4916 passed, 0 failed, 51 ignored. Full release suite after S2–S4 wiring: 309 targets, 4930 passed, 2 failed, 51 ignored; the two failures are `tests/cli_drop_loss_injection.rs` (hook gated by `#[cfg(debug_assertions)]`, passes in debug) and are unrelated to S1. S1 frozen at `%TEMP%\shahin_snap_live10_20261217` + `%TEMP%\snap_live10_hashes.txt` (571/571 `.rs` hashes, `diff_count=0`); see `docs/compiler/RESULTS_P2_S1_COLLECTIONS.md` and `MILESTONE_P2_S1.md`. Real collection builtin ops (`push`/`read`/`enqueue`/`dequeue`) remain gated as recorded in `AO-P2-S1-COLLECTIONS-PREREG-01.md`.
- **S2 (`نصوص.sha`) — closed by measurement 2026-12-23 (debug + release):** Implemented UTF-8 codepoint-aware iterative glob matcher `shahin_str_match` (`نص_يوافق`) in `src/qamar/runtime.c` (no catastrophic backtracking) and wired across `builtin_registry.rs`, `ast_to_mir.rs`, and `mir_to_ir.rs` (lazy declaration + literal borrow). During control authoring, a real defect was recorded BEFORE the production fix (`docs/compiler/AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md`): `"a" + "b"` crashed with `0xC0000005` on both routes; fixed in `src/mir_to_ir.rs` (load decision by operand shape, not `%N` name heuristic) and `src/ast_to_mir.rs` (Legacy `Add` result type for `(Str, Str)` is `Str`). `tests/p2_s2_text_controls.rs` **14/14** in debug and release (both routes, stdout parity, clean exit, no leak-reporter line, Drop sites in MIR via `check_with_drop_sites`); mutation gate `tools/mutations/p2-s2-text-2026-12-22.json` **killed 9/9, restored 9/9** byte-identical (7 in `runtime.c` + 2 for literal concat); full debug suite **311 targets, 4951 passed, 0 failed, 51 ignored** (`%TEMP%\full_chain_debug_p2_s2.log`, 1899.4s); full release suite **311 targets, 4944 passed, 2 failed, 51 ignored** (`%TEMP%\full_chain_release_p2_s2.log`, 5605.6s), the only 2 failures being the `debug_assertions`-gated `tests/cli_drop_loss_injection.rs` pair (passes in debug) unrelated to S2. Declared limits (not weakened): `shahin_init_memory`/`shahin_check_leaks` are not invoked in generated executables and some S2 helpers use untracked `malloc/free`, so no full heap-balance claim is made; `مصفوفة_احصل` on `نص_تقسيم` (`array<string>`) is rejected with `E20004` by the fail-closed guard and safe reads use `مصفوفة_مرجع`; `shahin_str_merge` owns its first argument (ownership fragility recorded). Additional read-only edge probes (not counted as controls) showed zero Legacy/Arena divergence across ~25 edge programs. S2 frozen at `%TEMP%\shahin_snap_live11_20261223` + `%TEMP%\snap_live11_hashes.txt`; see `docs/compiler/RESULTS_P2_S2_TEXT.md` and `MILESTONE_P2_S2.md`. No `commit`/`push` performed by this work; `VERIFY_OK` remains scoped to the approved frozen artifact only, live tree not re-certified.
- **S3 (`ملفات.sha` + `نظام_تشغيل.sha`) — closed by measurement 2026-12-23 (debug + release):** Existing runtime/wiring (`ملف_افتح`, `_فتح_ملف_c`, `_إغلاق_ملف_c`/`ملف_أغلق`, `_اقرأ_سطر_c`/`ملف_اقرأ_سطر`, `_اكتب_c`, `ملف_اكتب`, `ملف_اقرأ_كامل`, `ملف_اكتب_كامل`, `ملف_احذف`, `مجلد_أنشئ`, `مسار_التشغيل_الحالي`, `_احصل_مسار_حالي_c`, `ملف_الحجم`, `نظام_اسم`, `نظام_عدد_وسائط`/`نظام_وسيط`, `نظام_متغير_البيئة`/`نظام_عيّن_متغير`/`نظام_احذف_متغير`) closed with frozen pre-registration (`docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md`; states honestly that implementation pre-existed). Two Arena defects recorded BEFORE production fixes in separate documents: `AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION.md` (`: مؤشر` bindings from S3 calls rejected on Arena: `types_compatible` lacked recursive `Pointer` arm and `arena_type_kind_name` printed `غير_معروف`) fixed in `src/semantic_arena.rs`; `AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.md` (Arena double-dropped anonymous owned text-concat temp bound to a local, exit `0xC0000374`) fixed in `src/arena_to_mir.rs` by mirroring Legacy `consume_anonymous_owned_temp` with per-function `consumed_owned_temps` excluded from scope/exit Drop sweeps while keeping `StorageDead`. `tests/p2_s3_files_os_controls.rs` **14/14** in debug and release (both routes, stdout parity, clean exit, no leak-reporter line, file/dir/env/argv/cwd/large-file/cycle controls plus `check_with_drop_sites`); mutation gate `tools/mutations/p2-s3-files-os-2026-12-23.json` **killed 9/9, restored 9/9** byte-identical (7 in `runtime.c` + 1 in `semantic_arena.rs` + 1 in `arena_to_mir.rs`); full debug suite **312 result lines, 4965 passed, 0 failed, 51 ignored** (`%TEMP%\full_chain_debug_p2_s3.log`); full release suite **314 result lines, 4960 passed, 2 failed, 51 ignored** (`%TEMP%\full_chain_release_p2_s3.log`), the only 2 failures being the `debug_assertions`-gated `tests/cli_drop_loss_injection.rs` pair (passes in debug) unrelated to S3. Declared limits recorded (strict UTF-8 paths, byte size vs codepoints, generation-checked handles, registry quirks `_فتح_ملف_c`=`number` / `_احصل_مسار_حالي_c`=`string`, text line reader without embedded NUL, leak detector not invoked in generated executables, exact variable name `خطأ` resolves as result constructor 0, `مؤشر_جديد` with `: مؤشر` fails on both routes). S3 frozen at `%TEMP%\shahin_snap_live12_20261223` + `%TEMP%\snap_live12_hashes.txt` (573/573 `.rs`, `diff_count=0`); see `docs/compiler/RESULTS_P2_S3_FILES_OS.md` and `MILESTONE_P2_S3.md`. No `commit`/`push` performed by this work (concurrent agent committed files as `1a0b014f` before release measurements completed); `VERIFY_OK` remains scoped to the approved frozen artifact only, live tree not re-certified.
- **S4 (`جيسون.sha` + `--pkg` CLI) — closed by measurement 2026-12-23 (debug + release):** Pre-existing runtime/CLI implementation closed with frozen pre-registration (`docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md`; states honestly that the implementation pre-existed) and five defects recorded BEFORE production fixes (`AO-P2-S4-JSON-PKG-DEFECT-01..05`: strict RFC 8259 JSON parser/UTF-8/surrogates/`\u0000`/numbers/`جيسون_احصل_عدد`; `--pkg init` overwrite and template; manifest ignored by build/test; `--arena` route flag not propagated; trailing/unknown `--pkg` args ignored). Fixes in `src/qamar/runtime.c`, `src/package_manager.rs`, `src/main.rs`; `tests/p2_s4_json_pkg_controls.rs` **14/14** in debug and release (both routes, JSON + packages + exit-gate multi-file one-command build + in-language unit tests); mutation gate `tools/mutations/p2-s4-json-pkg-2026-12-23.json` **killed 10/10, restored 10/10** byte-identical (6 in `runtime.c` + 1 in `package_manager.rs` + 3 in `main.rs`; first anchor recalibrated after it survived with a narrower mutation, recorded); full debug suite **313 result lines, 4979 passed, 0 failed, 51 ignored** (`%TEMP%\full_chain_debug_p2_s4.log`), full release suite **313 result lines, 4972 passed, 2 failed, 51 ignored** (`%TEMP%\full_chain_release_p2_s4.log`), the only 2 failures being the `debug_assertions`-gated `tests/cli_drop_loss_injection.rs` pair (passes in debug). Declared limits: Legacy rejects non-`عام` imported function calls with `E30010` while Arena accepts (pre-existing, not fixed in S4); `src/stdlib/جيسون.sha` outside `STDLIB_FILES`; `PackageManager::build` remains a stub (gate authority is `shahin --pkg build`); `\u0000` rejected fail-closed; depth bound 64; `-0` normalized to 0; `جيسون_احصل_عدد` on decimal returns stored integer part; leak detector not invoked in generated executables and no full heap-balance claim; `--arena` supported after `--pkg build|test` only. Frozen at `%TEMP%\shahin_snap_live13_20261223` + `%TEMP%\snap_live13_hashes.txt` (**575/575** `.rs`, `diff_count=0`); see `docs/compiler/RESULTS_P2_S4_JSON_PKG.md` and `MILESTONE_P2_S4.md`. No `commit`/`push` performed by this work (concurrent agent committed S4 implementation in `f62558a6` and made CI test-path portability commits `f34b609e`/`67314d74`); `VERIFY_OK` remains scoped to the approved frozen artifact only, live tree not re-certified.
- **S4/P3 closure status:** S1–S4 are closed by measurement above (P2 closed). The initial P3 runtime slices (F2/F3) lines above remain implementation claims only: they have no frozen pre-registration, scored control set (Legacy + Arena, debug + release), mutation gate, or closure documentation; they are **not closed** and are not claimed as such.
- **P2 Gate (10 Real Programs):** `tests/p2_real_programs_e2e.rs` **10/10 passed** (native Windows `.exe` compile + run against `src/qamar/runtime.c`).

## P3 (Initial F2/F3 Runtime Slices, 2026-12-22)

- **F2 (TCP Networking):** Linked `-lws2_32` in `src/qamar/compile.rs` and added generation-checked Winsock2/POSIX loopback TCP runtime (`شبكة_استمع`, `شبكة_منفذ`, `شبكة_اقبل`, `شبكة_وصل`, `شبكة_أرسل`, `شبكة_استقبل`, `شبكة_أغلق`).
- **F3 (Sync & Thread Metadata):** Added `SRWLOCK`/`pthread_mutex_t` mutex counter (`قفل_عدد_جديد`, `قفل_عدد_عين`, `قفل_عدد_احصل`, `قفل_عدد_أضف`, `قفل_عدد_حرر`) plus `خيط_عدد` and `خيط_معرف`.
- **Verification:** `gcc -std=gnu99 -Wall -Wextra` clean (0 warnings, 0 errors); `tests/p3_net_sync_e2e.rs` **3/3 passed** (including stale double-close socket guard returning `-1`) and `tests/p3_http_concurrency_fmt_e2e.rs` **3/3 passed** in the P2/S4 debug and release chains; these remain exploratory checks, not a closed P3 slice.
- **Remaining P3 gaps:** Full C FFI (`خارجي`) binding to external libraries (e.g. SQLite), multi-threaded spawning (`خيط_شغّل`) + data-race-free borrow proofs, HTTP server under load, Python/Rust C-ABI bridges.

## Build Infrastructure

- `build.rs` `msvc_runtime_lib_dir()` now falls back to scanning Visual Studio 2022/2019 `VC/Tools/MSVC/*/lib/x64` when `vswhere.exe` returns empty (e.g. restricted environments).

## Linux Support Status

Linux support is **unverified**. Windows CI is the only verified gate.

Unverified steps:
- WSL and Ubuntu were installed, but the system still needs a reboot before Ubuntu can run.
- No `cargo xtask certify --fast` run has completed on Linux.
- No Linux CI job has passed end to end.
- `src/qamar/runtime.c` and the hello program have not been compiled and linked on Linux.
- The Linux smoke workflow (`.github/workflows/linux-smoke.yml`) is non-blocking and has not passed.

Do not treat a green Windows job as proof that Linux works.

## P5

- Fast certification passed on 2026-12-21 (Level 3 — Security Certified).
- Release certification passed on 2026-12-21 (Level 6 — Production Grade).
- Invariant audit passed.
- Re-certification has **not** yet been run after the 2026-12-22 P2/P3 changes.

## CAUTION

Decision: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.

Certification is strong, but blockers remain:
- Accepted evidence-drift cases are not fixed.
- Repository cleanup is not complete.
- Full debug/release suites have been run for the P2 closure (latest S4 chains: debug 313 result lines, 4979 passed, 0 failed; release 313 result lines, 4972 passed, 2 failed — only the `debug_assertions`-gated `cli_drop_loss_injection` pair), but P5 re-certification after the 2026-12-22/23 P2/P3 additions has not yet been run.
- No explicit approval to lift CAUTION has been recorded.

CAUTION is not lifted.

## Closure Registries

The remaining string-keyed closure registries in `src/arena_to_mir.rs` are justified.
Their keys are compiler-generated closure names. They are unique identities, not user-facing names.
See `src/arena_to_mir.rs` for the affected registries.

## Evidence Drift

Accepted evidence-drift cases remain documented, not fixed. Most are labeled `AST,MIR,LLVM IR`.

Narrower labels in the current set:
- `MIR,LLVM IR`: `tests/ao_ret_cast_int.sha`, `tests/f_write1_loop_accumulator.sha`, `tests/simple_test.sha`, `tests/test_matrix.sha`
- `AST,LLVM IR`: `tests/b23_probe_ambig.sha`
- `AST,MIR,LLVM IR`: `tests/phase4/fixtures/01_valid.sha`, `tests/ao_mir_temp_borrow_move.sha` and the other accepted cases

The six BlockStatement regressions are gone. `tests/ao_ret_cast_int.sha`, `tests/f_write1_loop_accumulator.sha`, `tests/simple_test.sha`, and `tests/test_matrix.sha` now match AST evidence.

## Both-Failed Cases

Both-failed cases are real shared failures. They are pinned by `all_nine_both_failed_cases_stay_both_failed` in `tests/phase4_compare_truthfulness.rs`.
