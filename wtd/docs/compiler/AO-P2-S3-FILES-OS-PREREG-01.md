# AO-P2-S3-FILES-OS-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change, before adding controls and
mutations for this closure).
**Slice:** P2 / S3 — files, paths, OS/environment on Windows first (`ملفات.sha` +
`نظام_تشغيل.sha`).
**Date:** 2026-12-23.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance note (measured, not hidden)

The main S3 runtime/lowering implementation was already present in the working
tree (landed by concurrent work; see `docs/compiler/STATUS.md` §S3) when this
closure slice started. Therefore this document does **not** claim
preregistration-before-code for the pre-existing implementation itself; it
freezes the measurement contract, the dedicated controls, the two measured
defects, and the mutation plan before touching `src/semantic_arena.rs` /
`src/arena_to_mir.rs` or adding the S3 controls and mutation manifest. Both
measured defects are recorded in separate defect documents **before** their fix
(§3).

## 1. Contract (frozen, read from `src/qamar/runtime.c`)

- Paths arrive as UTF-8 `نص` bytes. On Windows the runtime converts strictly to
  UTF-16 (`MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS)`), uses
  wide Win32/CRT entry points, and never falls back to the active code page.
  An empty/NULL path or invalid UTF-8 fails (NULL / 0 / -1 per API).
