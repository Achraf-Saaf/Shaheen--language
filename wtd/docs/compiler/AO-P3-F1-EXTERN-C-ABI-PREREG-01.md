# AO-P3-F1-EXTERN-C-ABI-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this slice, before
adding the F1 controls and mutation manifest).
**Slice:** P3 / F1 — complete `خارجي` contract (ownership signature per
function, stable ABI, symbol sanitization) and binding a real C library
(SQLite) with measured execution.
**Date:** 2026-12-24.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements against the existing
`target\debug\shahin.exe` (and small C/toolchain probes in `%TEMP%`) before any
production-code change for this slice. Both routes (Legacy default and Arena
`--arena`) were measured for every cell and agreed in the pre-fix baseline.

### Baseline defects (pre-fix)

- **G1 — no `declare` for any used `خارجي`:** a program declaring ordinary
  `خارجي دالة جمع_خارجي(أ: عدد, ب: عدد) -> عدد` and calling it inside
  `غير_آمن` is lowered on both routes to
  `call i64 @w_x62cx645x639_x62ex627x631x62cx64a(i64 2, i64 3)` with neither a
  `define` nor a `declare` in the module. `llc` fails with
  `error: use of undefined value '@w_x...'` (exit 1). `[تحذير ربط]` reports
  `لا define ولا declare في الوحدة`.
- **G2 — no explicit C-symbol binding / no sanitizer escape:** `خارجي` always
  goes through `get_c_runtime_name`/`NameSanitizer`, which prefixes `w_`
  (`sqlite3_open` would become `w_sqlite3_open`), and there is no syntax to
  name a real C symbol (`sqlite3_open`, `sqlite3_exec`, `sqlite3_close`,
  `sqlite3_libversion`, ...) verbatim. The parser rejects
  `خارجي "sqlite3_open" دالة ...` on both routes with `[E10001]` at the string
  token (exit 1).
- **G3 — no link-time library arguments:** `src/qamar/compile.rs::compile_to_exe`
  uses a fixed link line (`-static -Wl,--whole-archive ... -lgcc -lmsvcrt
  -lkernel32 -luser32 -lshell32 -lws2_32`). There is no CLI option to pass a C
  library/import library or library search directory: `--link-lib` and
  `--link-dir` are both rejected as `unknown option` (exit 2). The inbox
  `C:\Windows\System32\winsqlite3.dll` exists and exports `sqlite3_open`,
  `sqlite3_close`, `sqlite3_exec`, `sqlite3_libversion`,
  `sqlite3_libversion_number`; `w64devkit` provides `gendef.exe`/`dlltool.exe`
  and an import library generated in `%TEMP%` links and runs a C probe printing
  `3053004:3.53.4`.
- **G4 — `عدد32`/Int32 return lowering emits malformed LLVM IR on both routes:**
  a program with `دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 { رجع أ + ب }`
  calling `جمع32` fails `llc` with
  `output.exe.ll:128:18: error: expected value token` at
  `%8 = trunc i64 %%7 to i32`. The format strings in
  `src/mir_to_ir.rs` (`%{}` followed by `actual_load_reg`, which already
  starts with `%`) produce `%%N` at the two return-cast sites. The same `%%`
  pattern is not present in the other measured casts (`zext i32 %12 to i64` is
  well-formed).
- **Measured-sound baseline cells:** `غير_آمن` is mandatory to call a declared
  `خارجي` and raw pointer helpers (`مؤشر_عين`, `مؤشر_احصل`, `ذاكرة_احصل`,
  `ذاكرة_أرجع`) on both routes; `ذاكرة_احصل(8)` + `مؤشر_عين(خ, 42)` +
  `مؤشر_احصل(خ)` works (the only measured failure of that probe program was
  the G4 `%%N` malformed return cast). `NameSanitizer`/`get_c_runtime_name`
  map ordinary extern names to runtime symbols (`طول_نص`→`shahin_strlen` etc.)
  and are used by the stdlib prelude.

## 1. Contract (frozen)

### 1.1 C-bound extern syntax and naming

Supported declaration form (backward compatible; unchanged forms remain valid):

```text
خارجي "<C symbol>" دالة <شاهين_اسم>(<param>: <type>, ...) [-> <return type>]
خارجي "<C symbol>" <شاهين_اسم>(...) [-> <return type>]
```

- The optional string literal immediately after `خارجي` (before optional `دالة`)
  binds the Shahin function name to the **exact C symbol** emitted in LLVM IR
  and linked by the toolchain. The symbol is **not** passed through
  `NameSanitizer`/`get_c_runtime_name` and is not `w_`-prefixed.
