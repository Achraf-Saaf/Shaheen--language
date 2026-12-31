# AO-P2-S4-JSON-PKG-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this closure, before
adding the S4 controls and mutation manifest).
**Slice:** P2 / S4 — in-language unit tests + simple packages (`جيسون.sha` +
`--pkg`), exit gate: a multi-file project builds with one command.
**Date:** 2026-12-23.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance note (measured, not hidden)

The JSON runtime (`shahin_json_*` in `src/qamar/runtime.c`), its builtin
mapping in `src/ast_to_mir.rs` / `src/builtin_registry.rs`, and the local
`--pkg` CLI in `src/main.rs` / `src/package_manager.rs` were already present in
the working tree when this closure slice started (concurrent implementation;
see `docs/compiler/STATUS.md` §S4, where S4 is explicitly listed as an
unclosed implementation claim). This document therefore does **not** claim
preregistration-before-code for the pre-existing implementation. It freezes the
measurement contract, the measured defects, the dedicated controls, and the
mutation plan before touching `src/qamar/runtime.c`, `src/package_manager.rs`,
`src/main.rs`, `tests/p2_s4_json_pkg_controls.rs`, or
`tools/mutations/p2-s4-json-pkg-2026-12-23.json`.

All baseline probes below were read-only measurements against
`target\debug\shahin.exe` (scripts in `%TEMP%`: `s4json_exact.py`,
`s4json_ctl.py`, `s4json_badutf8.py`, `s4pkg_precise.py`, `s4pkg_defects.py`,
`s4import2.py`, `s4route.py`, `s4pkgflags.py`, `s4libinit.py`, `s4base.py`).
Both routes (Legacy default and Arena `--arena`) were measured for every JSON
cell and agreed in the pre-fix baseline.

## 1. Contract (frozen)

### 1.1 JSON (`جيسون.sha` + `shahin_json_*`)

- Bound API (both routes through the same runtime symbols):
  `جيسون_حلل`, `جيسون_نص`, `جيسون_عدد`, `جيسون_عشري`, `جيسون_منطقي`,
  `جيسون_فارغ`, `جيسون_نص_قيمة`/`جيسون_نص_قيمه`, `جيسون_مصفوفة_جديدة`,
  `جيسون_مصفوفة_أضف`, `جيسون_مصفوفة_طول`, `جيسون_مصفوفة_احصل`,
  `جيسون_كائن_جديد`, `جيسون_كائن_أضف`, `جيسون_احصل_نوع`, `جيسون_احصل_عدد`,
  `جيسون_احصل_نص`, `جيسون_احصل_كائن`, `جيسون_كائن_موجود`, `جيسون_حذف`.
- `جيسون_حلل(text)` parses strict RFC 8259 JSON into a heap tree, returning
  `NULL` for `NULL`, empty/whitespace-only input, or any invalid input. It is
  fail-closed:
  - input must be valid UTF-8 (strict: reject overlong sequences, encoded
    surrogates, values above U+10FFFF, and truncated sequences);
  - whitespace is only SP `0x20`, TAB, LF, CR; a trailing non-whitespace byte
    is rejected; trailing commas are rejected;
  - numbers follow the RFC grammar: optional `-`, integer part `0` or
    `[1-9][0-9]*`, optional `.` + at least one digit, optional
    `e`/`E` + optional sign + at least one digit. Leading zeros (`01`, `-01`),
    a leading `+`, `.5`, `1.`, and incomplete exponents are rejected;
  - integer values must fit signed 64-bit (`i64`); overflow is rejected, never
    saturated. Floating values must be finite and in range (`strtod` must
    consume the whole token; `ERANGE` or non-finite is rejected);
  - strings accept only `\" \\ \/ \b \f \n \r \t \uXXXX`; any other escape is
    rejected; unescaped control characters `U+0000..U+001F` are rejected;
  - `\uXXXX` surrogate pairs are combined into one code point; a lone high
    surrogate, a lone low surrogate, or a high surrogate not followed by a low
    surrogate is rejected (never emits invalid UTF-8);
  - `\u0000` is rejected fail-closed because the language `نص` value is
    NUL-terminated and cannot represent an embedded NUL without silent
    truncation (declared boundary, not waived);
  - nesting depth is bounded at 64 (containers deeper than 64 are rejected);
  - duplicate object keys: last value wins, object order is insertion order.