- `مجلد_أنشئ` / `shahin_dir_create` creates every missing component of a
  nested path, splitting on `/` and `\`, and treats an existing directory as
  success. NULL means success; otherwise the result is a heap error text.
- `ملف_اكتب_كامل` / `shahin_file_write_all` writes the exact `strlen` bytes
  (`bin`-neutral text) and returns NULL on success or a heap error text on
  failure. `ملف_احذف` / `shahin_file_delete` returns NULL on success or a heap
  error text on failure.
- `ملف_موجود` / `_يوجد_ملف_c` (`shahin_file_exists_path`): `1` for a regular
  file only, `0` for missing path, directory, or NULL. `مجلد_موجود`
  (`shahin_dir_exists`): `1` for an existing directory, `0` otherwise.
  `_احذف_ملف_c` and `_أنشئ_مجلد_c` return `0` on success, `-1` on failure.
- `ملف_الحجم` / `shahin_file_size` returns the file size in **bytes**, or `-1`
  for missing/NULL/unreadable files. This is distinct from `طول_نص`, which
  counts Unicode codepoints.
- `ملف_اقرأ_كامل` / `shahin_file_read_all` returns heap text (UTF-8 bytes as
  stored) up to the 1 MiB `MAX_STRING_LENGTH` text bound, or NULL for a
  missing/unreadable/NULL path. Embedded NULs are not an accepted text
  contract; controls keep text payloads NUL-free.
- `ملف_افتح(مسار, وضع)` / `shahin_file_open`: mode `0=rb`, `1=wb`, `2=ab`,
  `3=r+b`; any other mode returns `0`. Returns a generation-checked opaque
  token (`index_bits=17`, slot index + generation starting at 1, max 4096
  slots) or `0` on failure.
- `_فتح_ملف_c(مسار, وضع)` / `shahin_file_open_mode` takes a mode string and
  returns the same token type (`0` on failure).
- `_إغلاق_ملف_c` / `ملف_أغلق` / `shahin_file_close`: `0` on success, `-1` for
  an invalid, stale, or already-closed token, or an `fclose` failure.
  Re-closing a closed token must return `-1` (generation guard).
- `ملف_اكتب(م, بيانات)` writes `strlen(data)` bytes; `_اكتب_c(م, بيانات, طول)`
  writes exactly `طول` bytes. Both return bytes written, or `-1` for
  invalid handle, NULL data, negative length, or write error.
  `_اكتب_كامل_c(مسار, بيانات, طول)` opens `"wb"` after validating path/data/
  length and returns bytes written or `-1` (including close failure).
- `ملف_اقرأ_سطر` / `_اقرأ_سطر_c` / `_اقرا_سطر_c` (`shahin_file_read_line`)
  return a heap text line with `\n` and trailing `\r` stripped; a blank line is
  `""` (not NULL); NULL at EOF, on a closed/invalid token, or on error; text
  allocation capped at 1 MiB.
- `مسار_التشغيل_الحالي` / `نظام_مسار_العمل` and `_احصل_مسار_حالي_c` return the
  heap UTF-8 absolute working directory of the running executable, or NULL.
- `نظام_اسم` (`shahin_os_name`) returns `"Windows"` on Windows.
- `نظام_عدد_وسائط` (`shahin_argc`) and `نظام_وسيط(فهرس)` (`shahin_argv`) use
  the Windows command line (`CommandLineToArgvW`); `نظام_وسيط` returns `""`
  for a negative or out-of-range index and preserves UTF-8 arguments.
- `نظام_متغير_البيئة` (`shahin_env_get`) returns the UTF-8 value, or `""` for
  an empty key, missing variable, or empty value. `نظام_عيّن_متغير`
  (`shahin_env_set`) returns `0` on success and `-1` for an empty key or
  failure. `نظام_احذف_متغير` (`shahin_env_remove`) returns `0` on success and
  `-1` for an empty key or failure.
- Registry quirks recorded as measured facts (not waived):
  - `_فتح_ملف_c` is declared `-> مؤشر` in `src/stdlib/ملفات.sha` while
    `src/builtin_registry.rs` classifies its builtin return as `number`
    (opaque generation token).
  - `_احصل_مسار_حالي_c` is classified `string` in the registry while the
    runtime returns a heap `char*` pointer handle.
- `_اقرأ_سطر_c` / `_اقرا_سطر_c` are bound to `shahin_file_read_line` (text),
  not to `shahin_file_read_line_result` (the length-carrying result API is not
  wired into the language ABI).
- `ملف_حرر_نتيجة_نص` has no runtime mapping in
  `ast_to_mir.rs::builtin_runtime_name_exact`; successful high-level file
  operations return NULL and error results are heap texts. Controls that
  intentionally exercise error results release the returned pointer with
  `تحرير` so the test itself does not manufacture a leak.

## 2. Measured defects to record before fix (§3)

1. **AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION** — Arena rejects a typed
   `: مؤشر` binding initialized by an S3 call:
   `متغير خطأ_مجلد: مؤشر = مجلد_أنشئ("د1")` →
   `تضارب في الأنواع: 'خطا_مجلد' لا يتطابق مع غير_معروف (السطر 2، العمود 5)`.
   Legacy succeeds. `resolve_pointer_annotation` returns `Pointer(Byte)` while
   `builtin_return_type_id` returns `Pointer(Unknown)`; `types_compatible`
   has no `Pointer` recursion and `arena_type_kind_name` has no `Pointer` arm.
2. **AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP** — Arena double-drops the
   anonymous owned concatenation temp bound to a text local:
   `متغير ب: نص = "مرح" + "با"` prints `مرحبا` then exits
   `3221226356` / `0xC0000374` (heap corruption) on Arena; Legacy exits 0.
   The MIR shows `Assign Local0 = Use(Copy(Local1))` and both `Local1`
   (anonymous temp) and `Local0` (named binding) dropped at `رجع 0`.
   Fix direction: mirror Legacy `consume_anonymous_owned_temp` in
   `ArenaToMir` with a per-function `consumed_owned_temps` set, excluded from
   scope and function sweep drops while keeping `StorageDead`.

Both defect documents are frozen before any edit to `src/semantic_arena.rs` or
`src/arena_to_mir.rs`.

## 3. Controls (14 planned, both routes, debug + release)

Every runtime control compiles and executes a real program on both routes
(Legacy default and Arena `--arena`) with the production `shahin` binary and
`src/qamar/runtime.c`, asserting identical stdout, clean exit (0), and no leak
reporter firing. File tests use each test's unique temp working directory and
clean up their paths; arguments are passed to the compiled executable.

1. `p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes` — nested Arabic
   directory creation with `/` and `\`, directory existence, file existence
   (file yes / directory no), write-all / read-all, file size in bytes, read
   lines including a blank line and EOF, delete file, missing read/delete
   status.
2. `p2_s3_pointer_annotation_with_file_apis` — `: مؤشر` bindings initialized
   from `مجلد_أنشئ`, `ملف_اكتب_كامل`, `مؤشر_جديد`, and `_احصل_مسار_حالي_c`;
   verify non-null CDist-style handles via `مؤشر_إلى_عدد` where applicable;
   guards defect 01. (Valid S3 handle creation returns token/handle non-zero;
   `مؤشر_جديد` behavior checked as existing pointer builtin.)
3. `p2_s3_concat_bound_text_local_survives_scope_sweep` — literal+literal
   concat bound to used/unused text locals, two-input concat, variable+variable
   concat, and block-scoped concat; assert stdout and exit 0 on both routes;
   guards defect 02.
4. `p2_s3_file_handles_lifecycle_modes_and_token_semantics` — open with modes
   0/1/2/3, invalid mode returns 0, write/read lines, double close returns -1,
   stale token remains invalid after close, close invalid/zero token -1.
5. `p2_s3_c_layer_file_and_dir_helpers` — `_فتح_ملف_c`, `_إغلاق_ملف_c` /
   `_اغلاق_ملف_c`, `_اقرأ_سطر_c` / `_اقرا_سطر_c`, `_اقرأ_كامل_c`, `_اكتب_c`,
   `_اكتب_كامل_c`, `_يوجد_ملف_c`, `_يوجد_مجلد_c`, `_أنشئ_مجلد_c`,
   `_احذف_ملف_c`, `_احصل_مسار_حالي_c` on both routes.
6. `p2_s3_error_sentinel_contracts` — missing file read returns NULL, write to
   missing parent returns non-NULL error text, delete missing returns non-NULL
   error text, create directory on an invalid path returns non-NULL error text;
   release any returned error text; successful write/delete return NULL.
7. `p2_s3_file_size_bytes_vs_text_length_codepoints` — Arabic UTF-8 payload:
   `ملف_الحجم` equals byte count while `طول_نص` equals codepoint count; they
   differ for Arabic text and match for ASCII.
8. `p2_s3_env_utf8_get_set_remove` — set/get/remove a Unicode-named or Unicode
   valued variable (ASCII key with Arabic value to stay portable), missing key
   returns empty text, empty key set/remove return -1, remove then get empty.
9. `p2_s3_args_utf8_argv_and_argc` — compile once, run with Arabic UTF-8 args:
   `نظام_عدد_وسائط` counts the executable plus args; `نظام_وسيط` returns exact
   args; negative and out-of-range indices return empty text.
10. `p2_s3_cwd_and_os_name_windows` — `نظام_اسم` equals `"Windows"`,
    `مسار_التشغيل_الحالي` and `نظام_مسار_العمل` are non-empty absolute paths
    pointing at the test working directory; `_احصل_مسار_حالي_c` matches.
11. `p2_s3_large_file_over_64kb_roundtrip` — write a >64 KiB UTF-8 text file,
    check byte size, read all, verify length and selected content; delete file.
12. `p2_s3_arena_temp_ownership_mir_drop_evidence` — `shahin::check_with_drop_sites`
    observes Drop sites for S3 text locals and the concat-bound local, matching
    the single-owner contract (guards defect 02 at MIR level; Arena lowering
    includes `consumed_owned_temps` exclusion).
13. `p2_s3_routes_parity_combined_files_pipeline` — combined S3 pipeline
    (dirs/files/lines/cwd/os/env/handles) asserts Legacy and Arena stdout are
    byte-identical and match expected lines.
14. `p2_s3_file_ops_cycle_stress` — repeated create/write/read/size/delete
    cycles on both routes with stable output and no crash/leak report.

## 4. Mutation plan (frozen, ≥3)

Catalog: `tools/mutations/p2-s3-files-os-2026-12-23.json` — each mutation has an
exact anchor (`occurrences` 1) and named killer control(s); each must be killed
by at least one registered S3 control and be restored byte-identically
(SHA-256 before == after). Planned mutations (at least):

1. `p2s3-file-open-mode-one-read` — `shahin_file_open` maps mode 1 to `"rb"`
   instead of `"wb"` (kills control 4/13).
2. `p2s3-file-close-double-close-accepted` — `shahin_file_close` fails to clear
   the slot/active flag so a second close succeeds (kills control 4).
3. `p2s3-read-line-keeps-newline` — `shahin_file_read_line` leaves `\n` in the
   returned line (kills control 1/5/13).
4. `p2s3-dir-create-shallow` — `shahin_dir_create` skips nested component
   creation (kills control 1/13).
5. `p2s3-file-size-codepoints` — `shahin_file_size` returns codepoint/stripped
   value or wrong byte count (kills control 7/11/13); exact anchor chosen after
   reading the current function body.
6. `p2s3-argv-off-by-one` — `shahin_argv` returns `argv[index+1]`/wrong index
   (kills control 9/13).
7. `p2s3-env-get-null-for-missing` — `shahin_env_get` returns NULL instead of
   `""` for a missing key (kills control 8/13).
8. `p2s3-pointer-annotation-compat-reverted` — `types_compatible` drops the
   `Pointer` recursion (kills control 2 / defect 01).
9. `p2s3-temp-drop-exclusion-reverted` — `LetStatement` no longer records the
   consumed anonymous owned temp in `consumed_owned_temps` (kills control 3/12;
   defect 02).

Mutation runners execute
`cargo test --offline --test p2_s3_files_os_controls -j 2` in the same build
profile used for the targeted controls (with `CARGO_TARGET_DIR` isolated for
the gate; no concurrent cargo).

## 5. Full chain

Run the whole debug and release test chains after targeted controls and
mutations pass; record target count, passed, failed, ignored from
`test result:` lines. Any failure is recorded and explained; thresholds are
not changed. S1/S2 sensitive tests and the previously recorded
`cli_drop_loss_injection` release failures (hook was debug-only then; fixed
2026-12-27) must be read from `test result:` lines.

## 6. Freeze

After measured results and documentation (`RESULTS_P2_S3_FILES_OS.md`,
`MILESTONE_P2_S3.md`, status/plan/TODO updates), snapshot the tree (excluding
`.git`, `target`, and toolchains) with a `.rs` hash manifest and require
`diff_count=0` against the live tree. No `commit`/`push` without explicit
authorization; no `VERIFY_OK` for the live tree.
