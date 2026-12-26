# AO-P3-F4-PYTHON-CDYLIB-INTEROP-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before adding the F4 Python controls and mutation
manifest; no production code change is planned for this slice).
**Slice:** P3 / F4 (deferred second half) — Python interop through the existing
C ABI (`خارجي` + `--link-dir`/`--link-lib`) using a small C-ABI shim DLL
that embeds the installed Python runtime. This slice does **not** claim
P3/P5 closure; the Rust cdylib half (`AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01`)
is already measured.
**Date:** 2026-12-26.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

Baseline probes were read-only measurements against the existing committed
`target/debug/shahin.exe` plus a small C shim (`pyshim.dll` + `libpyshim.a`)
built in a temp directory with the bundled MinGW `gcc` and the installed
Python 3.15 headers/import library, before adding any F4 Python control or
mutation manifest. Both routes (Legacy default and Arena `--arena`) were
measured and agreed in the pre-change baseline.

### Baseline findings (pre-change, measured)

- **B1 — verified call already works on both routes:** a Shahin program
  declaring `خارجي "py_init" ...`, `خارجي "py_add" ...`,
  `خارجي "py_shutdown" ...`, calling them inside `غير_آمن`, compiling with
  `--link-dir <shim-dir> --link-lib pyshim`, and running prints `7` with
  exit 0 on both Legacy and `--arena`. The existing F1 pipeline lowers,
  declares, links and calls the shim's C-ABI exports; no compiler change is
  required.
- **B2 — ownership boundary is the programmer's responsibility (unchanged):**
  `خارجي` calls are `UnsafeFunction`; `نص`/`مؤشر` arguments are non-owning raw
  pointers and are not moved/freed by the call; a foreign function returning
  `نص`/`مؤشر` returns memory with no automatic finalizer or GC on the Shahin
  side (F1 §5 boundary). Rust-allocated/Python-shim memory must be released
  through a declared matching free function.
- **B3 — Python embedding toolchain availability (measured):** Python
  `3.15.2` is installed at `C:\Users\chouc\AppData\Local\Python\pythoncore-3.15-64`
  with `Include\Python.h`, `libs\python315.lib`, `python3.dll`, and
  `python315.dll`. The bundled `w64devkit` `gcc 16.2.0` builds a C shim DLL
  with `-shared -I<include> -L<libs> -lpython315
  -Wl,--out-implib,lib<name>.a` (exit 0); the shim embeds Python with
  `Py_Initialize`/`PyRun_String`/`Py_FinalizeEx` and exports C symbols with
  `__declspec(dllexport)`. Shahin links the generated MinGW import library
  via `--link-lib`/`--link-dir` exactly as in F1/F4-Rust.
- **B4 — no Python-specific compiler support exists:** there is no Python
  header parsing, no Python invocation by the compiler, no binding generator,
  and no ownership automation across the boundary. The compiler treats the
  Python-embedding shim exactly as any other C library (F1 contract applies
  verbatim).
- **B5 — runtime DLL path requirement (measured):** `python315.dll` must be
  reachable at run time (on `PATH` or next to the executable). Without the
  Python base directory on `PATH`, the produced executable fails to start
  with `0xc0000135` (DLL not found), and the compiler's post-link run reports
  that failure. With the Python base directory on `PATH` at compile time and
  run time, compile and run exit 0.
- **B6 — leak tracker baseline:** the runtime's built-in allocation tracker
  (`MEMORY LEAK DETECTED`) remains the leak evidence source (Dr. Memory
  crashed on this Windows build in earlier slices). Shim/Python allocations
  are outside the Shahin tracker; ownership controls assert exact-once
  release by the declared free function, clean exit, and absence of
  `MEMORY LEAK DETECTED`.

## 1. Contract (frozen)

### 1.1 Scope and non-scope

- **In scope:** embedding the installed Python runtime behind a small C-ABI
  shim DLL, and calling that shim from Shahin via the existing
  `خارجي "<C symbol>" ...` syntax and `--link-lib`/`--link-dir`, on both
  routes, in both debug and release, including scalar, pointer, and string
  arguments/results, with measured ownership truth (no leak, no
  use-after-free, no double-free) for the shapes listed in §2.