- Tree types keep the existing codes: `0=null, 1=bool, 2=number, 3=string,
  4=array, 5=object`. `جيسون_احصل_نوع(NULL)` returns `0`.
- Accessors: `جيسون_احصل_عدد` returns the integer value only for a NUMBER node
  and `0` for every other node (in particular a BOOL node must not be
  accepted as a number); `جيسون_احصل_نص` returns a heap copy for a STRING node
  and `""` otherwise (or for NULL); `جيسون_احصل_كائن`/`جيسون_كائن_موجود` work
  on objects (`NULL`/`0` for missing or non-object); out-of-range array index
  returns `NULL`, array length of non-array is `0`; `NULL` input never crashes.
- `جيسون_نص(node)` serializes to a heap UTF-8 JSON string with standard
  escapes for quote, backslash, and control characters (`\b \f \n \r \t`,
  other controls as `\u00XX`), finite numbers only (non-finite numbers mark
  serialization failed), and the same depth bound 64; existing failure
  contract is the literal text `"null"` (including `NULL` input or
  serialization failure) — it must never emit `inf`/`nan` or invalid UTF-8.
- `جيسون_حذف(node)` frees the tree; `NULL` is a no-op. Controls call it once
  per owned root and do not manufacture double frees. The leak tracker is not
  armed inside generated executables (same declared boundary as S3).
- `src/stdlib/جيسون.sha` is not part of `STDLIB_FILES` prelude loading; the
  JSON functions are registered as builtins/runtime ABI and work without an
  explicit import. That registration shape is preserved by this slice.

### 1.2 Local packages (`--pkg` CLI + `PackageManager`)

- Project manifest is `shahin.toml` in the current directory; fields per
  `PackageManifest` (`[package] name/version/...`, optional dependencies,
  optional `[shahin.binary] path/name`).
- `--pkg init [name]`:
  - creates `shahin.toml` (name defaults to `shahin_app`, version `0.1.0`)
    and `src/main.sha`;
  - refuses to overwrite an existing `shahin.toml`: exit code 1, existing
    manifest left byte-identical;
  - if `src` must be created and cannot be (e.g. a regular file already
    occupies `src`), fails with exit code 1 and does not leave a new manifest
    reporting false success;
  - preserves an existing `src/main.sha` when it is already present;
  - writes the current working template (`دالة رئيسية() -> عدد`,
    `اطبع_نص("مرحبا من شاهين")`, `رجع 0`). `PackageManager::init` and the CLI
    share this contract/template and both refuse overwrite.
- `--pkg add <name> [version]`: requires a valid manifest (missing/malformed ->
  exit 1); missing `<name>` -> exit 2; default version `0.1.0`; inserts or
  replaces the dependency and rewrites `shahin.toml` preserving other fields.
- `--pkg list`: requires a valid manifest; prints the dependencies sorted as
  `name = "version"`, one per line; empty dependencies prints nothing and
  exits 0; missing/malformed manifest -> exit 1.
- `--pkg info`: requires a valid manifest; prints `الاسم: ...` and
  `الإصدار: ...`; missing/malformed manifest -> exit 1.
- `--pkg build [--arena]`:
  - requires a valid `shahin.toml`; missing or malformed manifest -> exit 1
    with a diagnostic, never falls back to `src/main.sha`;
  - entry is `[shahin.binary].path` resolved relative to the project root when
    present, otherwise `src/main.sha`; missing entry -> exit 1;
  - invokes the same compiler binary on the entry with the project root as
    working directory, so imports resolve relative to the importing source and
    `output.exe` is produced in the project root; exits with the compiler's
    status;
  - default is the Legacy route; `--arena` (after the subcommand) is propagated
    to the child compile, and its Arena markers/route behavior are observable
    in stdout;
  - exit gate: a multi-file project using public (`عام`) imported declarations
    via `استورد` builds and runs with one `shahin --pkg build` command on both
    routes. The measured Legacy/Arena asymmetry for *non-public* imported
    calls (Legacy rejects with E30010, Arena inlines and accepts) remains a
    named boundary below; the gate uses the public module surface.
