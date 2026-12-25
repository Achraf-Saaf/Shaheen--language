# AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this slice, before
adding the F4 controls and mutation manifest).
**Slice:** P3 / F4 (first half) — Rust `cdylib` interop through the existing
C ABI (`خارجي` + `--link-lib`/`--link-dir`), with verified calls and measured
ownership truth across the FFI boundary. Python interop is explicitly deferred
to a later slice.
**Date:** 2026-12-25.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

Baseline probes were read-only measurements against `target/debug/shahin.exe`
plus a small Rust `cdylib` built in `%TEMP%` (crate `f4rust`, `crate-type =
["cdylib"]`, functions `f4_add(i64,i64)->i64` and `f4_mul(i64,i64)->i64`)
before any production-code change for this slice. Both routes (Legacy default
and Arena `--arena`) were measured for every cell and agreed in the pre-fix
baseline.

### Baseline findings (pre-fix, all measured)

- **B1 — verified call already works:** a Shahin program declaring
  `خارجي "f4_add" دالة جمع(أ: عدد, ب: عدد) -> عدد`, calling it inside
  `غير_آمن`, compiling with `--link-dir <implib-dir> --link-lib f4rust`, and
  running, prints `7` and `14` with exit 0 on both routes. The compiler's
  existing C-bound `خارجي` path (F1) already lowers, declares, links and calls
  Rust cdylib functions because Rust `cdylib` exports the C ABI. No new
  production code is required for the call itself.
- **B2 — ownership boundary is the programmer's responsibility (unchanged):**
  `خارجي` calls are `UnsafeFunction`; `نص`/`مؤشر` arguments are non-owning raw
  pointers and are not moved/freed by the call; a C/Rust function returning
  `نص` must return memory compatible with the runtime's string ownership/free
  convention or it is outside the contract (F1 §5 boundary). No automatic
  finalizer or GC is added by this slice.
- **B3 — Rust toolchain availability (measured):** `rustc 1.100.1` and
  `cargo` are installed; a `cdylib` builds in ~1s; `gendef`+`dlltool` (from
  `w64devkit`) produce a MinGW import library `libf4rust.a` from the DLL, as
  in the SQLite control. The compiler links via MinGW GCC and requires the
  import library at link time and the DLL at run time.
- **B4 — no Rust-specific compiler support exists:** there is no `rustc`
  invocation, no Cargo integration, no header parsing, no ABI wrapper, no
  safe-binding generator, and no Python in this slice. The compiler treats a
  Rust cdylib exactly as any other C library (F1 contract applies verbatim).
- **B5 — leak tracker baseline:** the runtime's built-in allocation tracker
  (`MEMORY LEAK DETECTED`) is available and was used in F1/F2/F3 controls;
  Dr. Memory crashed on this Windows build before running the app, so the
  built-in tracker remains the leak evidence source.

## 1. Contract (frozen)

### 1.1 Scope and non-scope

- **In scope:** calling Rust functions exported from a `cdylib` (C ABI) from
  Shahin using the existing `خارجي "<C symbol>" ...` syntax and
  `--link-lib`/`--link-dir`, on both routes, in both debug and release,
  including scalar, pointer, and string arguments/results, with measured
  ownership truth (no leak, no use-after-free, no double-free) for the shapes
  listed in §2.
- **Out of scope (deferred):** Python interop (a separate later slice), any
  compiler-side Rust toolchain integration (no `rustc`/`cargo` invocation, no
  header parsing, no safe-binding generator), any new ABI wrapper or calling
  convention, and any ownership automation across the boundary. Rust code is
  compiled by the user with their own toolchain; the compiler only links the
  resulting library.

### 1.2 ABI and ownership rules (unchanged from F1, restated for F4)

- The closed C ABI type set from F1 §1.2 applies verbatim: `عدد`/`عدد64`
  (`i64`), `عدد32` (`i32`), `عشري`/`عشري64` (`double`), `نص`/`مؤشر`
  (`i8*`), and `void` return. Rust functions must use `extern "C"` with
  matching types; any other type is rejected fail-closed by the compiler.
- `extern "C"` Rust functions are called with platform default C calling
  convention (MS x64 on this host). No sret/boxing/ownership wrappers are
  inserted.
- `نص`/`مؤشر` arguments are non-owning raw pointers: Shahin does not move or
  free them at the call; the Rust side must not free Shahin-owned memory
  unless it is explicitly transferred by contract (see §1.3).
- A Rust function returning `نص`/`مؤشر` returns a raw pointer; if it points to
  Rust-allocated memory, the caller (Shahin side) must release it through the
  matching Rust/C free routine declared as another `خارجي`, or it is a leak.
  Shahin never frees foreign memory automatically.
- A Rust function taking a `*mut T`/`*const T` for a Shahin array must treat
  it as a borrowed view (length provided separately); it must not store the
  pointer beyond the call or free it. Storing/freeing is outside the contract
  and is a use-after-free/leak.
- `غير_آمن` is mandatory to call a Rust-exported extern on both routes; the
  unsafe boundary diagnostic applies identically.