- **Out of scope (deferred/not claimed):** any compiler-side Python
  integration (no `python.exe` invocation, no `Python.h` parsing, no binding
  generator), any new ABI wrapper or calling convention, any ownership
  automation across the boundary, Python calling Shahin callbacks, and any
  multi-interpreter/threading claims. Python and the shim are built/placed by
  the user; the compiler only links the resulting DLL through its import
  library.
- **No production code change:** this slice measures the existing F1 pipeline
  with Python-shaped controls. If a real defect appears, it is recorded
  before any fix; none is planned.

### 1.2 ABI and ownership rules (unchanged from F1, restated for F4 Python)

- The closed C ABI type set from F1 §1.2 applies verbatim: `عدد`/`عدد64`
  (`i64`), `عدد32` (`i32`), `عشري`/`عشري64` (`double`), `نص`/`مؤشر`
  (`i8*`), and `void` return. Shim exports use `extern "C"`-equivalent C ABI
  with matching types; any other Shahin type is rejected fail-closed.
- Shim functions are called with platform default C calling convention (MS
  x64 on this host). No sret/boxing/ownership wrappers are inserted.
- `نص`/`مؤشر` arguments are non-owning raw pointers: Shahin does not move or
  free them at the call; the shim must not free Shahin-owned memory.
- A shim function returning `نص`/`مؤشر` returns a raw pointer; if it points to
  foreign-allocated memory, the Shahin side must release it through the
  matching free routine declared as another `خارجي`, or it is a leak. Shahin
  never frees foreign memory automatically.
- `غير_آمن` is mandatory to call a shim-exported extern on both routes; the
  unsafe boundary diagnostic applies identically.

### 1.3 Ownership transfer shapes (measured, explicit)

Only the following ownership shapes are claimed; each is verified by a named
control in §2:

- **O1 — borrowed view (no transfer):** Shahin owns an array/string/pointer;
  the shim reads/writes through the passed pointer for the duration of the
  call; Shahin frees exactly once after the call. No leak, no UAF.
- **O2 — shim-allocated result, Shahin-released:** the shim allocates with C
  `malloc` (for example a boxed `i64` or a UTF-8 string) and returns the
  pointer; Shahin receives it as `مؤشر` and releases it exactly once through a
  declared shim free function. No leak, no double-free.
- **O3 — Shahin-allocated, shim-written, Shahin-freed:** Shahin allocates
  with `ذاكرة_احصل`, the shim writes the slot, Shahin reads with
  `مؤشر_احصل` and frees with `ذاكرة_أرجع` once. No leak.
- **O4 — scalar round-trip:** the shim returns a Python-computed scalar; no
  ownership is involved; exact value.

No other transfer shape (shim taking ownership of a Shahin array, the shim
storing a Shahin pointer, or Shahin freeing shim memory without a matching
free) is claimed.

### 1.4 Linking and toolchain (unchanged from F1 §1.4)

- Python 3.15.2 and the bundled `w64devkit` `gcc 16.2.0` are required on PATH
  for the test harness. Each control writes its shim `.c` source in a unique
  temp directory, builds `pyshim.dll` and `libpyshim.a` there, and passes
  `--link-dir <dir> --link-lib pyshim` to the production `shahin` binary.
- The shim DLL must be present next to `output.exe` at run time, and
  `python315.dll` must be on `PATH` at compile (post-link run) and run time.
  The compiler does not bundle or auto-discover either DLL.
- Missing symbol / missing library fails at link, fail-closed (F1 behavior).
- No shim sources, DLLs, import libraries, or Python scripts are added to the
  repository; they live only in test temp directories.

## 2. Planned controls (frozen, 13; Legacy + Arena; debug + release)

The dedicated control file will be `tests/p3_f4_python_cdylib_controls.rs`.
Every control runs its program on both routes (default Legacy and `--arena`)
and in both debug and release when the test target is run in those profiles.
For compile-and-run controls the test invokes the built `shahin` binary in a
unique temp directory, checks exit status/stdout/stderr, executes the produced
`output.exe` with the Python base directory on `PATH`, and checks no
`MEMORY LEAK DETECTED` line. Python paths are discovered with a small
`python -c` probe using `sysconfig`/`sys.base_prefix`.