- `--pkg test [--arena]`:
  - requires a valid `shahin.toml`; missing/malformed manifest -> exit 1;
  - discovers direct `tests/*.sha` files, sorted lexicographically; none ->
    prints the no-tests message and exits 0;
  - compiles+runs each test file through the compiler with the project root as
    working directory; exit status 0 counts pass, any non-zero status
    (compile error, semantic error, or compiled program returning non-zero)
    counts fail; a failed test never consumes the summary as success;
  - prints the per-file mark (`✅`/`❌`) and the summary
    `النتيجة: {passed} ناجح، {failed} فاشل`; exit code 0 iff `failed == 0`,
    otherwise 1;
  - `--arena` propagates to each child compile; default Legacy.
- `--pkg` argument validation: `--pkg` without a subcommand, unknown
  subcommand, unknown option/flag, extra positional arguments for
  `list|info|build|test`, or two route flags for `build|test` -> exit code 2
  with a diagnostic and no filesystem/compile side effects.
- `PackageManager::build` remains a library stub and is not the gate
  authority; the gate authority is the `shahin --pkg build` CLI. This is a
  declared limit in RESULTS (named, not waived).

### 1.3 Named measured boundary carried into S4 (not fixed here)

- Legacy rejects a call to a non-`عام` imported function with
  `E30010` missing ownership signature; Arena inlines the module and accepts
  the call and runs it. This was measured on the baseline with both routes
  (`s4import2.py`) and is pre-existing import/visibility surface behavior. The
  S4 multi-file gate uses public module declarations (`عام`); the asymmetry is
  recorded as a declared limit in RESULTS, not hidden and not counted as an S4
  pass condition.
- `src/stdlib/جيسون.sha` remains outside `STDLIB_FILES` (see §1.1).

## 2. Measured defects (recorded before fix; separate documents)

1. **AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON** — the parser accepts input
   that is not JSON or cannot be represented: `01`/`-01` -> `1`, `1e999` ->
   accepted and stringifies as `inf`, `10000000000000000000000` accepted and
   saturates to `9223372036854775807`, lone `\uD800`/`\uDC00` accepted and
   emits invalid UTF-8 bytes (`ED A0 80` / `ED B0 80`), raw newline/tab in
   strings accepted, `\u0000` accepted and silently truncates (`"a\u0000b"` ->
   length 1, stringify `"a"`), invalid UTF-8 input file bytes `"a\xffb"`
   accepted, and `جيسون_احصل_عدد` returns `1` for a BOOL node. Both routes
   agree on the baseline.
2. **AO-P2-S4-JSON-PKG-DEFECT-02-PKG-INIT-OVERWRITE** — `--pkg init` silently
   overwrites an existing `shahin.toml` (measured: `name = "أصلي"` replaced by
   `"ثاني"`, exit 0), and when `src` is a regular file it prints success and
   exits 0 while creating no `src/main.sha`; `PackageManager::init` also
   writes over an existing manifest and uses a different older template.
3. **AO-P2-S4-JSON-PKG-DEFECT-03-MANIFEST-IGNORED** — `--pkg build` and
   `--pkg test` ignore a malformed `shahin.toml` (`[package\nname = "broken"\n`)
   and succeed; `--pkg build` also succeeds with no manifest at all by
   falling back to `src/main.sha` (measured `BUILT`/`BUILT_NOMANI`).
4. **AO-P2-S4-JSON-PKG-DEFECT-04-ROUTE-FLAG-IGNORED** — `--pkg build --arena`
   and `--pkg test --arena` do not pass `--arena` to the child compiler
   (source inspection of `src/main.rs`; measured child output contains no
   Arena marker even when the user requested Arena).
5. **AO-P2-S4-JSON-PKG-DEFECT-05-TRAILING-ARGS-IGNORED** — trailing unknown
   arguments are accepted: `--pkg init اسم --unknown-flag` exits 0,
   `--pkg list extra` exits 0, `--pkg build extra` exits 0.