### 1.3 Ownership transfer shapes (measured, explicit)

Only the following ownership shapes are claimed by this slice; each is
verified by a named control in §2:

- **O1 — borrowed view (no transfer):** Shahin owns an array/string/pointer;
  Rust reads/writes through the passed pointer for the duration of the call;
  Shahin frees exactly once after the call. No leak, no UAF.
- **O2 — Rust-allocated result, Shahin-released:** Rust allocates (e.g. via
  `Box::into_raw` or `libc::malloc`) and returns a pointer; Shahin receives
  it as `مؤشر` and releases it exactly once through a declared Rust/C free
  function. No leak, no double-free.
- **O3 — Shahin-allocated, Rust-read, Shahin-freed:** Shahin allocates with
  `ذاكرة_احصل`, Rust reads the slot, Shahin frees with `ذاكرة_أرجع`. No
  leak.
- **O4 — scalar round-trip:** Rust returns a computed scalar; no ownership
  involved; exact value.

No other transfer shape (Rust taking ownership of a Shahin array, Rust
storing a Shahin pointer, or Shahin freeing Rust memory without a matching
free) is claimed. Those are outside the contract and fail-closed by absence
of a safe API.

### 1.4 Linking and toolchain (unchanged from F1 §1.4)

- Rust is built by the user with `cargo`/`rustc` to a `cdylib`; the compiler
  does not invoke Rust. The resulting DLL and a MinGW import library
  (`lib<name>.a` produced by `gendef`/`dlltool`, or a staticlib `.a`) are
  passed via `--link-dir`/`--link-lib` exactly as in F1.
- The DLL must be present next to `output.exe` at run time (or on PATH). The
  compiler does not bundle or auto-discover it.
- Missing symbol / missing library fails at link, fail-closed (F1 behavior).

## 2. Planned controls (frozen, ≥10; Legacy + Arena; debug + release)

The dedicated control file will be `tests/p3_f4_rust_cdylib_controls.rs`.
Every control runs its program on both routes (default Legacy and `--arena`)
and in both debug and release when the test target is run in those profiles.
For compile-and-run controls the test invokes the built `shahin` binary in a
unique temp directory, checks exit status/stdout/stderr, executes the produced
`output.exe`, and checks no leak-detector line. The Rust library is built once
per test process in a temp directory from a small `Cargo.toml`/`src/lib.rs`
written by the test using the available `cargo`; an import library is produced
with `gendef`/`dlltool`. No Rust binaries or `.rs` files are added to the
repository.

1. `p3_f4_rust_scalar_roundtrip_both_routes` — Rust `cdylib` exports
   `f4_add(i64,i64)->i64`, `f4_mul(i64,i64)->i64`, `f4_sub_i32(i32,i32)->i32`,
   `f4_scale_f64(f64,f64)->f64`; Shahin declares them C-bound, calls inside
   `غير_آمن`, prints all four results; assert exact stdout (`7`, `14`, `1`,
   `6.0`/measured), exit 0, exact `declare` lines with verbatim symbols, no
   false `[تحذير ربط]`, on both routes.
2. `p3_f4_rust_array_read_both_routes` — Shahin allocates an array of 4
   `عدد` (values 10,20,30,40), passes its data pointer (`مؤشر`) and length
   (`عدد`) to Rust `f4_sum(ptr,len)->i64`; Rust reads (does not free) and
   returns the sum; Shahin prints `100`; assert exit 0, no leak, on both
   routes.
3. `p3_f4_rust_array_write_both_routes` — Rust `f4_fill(ptr,len,val)` writes
   `val` into every slot via the borrowed pointer; Shahin reads back with
   `مؤشر_احصل` and prints the values; assert exact output, exit 0, no leak,
   on both routes.
4. `p3_f4_rust_string_read_both_routes` — Shahin passes a `نص` literal to
   Rust `f4_strlen(ptr)->i64` and `f4_first_byte(ptr)->i32`; Rust reads UTF-8
   bytes (no copy, no free); Shahin prints length and first byte; assert exact
   output, exit 0, on both routes.
5. `p3_f4_rust_allocated_result_owned_both_routes` — Rust `f4_make_box(val)->ptr`
   allocates a 4-byte (or 8-byte) slot via `Box::into_raw` (or `libc::malloc`)
   storing `val` and returns it; Shahin receives `مؤشر`, reads the value via
   `مؤشر_احصل`, then releases exactly once via declared Rust
   `f4_free_box(ptr)`; assert exact value, exit 0, no `MEMORY LEAK DETECTED`,
   no double-free, on both routes.
6. `p3_f4_rust_pointer_ownership_no_leak_both_routes` — Shahin allocates with
   `ذاكرة_احصل(8)`, Rust writes a value through the pointer, Shahin reads and
   frees with `ذاكرة_أرجع` once; assert value, exit 0, no leak line, on both
   routes (ownership shape O3).
7. `p3_f4_rust_array_borrow_not_freed_by_rust_both_routes` — a Rust function
   receives a Shahin array pointer and attempts to free it (via a declared
   free) only in a code path guarded by a flag; the test calls with the flag
   false so Rust does not free; Shahin frees once; assert no leak and no crash.
   (Documents that freeing foreign memory is outside the contract; the
   positive-free variant is an expected crash/leak and is not asserted.)