- A C symbol must be a non-empty ASCII C identifier:
  `[A-Za-z_][A-Za-z0-9_]*`. Empty strings, leading digits, dashes, dots,
  spaces, path separators, newlines, non-ASCII characters, or any other text
  fail at parse time on both routes (non-zero exit, diagnostic, no executable).
- The Shahin function name, parameters, optional `دالة`, return annotation, and
  omissions follow the existing `خارجي` grammar. An omitted return annotation
  means `فراغ` (void), matching existing extern registration.
- `خارجي` without the string literal retains the existing behavior exactly:
  existing runtime mapping/`NameSanitizer`, existing stdlib prelude and
  `stdlib_authority` parsing are not changed or restricted.
- C-bound externs are still `UnsafeFunction` at the call boundary: calling one
  outside `غير_آمن` is rejected on both routes; calling inside `غير_آمن` is
  accepted.

### 1.2 Closed C ABI type set (fail-closed)

Only the following scalar types are accepted in a C-bound declaration, on both
Legacy and Arena, with one identical meaning:

| Shahin annotation spellings | C ABI type | LLVM IR type |
|---|---|---|
| `عدد`, `عدد64`, `i64` | `int64_t` | `i64` |
| `عدد32`, `i32` | `int32_t` | `i32` |
| `عشري`, `عشري64`, `f64` | `double` | `double` |
| `نص`, `مؤشر` | pointer (`char*`/`void*`) | `i8*` |
| omitted return, `فراغ`, `فارغ`, `void` | `void` (return only) | `void` |

- Any other annotation in a C-bound parameter or return position is rejected
  fail-closed on both routes (semantic error, non-zero exit, no executable):
  in particular `منطقي`/`bool`, `حرف`/`char`, `بايت`/`u8`, `عشري32`/`f32`,
  arrays/collections, structs/aggregates, references `&T`, generics, unknown
  type names, function/callback types, and variadics. There is no silent
  fallback to `i64` or `i8*` for an unsupported annotation. Ordinary
  (non-C-bound) `خارجي` declarations keep their previous type validation.
- Arity and parameter types of C-bound externs are checked by the existing
  semantic `UnsafeFunction` signature on both routes; wrong arity/type is
  rejected before code generation.