All five defect documents are frozen before any edit to the production files.

## 3. Controls (14 planned, both routes, debug + release)

Every runtime control compiles and executes a real program on both routes
(Legacy default and Arena `--arena`) through the production `shahin` binary
and `src/qamar/runtime.c`, asserting identical stdout, clean exit (0), and no
leak-reporter output. Package controls invoke the production `--pkg` CLI in
isolated temporary project directories; build/test route controls pass
`--arena` after the subcommand and assert the Arena route marker is present;
build controls also execute `output.exe` directly.

1. `p2_s4_json_valid_parse_query_stringify_roundtrip_both_routes` — parse a
   valid nested document with Arabic text, surrogate-pair emoji, all standard
   escapes, integers, decimals, exponents, booleans, null, arrays/objects;
   query type codes, strings, numbers, object/array accessors and absence
   cases; assert exact stringify and roundtrip.
2. `p2_s4_json_rejects_grammar_violations_both_routes` — reject leading-zero
   and malformed numbers (`01`, `-01`, `+1`, `.5`, `1.`, `1e`, `1e+`),
   trailing commas, missing separators/colons, bad escapes, bad hex, raw
   newline/tab in strings, empty/whitespace input, trailing data.
3. `p2_s4_json_surrogates_nul_and_invalid_utf8_rejected_both_routes` — reject
   lone high/low surrogates and `a\u0000b`; accept valid surrogate pair and
   roundtrip the emoji; read an invalid-UTF-8 file and reject parsing it.
4. `p2_s4_json_number_range_and_finite_contract_both_routes` — reject i64
   overflow (`9223372036854775808`, `10000000000000000000000`), reject float
   overflow (`1e999`) and underflow range error (`1e-400`); accept i64
   min/max and finite floats; stringify must never emit `inf`/`nan`; verify
   `-0` handling and type/accessor behavior.
5. `p2_s4_json_build_query_and_api_type_contract_both_routes` — construct
   object/arrays with `جيسون_كائن_جديد`/`جيسون_مصفوفة_جديدة`, add/overwrite
   duplicate keys (last wins), append/get/len/bounds, `جيسون_كائن_موجود` with
   null values, `جيسون_احصل_نوع`, `جيسون_احصل_عدد` on NUMBER vs BOOL/String/
   NULL (must be 0 for non-number), `جيسون_احصل_نص` on non-string/NULL, and
   exact stringify of the built tree.
6. `p2_s4_json_depth_bound_64_both_routes` — reject nested arrays/objects
   deeper than 64 and accept depth 64; verify stringify of deep tree respects
   the same bound and fails closed to `"null"` rather than recursing without
   bound.
7. `p2_s4_pkg_init_creates_and_refuses_overwrite_both_routes` — fresh init
   creates manifest and working `src/main.sha`; build on both routes runs the
   template; second init with another name exits 1 and leaves the manifest
   byte-identical; init when `src` is a regular file exits 1 without a
   manifest; existing `src/main.sha` is preserved.
8. `p2_s4_pkg_add_list_info_contract_and_errors_both_routes` — init then add
   with explicit version, add duplicate/update, add default version, list
   sorted output, info name/version, add missing name exit 2, missing/
   malformed manifest errors for add/list/info, and manifest fields preserved.
9. `p2_s4_pkg_build_multifile_project_one_command_both_routes` — gate
   control: project with `src/main.sha` importing two public modules
   (`helpers.sha`, `mathx.sha`, Arabic/UTF-8 identifiers and multiple files);
   `--pkg build` (Legacy) and `--pkg build --arena` each exit 0, emit expected
   stdout, contain the Arena marker for the Arena run, produce runnable
   `output.exe` with expected output on direct execution.
10. `p2_s4_pkg_build_manifest_and_binary_entry_contract_both_routes` —
    missing manifest -> exit 1; malformed manifest -> exit 1 with no build;
    custom `[shahin.binary].path` entry builds and runs on both routes;
    missing entry path -> exit 1; manifest parse failure does not fall back.