1. `p3_f4_python_scalar_roundtrip_both_routes` — shim exports `py_init`,
   `py_shutdown`, `py_add(i64,i64)->i64`, `py_mul(i64,i64)->i64`,
   `py_sub_i32(i32,i32)->i32`, `py_scale_f64(f64,f64)->f64` (computed in
   Python); Shahin declares them C-bound, calls them inside `غير_آمن`,
   prints init state and all four results; assert exit 0, expected values
   (`1`,`1`,`7`,`14`,`1`,`6.0`-formatted), exact `declare` lines with
   verbatim symbols (`declare i64 @py_add(i64, i64)`), no `w_py_add`, no
   false `[تحذير ربط]`, no leak line, on both routes.
2. `p3_f4_python_borrowed_read_both_routes` — Shahin allocates an 8-byte slot
   with `ذاكرة_احصل`, writes 42 with `مؤشر_عين`, passes the pointer
   (`مؤشر`) to shim `py_read_double(ptr)` which evaluates the value in Python
   and returns `2*value`; assert `84`, exit 0, no leak, on both routes (O1).
3. `p3_f4_python_array_write_both_routes` — Shahin allocates 32 bytes
   (4×`i64`); shim `py_fill_array(ptr,len,base)` writes Python-computed
   values `[10,20,30,40]` through the borrowed pointer; Shahin reads slot 0
   with `مؤشر_احصل` (10) and shim `py_sum_array(ptr,len)` returns 100; assert
   exact output, exit 0, no leak, on both routes (O1).
4. `p3_f4_python_string_read_both_routes` — Shahin passes a `نص` literal to
   shim `py_str_len(ptr)` and `py_first_codepoint(ptr)`, which build Python
   Unicode objects and read length/first codepoint (no copy, no free); assert
   `5` and `104`, exit 0, no leak, on both routes (O1).
5. `p3_f4_python_allocated_result_owned_both_routes` — shim
   `py_make_box(val)->ptr` allocates an 8-byte slot with `malloc`, stores
   `val`, and returns it; Shahin receives `مؤشر`, reads the value with
   `مؤشر_احصل`, then releases exactly once via declared shim
   `py_free_box(ptr)`; assert `77`, exit 0, no `MEMORY LEAK DETECTED`, no
   crash, on both routes (O2).
6. `p3_f4_python_pointer_ownership_no_leak_both_routes` — Shahin allocates
   with `ذاكرة_احصل(8)`, shim `py_write_slot(ptr,val)` writes a Python-
   computed value through the pointer, Shahin reads it and frees with
   `ذاكرة_أرجع` once; assert `55`, exit 0, no leak line, on both routes (O3).
7. `p3_f4_python_borrowed_not_freed_both_routes` — shim `py_touch(ptr)`
   increments the borrowed slot through Python and returns the new value;
   Shahin reads it back and frees once; assert `11` (twice), exit 0, no
   leak, on both routes (O1).
8. `p3_f4_python_missing_symbol_fails_at_link_both_routes` — a declaration
   whose C symbol is absent from the Python shim fails at link on both routes
   with non-zero exit or no runnable `output.exe`.
9. `p3_f4_python_unsafe_boundary_both_routes` — a shim-exported extern called
   outside `غير_آمن` is rejected on both routes with non-zero exit; the same
   call inside `غير_آمن` compiles and runs printing `1`.
10. `p3_f4_python_abi_i32_casts_both_routes` — shim `i32` function called with
    Shahin `عدد32`; result printed correctly (`5`); compile output contains no
    `%%` malformed IR; on both routes.
11. `p3_f4_python_ownership_truth_no_double_free_both_routes` — Shahin
    receives a shim-allocated pointer (O2), releases it exactly once, prints
    a marker; assert exit 0, no `MEMORY LEAK DETECTED`, no crash; the
    complementary "release twice" shape is documented as undefined/outside
    contract and is not asserted as success.
12. `p3_f4_python_ordinary_extern_unaffected_both_routes` — ordinary
    (non-C-bound) Shahin string length still compiles and runs on both routes;
    Python interop does not change legacy mapping or stdlib.
13. `p3_f4_python_allocated_string_result_owned_both_routes` — shim
    `py_make_text()->ptr` builds a UTF-8 string in Python and returns a
    `malloc`ed copy; Shahin receives `مؤشر`, measures it through shim
    `py_cstr_len(ptr)` (6), then releases exactly once via `py_free_text`;
    assert `6`, exit 0, no leak, on both routes (O2 string).

## 3. Planned mutation gate (frozen, ≥3; all killed + byte-identical restore)