- At a C-bound call site the backend emits the declared ABI types (not merely
  the destination local's slot type) and inserts explicit lossless LLVM casts
  where the operand type and declared ABI type differ for supported integer
  widths (`i32`↔`i64`) or float width (if reachable); unsupported
  pointer↔integer or aggregate coercions fail closed rather than emitting a
  mismatched call. The call result is converted from the declared C return
  type to the destination slot type by explicit legal LLVM casts (`trunc`,
  `zext`, etc.), never by `bitcast` between integer widths.
- `declare <ret> @<C symbol>(<param types>)` is emitted in the module for each
  C-bound extern referenced in the program, even if no `define` exists.
  Duplicate identical declarations are deduplicated; a conflicting declaration
  or definition of the same C symbol fails closed at IR generation. The
  undefined-reference scan must not emit a false `[تحذير ربط]` for a declared
  C-bound symbol.
- The return-type map and void detection for codegen are keyed by the exact C
  symbol on both routes (so a void C function produces `call void` and never a
  named void call, and non-void calls use the declared C return ABI type).

### 1.3 LLVM IR and ABI stability

- `declare` and call signatures for C-bound symbols use the exact types from
  the closed table above, platform default C calling convention (Microsoft x64
  on this Windows host via MinGW GCC/clang-compatible LLVM IR, SysV on Linux),
  and `i8*` for `نص`/`مؤشر`. No hidden sret/boxing/ownership wrappers are
  inserted for C-bound scalar/pointer calls.
- Argument preparation passes the Shahin value with its C ABI type; for
  string literals and `نص`/`مؤشر` values the pointer points to the same UTF-8
  bytes/NUL-terminated buffer. The C function's memory is not copied.
- G4 fix: `عدد32`/`Int32` return casts in `src/mir_to_ir.rs` emit valid LLVM
  (`trunc i64 %N to i32` / `zext i32 %N to i64`), never `%%N`; generated IR
  for the G4 probe compiles, links and returns the correct value on both
  routes.
- `خارجي` ownership signatures continue to be registered before body analysis
  on both routes (new C-bound declarations included); parameters are borrowed
  at the C boundary per existing extern ownership rules, `نص`/`مؤشر` arguments
  are not moved/freed by the call, and pointer results typed `مؤشر` are
  non-owning raw pointers.

### 1.4 CLI link options and toolchain

- New repeatable compile options (accepted by the normal compile driver and by
  `--pkg build|test` after the subcommand, propagated to the child compile):
  - `--link-lib <NAME|PATH>`: if the value is a bare library name matching a
    safe identifier pattern (no whitespace/leading `-`; e.g. `winsqlite3`),
    passed to the linker as `-l<NAME>`; if it contains a path separator or ends
    in `.a`/`.lib`/`.o`/`.dll`/`.def`, passed as an explicit file path
    (resolved absolute against the compile cwd). Values beginning with `-`,
    empty values, or missing values are rejected at CLI validation with exit
    code 2 and no compiler side effects/artifacts.
  - `--link-dir <DIR>`: passed to the linker as a library search directory
    (resolved absolute); empty or `-`-prefixed values are rejected with exit
    code 2.
- Multiple `--link-lib`/`--link-dir` options are accepted in order. User link
  inputs are placed on the MinGW GCC link line with the object/runtime inputs
  and after compiler runtime libraries; `-static` and the existing runtime
  libraries remain. A path argument is not re-interpreted as a flag.
- `--pkg build`/`--pkg test` route flags and link options pass to the child
  compiler in the same invocation; rejected option tails exit 2 before any
  child process or filesystem effect. Other unknown options remain exit 2 as
  established by S4.
- Linking a C-bound program without the library that defines its C symbols
  fails at the linker (non-zero exit, no runnable `output.exe`), fail-closed.
- The compiler does not auto-discover libraries or parse C headers. Import
  libraries for Windows DLLs are supplied by the user/toolchain (the SQLite
  control generates one from `winsqlite3.dll` with `gendef`/`dlltool` in a temp
  directory; the compiler itself remains independent of SQLite).

### 1.5 Real SQLite exit gate

The exit gate for F1 is measured on both routes (debug and release): a Shahin
program binds real `winsqlite3.dll` symbols via C-bound `خارجي` declarations,
compiles and links with `--link-dir <import-lib-dir> --link-lib winsqlite3`,
executes, and prints proof of real SQLite operation:

- `sqlite3_libversion_number()` returns a non-zero version number
  (e.g. `3053004`) and/or the `sqlite3_libversion()` pointer is non-null;
- `sqlite3_open(":memory:", &db_slot)` returns `0` (`SQLITE_OK`) and stores a
  non-null database pointer;
- `sqlite3_exec`/prepare-step-finalize executes real SQL on the in-memory
  database (e.g. create/insert `42` and read `42` back through
  `sqlite3_prepare_v2`/`sqlite3_step`/`sqlite3_column_int`/`sqlite3_finalize`);
- `sqlite3_close` returns `0` and all handles are freed/finalized once;
- output contains the exact measured result lines and no
  `MEMORY LEAK DETECTED`.

## 2. Planned controls (frozen, ≥10; Legacy + Arena; debug + release)

The dedicated control file will be `tests/p3_f1_extern_c_abi_controls.rs`.
Every control runs its program on both routes (default Legacy and `--arena`)
and in both debug and release when the test target is run in those profiles.
For compile-and-run controls the test invokes the built `shahin` binary in a
unique temp directory, checks exit status/stdout/stderr, executes the produced
`output.exe`, and checks no leak detector line. Link libraries used by tests
are generated in the temp directory from C sources or from the inbox SQLite DLL
using the configured MinGW toolchain; no binaries are added to the repository.

1. `p3_f1_c_abi_scalar_pointer_names_both_routes` — compile a local static C
   library covering `i64`, `i32`, `double`, `char*`/`void*`, and `void` C
   functions (including an uppercase/digit/underscore C symbol); a Shahin
   program declares them with C-bound `خارجي`, calls them inside `غير_آمن`,
   prints all results, links with `--link-dir` + `--link-lib`; assert exact
   stdout on both routes, exit 0, exact `declare` lines with verbatim C
   symbols (no `w_`), no false `[تحذير ربط]`, and correct return/argument
   values.
2. `p3_f1_sqlite_real_library_e2e_both_routes` — generate a `winsqlite3`
   import library from the system DLL in temp; compile a Shahin program that
   opens `:memory:`, creates/inserts/selects `42`, checks
   `sqlite3_libversion_number`/version pointer, closes/finalizes; link with
   `--link-lib winsqlite3 --link-dir <dir>`; assert exit 0, exact proof output
   on both routes, and no leak line. (On non-Windows hosts the same control
   builds an external C shared/static library exporting the same ABI contract;
   real SQLite on Windows is the measured exit gate.)
3. `p3_f1_unsupported_c_types_rejected_both_routes` — table of C-bound
   declarations with unsupported annotations (bool/char/byte/f32/array/struct/
   reference/generic/unknown/aggregate return and parameter variants) each
   fails on both routes with non-zero exit, diagnostic mentioning the C ABI
   rejection, and no `output.exe` produced.
4. `p3_f1_invalid_c_symbol_and_syntax_rejected_both_routes` — table of invalid
   C symbol literals (empty, leading digit, dash, dot, space, slash, newline,
   non-ASCII) each fails to parse/compile on both routes with non-zero exit and
   no `output.exe`; a valid C identifier with `_`/uppercase/digits is accepted.
5. `p3_f1_unsafe_and_call_type_contract_both_routes` — a C-bound extern called
   outside `غير_آمن` is rejected on both routes with the unsafe-boundary
   diagnostic; wrong arity and wrong parameter type are rejected on both
   routes; the same call inside `غير_آمن` with correct arguments compiles and
   runs.
6. `p3_f1_i32_return_and_arg_abi_casts_both_routes` — the G4 probe:
   a Shahin `دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 { رجع أ + ب }` compiles
   and prints `5` on both routes, generated IR contains no `%%`; additionally a
   C `int32_t` function is called with Shahin `عدد32` and literal/coerced
   values and the result is compared/printed correctly, with valid `trunc`/
   `zext` IR.
7. `p3_f1_missing_c_symbol_fails_at_link_both_routes` — a C-bound declaration
   whose symbol is absent from the linked libraries (and a valid library case
   without `--link-lib`) fails at link on both routes with non-zero exit and no
   runnable `output.exe`; no false acceptance.
8. `p3_f1_link_cli_options_and_rejection_both_routes` — `--link-lib`/
   `--link-dir` missing values, values starting with `-` (including
   `-Wl,...` injection attempts), empty values, and unknown options exit 2
   before any artifact; valid repeated link options are accepted.
9. `p3_f1_link_lib_explicit_path_and_link_dir_forms_both_routes` — the same C
   library links successfully via `--link-dir <dir> --link-lib <name>` and via
   an explicit `--link-lib <path-to-.a>` (relative and absolute paths resolved
   from the compile cwd) on both routes.
10. `p3_f1_pkg_build_test_propagate_link_options_both_routes` — a temp package
    with `shahin.toml`, `src/main.sha`, and `tests/` calls a C-bound symbol;
    `--pkg build --link-dir ... --link-lib ...` succeeds on Legacy and with
    `--arena` (Arena marker present), and `--pkg test --link-dir ... --link-lib
    ...` runs the test and exits 0 with the summary; rejected link options
    exit 2 with no build output.
11. `p3_f1_ordinary_extern_and_stdlib_unaffected_both_routes` — an ordinary
    (non-C-bound) `خارجي` declaration mapped to an existing runtime symbol
    (e.g. `طول_نص`→`shahin_strlen`) and stdlib-prelude operations still
    compile and run on both routes using the legacy mapping; no C-bound
    behavior changes them.
12. `p3_f1_pointer_ownership_no_leak_both_routes` — C functions read/write an
    8-byte slot through a passed pointer; Shahin allocates with `ذاكرة_احصل`,
    passes it as `مؤشر`, reads/writes via C and `مؤشر_احصل`/`مؤشر_عين`, frees
    once with `ذاكرة_أرجع`, and closes/finalizes any C handles once; assert
    correct values, exit 0, no `MEMORY LEAK DETECTED`, and no ownership error
    on both routes.

## 3. Planned mutation gate (frozen, ≥3; all killed + byte-identical restore)

Catalog will be added under `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json`;
each mutation is one exact `find`→`replace` pair in one production file,
killed by named F1 controls, and restored byte-identically (SHA-256 before ==
after). Planned mutations:

1. `p3f1-parser-drops-c-symbol` — parser accepts the string but does not
   attach `c_symbol` to `ExternStatement`; kills control 1/2 (symbols fall
   back to `w_...`/undefined).
2. `p3f1-legacy-call-name-not-mapped` — Legacy lowering ignores the C-bound
   symbol map and uses `get_c_runtime_name`; kills control 1/2 on Legacy.
3. `p3f1-arena-call-name-not-mapped` — Arena lowering ignores the C-bound
   symbol map; kills control 1/2 on Arena.
4. `p3f1-no-declare-emitted` — IR generator does not emit `declare` lines for
   C-bound externs; kills control 1/2 (`llc` undefined-value error).
5. `p3f1-unsupported-c-type-accepted` — C ABI validation accepts an
   unsupported annotation (e.g. `منطقي`/`بايت`) instead of rejecting it; kills
   control 3.
6. `p3f1-link-libs-dropped` — compile driver ignores/appends no user
   `--link-lib`/`--link-dir` arguments to the linker; kills controls 1/2/9.
7. `p3f1-i32-return-double-percent` — restores the extra `%` in the `i64→i32`
   return cast format; kills control 6 (`llc` malformed IR).
8. `p3f1-pkg-link-options-dropped` — `--pkg build|test` does not propagate
   link options to the child compile; kills control 10.
9. `p3f1-invalid-symbol-accepted` — C symbol validator accepts invalid
   characters; kills control 4.

## 4. Full-chain and closure rules

- After the F1 controls pass in debug and release and the mutation gate is
  killed/restored, run the complete debug and release test chains with no
  concurrent cargo; judge from `test result:` lines and record counts,
  failures, and ignored tests exactly. Sensitive tests listed in the S4
  closure (`ao_g2_diag_diff_10_rows`, `m5_diagnostic_surface_baseline`,
  `stdlib_unsupported_boundary`, `stdlib_authority_axis`,
  `ownership_signature_axis`, `e10_collection_contracts`,
  `p2_s1_collections_controls`, `p2_s2_text_controls`,
  `p2_s3_files_os_controls`, `p2_s4_json_pkg_controls`) must remain green.
- Closure documents: `docs/compiler/RESULTS_P3_F1_EXTERN_C_ABI.md` and
  `MILESTONE_P3_F1.md`, status/plan/TODO updates, then snapshot the tree
  (`live14`) requiring `diff_count=0` over `.rs` files, and commit/push the
  slice update under the user's authorization.
- No threshold is relaxed for any failure; a measured gap is either fixed or
  recorded as a declared boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **Closed ABI surface:** only `i64`, `i32`, `double`, `i8*` (`نص`/`مؤشر`),
  and `void` return are supported for C-bound externs. No `f32`, bool, char,
  byte, structs/aggregates by value, arrays, references, generics, variadics,
  callbacks/function pointers, or non-default calling convention. Unsupported
  forms are rejected fail-closed, not silently coerced.
- **No schema/header/autolinking:** the compiler does not parse C headers,
  discover libraries, or auto-link `shahin.toml` dependencies; the user
  supplies the exact symbol string and `--link-lib`/`--link-dir` (including
  Windows import libraries, which the test builds using `gendef`/`dlltool`).
- **Memory ownership at the C boundary remains explicit programmer
  responsibility:** `مؤشر` values are non-owning raw pointers (never freed by
  Shahin); C-allocated objects must be released by their C APIs
  (`sqlite3_finalize`/`sqlite3_close` in tests); a C function declared as
  returning `نص` must return memory compatible with the runtime's string
  ownership/free convention, otherwise it is outside the contract. No
  automatic finalizer or GC is added.
- **Ordinary `خارجي`:** non-C-bound declarations keep the existing lowering/
  runtime mapping; G1 is fixed for C-bound declarations by emitting `declare`;
  legacy ordinary externs still rely on the pre-existing runtime/builtin
  symbol set. This slice does not add C-symbol syntax to the stdlib prelude or
  change `stdlib_authority` parsing.
- **SQLite measurement platform:** real `winsqlite3.dll` is used on the
  Windows measurement host; the control's non-Windows fallback uses an
  external C library with the same ABI contract, and no SQLite/network
  dependency is added to the compiler or build system.
- **`--pkg` option position:** route/link options are passed after `--pkg
  build|test` (as with S4's `--arena`); CLI options reject `-`-prefixed
  values to prevent linker flag injection. `--link-lib` bare names use GCC's
  `-l<name>` lookup; explicit paths are passed as files.
- **Sensitive existing behavior:** stdlib/ownership/collections/JSON-S4
  controls and prelude externs are unchanged; the existing
  `cli_drop_loss_injection` release failures from S4 (hook debug-only then; if
  still present) are recorded as before and not waived. The hook was made
  release-safe on 2026-12-27, so both tests now pass in release.
- **Security status:** `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`
  remains; this slice is P3/F1 only, not P3/P5 closure.