11. `p2_s4_pkg_test_in_language_unit_tests_pass_fail_both_routes` — two
    passing in-language unit test files (assertions returning 0) and one
    failing test file (returns non-zero): `--pkg test` and
    `--pkg test --arena` exit 1, report `2 ناجح، 1 فاشل`, print per-file
    markers; removing the failing file gives exit 0 and `2 ناجح، 0 فاشل`;
    Arena run shows the Arena marker.
12. `p2_s4_pkg_test_import_compile_error_and_no_tests_both_routes` — test
    importing a public helper from `../src/helpers` passes; a syntax-error
    test counts as failed and exits 1; no `tests` directory prints the
    no-tests message and exits 0; missing manifest exits 1.
13. `p2_s4_pkg_cli_rejects_unknown_flags_and_subcommands_both_routes` —
    `--pkg` without subcommand, unknown subcommand, `--pkg init name --bad`,
    `--pkg add name ver --bad`, `--pkg list extra`, `--pkg info extra`,
    `--pkg build extra`, `--pkg test extra`, `--pkg build --legacy --arena`
    all exit 2 with no side effects; valid `--pkg build`/`--pkg test` route
    flags remain accepted.
14. `p2_s4_pkg_library_init_contract_both_routes` — call
    `shahin::package_manager::PackageManager::init` on a fresh directory,
    verify `shahin.toml` + current template `src/main.sha`, compile/run the
    generated source on both routes with expected output; repeat init on the
    same directory returns an error and leaves the manifest unchanged.

## 4. Mutation plan (frozen, ≥3)

Catalog: `tools/mutations/p2-s4-json-pkg-2026-12-23.json` — each mutation has
an exact anchor (`occurrences` 1) and named killer control(s); each mutation
must be killed by at least one registered S4 control and restored
byte-identically (SHA-256 before == after). Planned mutations (at least):

1. `p2s4-json-leading-zero-accepted` — remove the leading-zero rejection in
   the JSON number parser (kills control 2).
2. `p2s4-json-raw-control-accepted` — remove the unescaped control-character
   rejection in JSON strings (kills control 2).
3. `p2s4-json-lone-surrogate-accepted` — restore accepting a lone surrogate
   and emitting raw UTF-8 bytes (kills control 3).
4. `p2s4-json-nul-escape-accepted` — allow `\u0000` instead of rejecting it
   (kills control 3).
5. `p2s4-json-number-overflow-saturates` — drop the integer range/non-finite
   rejection so overflow saturates or `inf` serializes (kills control 4).
6. `p2s4-json-get-number-bool` — restore accepting BOOL in
   `shahin_json_get_number` (kills control 5).
7. `p2s4-pkg-init-overwrites-existing` — remove the existing-manifest refusal
   in `PackageManager::init` / CLI init (kills controls 7 and 14).
8. `p2s4-pkg-build-ignores-manifest` — make `--pkg build` tolerate a missing/
   malformed manifest and fall back to `src/main.sha` (kills control 10).
9. `p2s4-pkg-route-arena-not-propagated` — stop passing `--arena` to the child
   compilation for build/test (kills controls 9 and 11).
10. `p2s4-pkg-test-exit-ignores-failures` — make `--pkg test` exit 0 even
    when a test failed (kills control 11).

Mutation runners execute
`cargo test --offline --test p2_s4_json_pkg_controls -j 2` in the same build
profile used for the targeted controls (no concurrent cargo).

## 5. Full chain

Run the whole debug and release test chains after targeted controls and
mutations pass; record target count, passed, failed, ignored from
`test result:` lines. Any failure is recorded and explained; thresholds are
not changed. S1/S2/S3 sensitive tests and the previously recorded
`cli_drop_loss_injection` release failures (hook was debug-only then; fixed
2026-12-27) must be read from `test result:` lines.

## 6. Freeze

After measured results and documentation (`RESULTS_P2_S4_JSON_PKG.md`,
`MILESTONE_P2_S4.md`, status/plan/TODO updates), snapshot the tree (excluding
`.git`, `target`, and toolchains) with a `.rs` hash manifest and require
`diff_count=0` against the live tree. No `commit`/`push` without explicit
authorization; no `VERIFY_OK` for the live tree.