Catalog will be added under `tools/mutations/p3-f4-python-cdylib-2026-12-26.json`;
each mutation is one exact `find`→`replace` pair in one production file,
killed by named F4 Python controls, and restored byte-identically (SHA-256
before == after). Planned mutations (7, reusing the F1 seams measured by the
Rust half):

1. `p3f4py-parser-drops-c-symbol` — parser accepts the string but does not
   attach `c_symbol`; kills `p3_f4_python_scalar_roundtrip_both_routes`.
2. `p3f4py-legacy-call-name-not-mapped` — Legacy lowering ignores the C-bound
   symbol map; kills `p3_f4_python_scalar_roundtrip_both_routes` on Legacy.
3. `p3f4py-arena-call-name-not-mapped` — Arena lowering ignores the C-bound
   symbol map; kills `p3_f4_python_scalar_roundtrip_both_routes` on Arena.
4. `p3f4py-no-declare-emitted` — IR generator does not emit `declare` for
   C-bound externs; kills `p3_f4_python_scalar_roundtrip_both_routes`.
5. `p3f4py-link-libs-dropped` — compile driver ignores user `--link-lib`/
   `--link-dir`; kills `p3_f4_python_scalar_roundtrip_both_routes` and
   `p3_f4_python_missing_symbol_fails_at_link_both_routes`.
6. `p3f4py-unsafe-boundary-bypassed-legacy` — Legacy semantic analysis no
   longer enforces the unsafe boundary for extern calls; kills
   `p3_f4_python_unsafe_boundary_both_routes`.
7. `p3f4py-unsafe-boundary-bypassed-arena` — Arena semantic analysis no
   longer enforces the unsafe boundary for extern calls; kills
   `p3_f4_python_unsafe_boundary_both_routes`.

## 4. Measurement, freeze, and non-closure rules

- Run the 13 controls in debug on both routes and in release on both routes
  (debug controls ensure the gate; release controls are also run through the
  full release chain). Then run the mutation gate (all killed, byte-identical
  restore), then the complete debug and release test chains with no
  concurrent cargo; judge from `test result:` lines and record counts,
  failures, and ignored tests exactly.
- Sensitive existing controls (`ownership_security_master`,
  `e10_collection_contracts`, `p3_f1_extern_c_abi_controls`,
  `p3_f4_rust_cdylib_controls`) must remain green.
- Closure documents for this slice: `docs/compiler/RESULTS_P3_F4_PYTHON_CDYLIB.md`
  and `MILESTONE_P3_F4_PYTHON.md`, plus STATUS/TODO updates, then snapshot the
  tree (`live16`) requiring `diff_count=0` over `.rs` files, and commit the
  slice update locally without push.
- **No closure claim:** this slice measures the deferred Python half of F4;
  it does not close F4/P3/P5 beyond the measured cells, and it does not lift
  CAUTION. No threshold is relaxed for any failure; a measured gap is either
  fixed (with a defect doc written before the fix) or recorded as a declared
  boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **No compiler-side Python integration:** the compiler does not invoke
  Python, parse `Python.h`, or generate bindings. The test builds a C-ABI
  shim DLL with the bundled MinGW `gcc` and the installed Python headers;
  Shahin only links the resulting DLL through its import library.
- **Closed ABI surface (unchanged):** only F1's closed type set. Shim
  functions using other types are outside the contract and are rejected
  fail-closed by the compiler.
- **Ownership remains explicit:** no automatic finalizer, GC, or ownership
  transfer across the boundary. `مؤشر` is non-owning; foreign memory must be
  released by its matching free routine. The shim must not free Shahin-owned
  memory; Shahin must not free shim memory without a matching free. These are
  programmer contracts, documented and measured, not enforced by the compiler.
- **Python runtime stays external:** `python315.dll` and the shim DLL must be
  discoverable at run time (and during the compiler's post-link run). Python
  allocations are not tracked by Shahin's leak tracker; the no-leak claim
  covers the tracked Shahin allocations plus exact-once explicit release.
- **No P3/P5 closure:** the Python slice is measured only; F4/P3/P5 closure
  and lifting CAUTION are not claimed. `CAUTION — OWNERSHIP/SECURITY NOT
  PRODUCTION-READY` remains in force.
- **Sensitive existing behavior unchanged:** stdlib/ownership/collections/
  JSON-S4/F1/F4-Rust controls and prelude externs are unchanged.