8. `p3_f4_rust_missing_symbol_fails_at_link_both_routes` — a declaration
   whose C symbol is absent from the Rust library fails at link on both routes
   with non-zero exit and no runnable `output.exe`.
9. `p3_f4_rust_unsafe_boundary_both_routes` — a Rust-exported extern called
   outside `غير_آمن` is rejected on both routes with the unsafe-boundary
   diagnostic; the same call inside `غير_آمن` compiles and runs.
10. `p3_f4_rust_abi_i32_casts_both_routes` — Rust `i32` function called with
    Shahin `عدد32` and literal/coerced values; generated IR contains valid
    `trunc`/`zext` (no `%%`); result printed correctly; on both routes.
11. `p3_f4_rust_ownership_truth_no_double_free_both_routes` — Shahin receives
    a Rust-allocated pointer (O2), releases it exactly once; a second release
    is not performed; assert no `MEMORY LEAK DETECTED` and no crash; the
    complementary "release twice" shape is documented as undefined/outside
    contract and is not asserted as success.
12. `p3_f4_rust_ordinary_extern_unaffected_both_routes` — ordinary (non-C-bound)
    `خارجي` mapped to an existing runtime symbol still compiles and runs on
    both routes; Rust cdylib interop does not change legacy mapping or stdlib.

## 3. Planned mutation gate (frozen, ≥3; all killed + byte-identical restore)

Catalog will be added under `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json`;
each mutation is one exact `find`→`replace` pair in one production file,
killed by named F4 controls, and restored byte-identically (SHA-256 before ==
after). Planned mutations:

1. `p3f4-parser-drops-c-symbol` — parser accepts the string but does not attach
   `c_symbol`; kills control 1 (symbols fall back to `w_...`/undefined).
2. `p3f4-legacy-call-name-not-mapped` — Legacy lowering ignores the C-bound
   symbol map; kills control 1 on Legacy.
3. `p3f4-arena-call-name-not-mapped` — Arena lowering ignores the C-bound
   symbol map; kills control 1 on Arena.
4. `p3f4-no-declare-emitted` — IR generator does not emit `declare` for
   C-bound externs; kills control 1 (`llc` undefined-value error).
5. `p3f4-link-libs-dropped` — compile driver ignores user `--link-lib`/
   `--link-dir`; kills controls 1/2/8.
6. `p3f4-ownership-free-dropped` — codegen/runtime drops the explicit release
   of an O2 pointer (or double-frees); kills control 5/11 (leak or crash).
7. `p3f4-unsafe-boundary-bypassed` — C-bound call accepted outside `غير_آمن`;
   kills control 9.

## 4. Full-chain and closure rules

- After the F4 controls pass in debug and release and the mutation gate is
  killed/restored, run the complete debug and release test chains with no
  concurrent cargo; judge from `test result:` lines and record counts,
  failures, and ignored tests exactly. Sensitive tests listed in the F1 closure
  (`ao_g2_diag_diff_10_rows`, `m5_diagnostic_surface_baseline`,
  `stdlib_unsupported_boundary`, `stdlib_authority_axis`,
  `ownership_signature_axis`, `e10_collection_contracts`,
  `p2_s1_collections_controls`, `p2_s2_text_controls`,
  `p2_s3_files_os_controls`, `p2_s4_json_pkg_controls`,
  `p3_f1_extern_c_abi_controls`) must remain green.
- Closure documents: `docs/compiler/RESULTS_P3_F4_RUST_CDYLIB.md` and
  `MILESTONE_P3_F4.md`, status/plan/TODO updates, then snapshot the tree
  (`live15`) requiring `diff_count=0` over `.rs` files, and commit/push the
  slice update under the user's authorization.
- No threshold is relaxed for any failure; a measured gap is either fixed or
  recorded as a declared boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **No compiler-side Rust integration:** the compiler does not invoke `rustc`/
  `cargo`, parse Rust headers, or generate bindings. Rust is built by the user;
  only the resulting C-ABI library is linked.
- **Closed ABI surface (unchanged):** only F1's closed type set. Rust
  functions using other types are outside the contract and are rejected
  fail-closed by the compiler (or are undefined at the FFI boundary if bypassed).
- **Ownership remains explicit:** no automatic finalizer, GC, or ownership
  transfer across the boundary. `مؤشر` is non-owning; foreign memory must be
  released by its matching free routine. Rust must not free Shahin-owned
  memory; Shahin must not free Rust memory without a matching free. These are
  programmer contracts, documented and measured, not enforced by the compiler.
- **Python deferred:** Python interop is a separate later slice; this slice
  covers Rust cdylib only.
- **CAUTION remains:** `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`
  stays in force; this slice is P3/F4 only, not P3/P5 closure.
- **Sensitive existing behavior unchanged:** stdlib/ownership/collections/
  JSON-S4/F1 controls and prelude externs are unchanged.
EOF
echo written