# SRP-01 — Shahin Real-World Program

SRP-01 is an executable integration workload, not a replacement for unit tests.
It models an offline inventory/transaction system and expands it in independently
measured phases.

## Workload files

- `sis_core.sha` — Phase A: user/product/transaction records, custom unit role
  enum stored in a record, match-based authorization, arithmetic, conditional
  inventory update, two projected text-field moves, and runtime output.
- `collections_loop.sha` — Phase B: array literal, dynamic indexing, inclusive
  for-loop, accumulator, and runtime output.
- `modules/main.sha` + `modules/sis_policy.sha` — Phase C: multi-file SIS
  program importing a public policy function.
- `positive_move_reinit.sha` — legal move followed by reinitialization.
- `negative_use_after_move.sha` — use-after-move negative cell.
- `probes/` — minimal feature and known-limitation reproducers.
- `../srp01_real_world.rs` — CLI gate tests plus ignored local-runtime tests.

## Run the regression suite

Normal gate/driver tests:

```powershell
cargo test --test srp01_real_world -- --nocapture
```

Expected local result: 12 passed, 0 failed, 7 ignored.

Run the local runtime tests explicitly:

```powershell
cargo test --test srp01_real_world -- --ignored --nocapture
```

Expected local result: 7 passed, 0 failed. These tests use the bundled Windows
LLVM and w64devkit toolchain. The harness configures process-local toolchain
paths and redirects temporary files to the ignored `target\srp01_tmp` folder.

## Manual SIS runtime invocation (Windows)

```powershell
$repo = 'A:\wtd\wtd'
$work = Join-Path $repo 'target\srp01_tmp'
New-Item -ItemType Directory -Force -Path $work | Out-Null
$llvm = Join-Path (Join-Path $repo 'clang+llvm-18.1.0-x86_64-pc-windows-msvc') 'clang+llvm-18.1.0-x86_64-pc-windows-msvc'
$w64 = Join-Path $repo 'w64devkit'
$env:SHAHIN_LLVM_PREFIX = $llvm
$env:SHAHIN_W64DEVKIT = $w64
$env:PATH = "$llvm\bin;$w64\bin;$env:PATH"
$env:TEMP = $work
$env:TMP = $work
$env:TMPDIR = $work
Set-Location $work
& (Join-Path $repo 'target\debug\shahin.exe') (Join-Path $repo 'tests\srp01\sis_core.sha') --dump-gate-report
```

The `TEMP/TMP/TMPDIR` override is required on this machine: GCC previously
failed to create temporary files under `A:\Temp` and the default user temp
folder. Generated executables, IR, and object files stay under ignored
`target\srp01_tmp`.

## Current execution evidence

- **Phase A — SIS core:** full compile/link/run exit 0; output
  `1, 1, 1, 21, 7, 21`. Gate Accept with `uam_checked=2`,
  `moves_classified=2`, `drop_sites_checked=2`,
  `dblfree_sites_checked=6 (latest observed; harness requires at least 4)`, `dblfree_unanchored=0`,
  `drop_violation=0`, and `dblfree_violation=0`.
- **Phase B — array literal and loop:** full compile/link/run exit 0; output
  `60`. Gate Accept with one Drop, one double-free site, and zero unanchored
  sites.
- **Array bounds negative:** inclusive loop reaches index 3 in an array of
  length 3; runtime rejects with
  `array index out of bounds: 3 (length: 3)` (runtime exit 3).
- **Dynamic array allocation/length and element set/get:** `مصفوفة_جديدة` and
  `مصفوفة_طول` compile/link/run on both legacy and Arena paths; allocation/length prints `5`, while indexed set/get prints `42`.
  Gate Accept with one anchored Drop/release and
  `dblfree_unanchored=0`.
- **Phase C — multi-file SIS:** imports and calls public `sis_policy`;
  full compile/link/run exit 0 with the same ownership evidence and output as
  Phase A.
- **Move/reinitialization:** accepted with one classified Move and no
  false-copy or drop/double-free violation.
- **Unsafe block syntax:** harmless output inside `غير_آمن` passes the frontend/gate and full local runtime; this is syntax coverage only, not an FFI-boundary proof.
- **Use-after-move:** front end rejects with E30003; forced diagnostic-only
  gate reports Reject, `OGA-UAM-USE`, and `uam_checked=1`.
- **SRP-01 harness:** normal run 12 passed, 0 failed, 7 ignored; explicit ignored
  run 7 passed, 0 failed.

### Existing test-target evidence

- `e10_collection_contracts`: 9 passed. Proves Array/List/Map semantic type
  identity and declaration/MIR contracts, not List/Map runtime operations.
- `c54_enums`: 5 passed for enum declaration/type-fact tests.
- `e1_or_adv`: 26 passed, 1 failed, 2 ignored. The single failure is a
  test-helper IR-gating assertion, not proof of production CLI behavior.
- `e19_option_result_contract`: 9 passed, including direct Arena semantic,
  MIR, LLVM IR, and executable Option/Result capstones.
- `e3_g2_result_smoke`: 4 passed, 8 failed; positive Result cases are rejected
  by the public check/driver path because ownership signatures are missing.

## Diagnostic probes and known limits

| Probe | Current observation |
|---|---|
| `nll_multiple_borrow_sites.sha` | E40001 for shared-borrow sites of unrelated record types in one function; same-type control passes |
| `nested_match_if_uninitialized.sha` | Two E40001 uninitialized-local diagnostics for enum match nested inside if and assigning an outer local |
| `sis_core_standalone_match.sha` | Positive control: same enum match as a standalone statement passes Gate Accept |
| `nll_shared_then_mutable.sha` | Same-scope shared-to-exclusive reborrow is rejected |
| `nll_scoped_shared_then_mutable.sha` | Explicit branch-scoped borrow passes |
| `nll_scoped_call_borrow.sha` | Call-scoped borrow inside a branch passes |
| `nll_scoped_call_bool.sha` | Gate accepts borrow evidence; full backend run exposes invalid LLVM cast i64-to-i1 |
| `result_ctor_probe.sha` | Direct e19 ArenaToMir harness supports Option/Result; public check and CLI ownership integration still reject constructors |
| `option_result_capstone.sha` | Inspectable Option/Result capstone source; equivalent source passes the e19 direct harness |
| `string_print_unanchored.sha` | Gate reports two unanchored unknown-callee sites from string printing |
| `array_oob_loop.sha` | Runtime rejects index 3 for a length-3 array |
| `dynamic_array_length.sha` | Dynamic allocation/length runs on legacy and Arena paths with anchored Drop/release |
| `dynamic_array_set_get.sha` | Indexed write/read runs on legacy and Arena paths; output `42` |
| `dynamic_array_grow.sha` | Rejected with E20024: no registered implementation/ownership model |
| `dynamic_array_insert_remove.sha` | Insert/remove rejected with E20024: no registered implementation/ownership model |
| `linked_list_push.sha` | Rejected: missing generic ownership signatures and unknown field type |
| `hashmap_insert_count.sha` | Rejected with E20024: no registered implementation/ownership model |
| `custom_enum_unit.sha` | Custom unit enum construction and match pass at runtime |
| `custom_enum_in_record.sha` | Custom unit enum stored in a record and matched at runtime |
| `custom_enum_match.sha` | Custom payload enum constructors/pattern bindings are blocked |
| `partial_move_only.sha` | Projected field move compiles and runs on the legacy path |
| `partial_move_after_scoped_borrow.sha` | Scoped shared borrow plus projected move compiles and runs on the legacy path |

The NLL closure record states that no production-authoritative region/lifetime
engine is available. E40001 and conservative borrow rejections remain
feature/coverage limitations, not proof of memory safety.

The current main SIS program does use اطبع_نص. Its final legacy run reports
six checked release/access sites, zero unanchored sites, zero drop violations,
and zero double-free violations. The separate string_print_unanchored.sha
probe still exposes two unanchored unknown-callee sites for its distinct call
shape; keep that limitation visible and do not generalize from the SIS result.

### Arena/legacy parity boundary

- Arena can execute dynamic-array allocation, length, indexed write, and indexed read builtins.
- Arena AST-to-MIR currently rejects array literals and index expressions with
  AO-ARENA-ARRAY-LITERAL and AO-ARENA-INDEX. The array/loop literal program
  executes on the legacy path; it does not yet execute on Arena.
- Arena rejects the Phase-A projected field moves and cannot resolve field
  access through reference parameters in the current probes.
- Arena fails the Phase-C module import/custom-enum workload: the imported
  policy function is unresolved and enum-match patterns are reported
  redundant/unreachable. The legacy path compiles and runs it.
- TypeEngine shadow comparison reported 151 fact differences for the
  array/loop probe and 159 for the module/enum probe.

### Option/Result boundary

Option/Result have positive direct evidence: the e19 harness runs
SemanticArena, ArenaToMir, LLVM IR generation, and executable capstones.
However, that harness does not invoke the public `shahin::check` wrapper or
the OwnershipForward CLI gate. The public wrapper still returns legacy
diagnostics unconditionally despite documenting Arena diagnostics as
authoritative; the Arena CLI also lacks ownership signatures for
`نجاح`/`فشل`. Classification: direct Arena capstones PASS; public wrapper
parity FAIL; full CLI + ownership-gate integration BLOCKED.

### Custom enum boundary

Custom unit enums pass in the legacy runtime slice, including storage in a
record and match. Custom payload enum constructors and pattern bindings fail
in both CLI paths. Do not infer custom payload enum support from built-in
Option/Result support.

### Scope discipline

SRP-01 is additive. It does not modify compiler implementation, change
branches, commit files, or claim production safety. Each new feature needs a
positive cell, a negative counterpart where meaningful, a runtime cell when
supported, and an explicit status: PASS, FAIL, BLOCKED, UNSUPPORTED,
NOT_TESTED, or INCONCLUSIVE.



### Latest SRP-01 harness verification (2026-11-04)

- Normal suite: 12 passed, 0 failed, 7 ignored.
- Explicit ignored suite: 7 passed, 0 failed. This includes single-file SIS runtime, array bounds rejection, multi-file SIS runtime, Arena dynamic-array allocation/length, legacy generic identity runtime, dynamic-array set/get on both engines, and the pinned Arena generic ownership rejection.
- Cargo was run with an isolated target directory under target/srp01_isolated to avoid the Windows access-denied replacement of target/debug/shahin.exe.
- The SIS and multi-file gate tests now assert at least four release/access sites rather than an exact count. The latest observed count is six; all six are anchored, with dblfree_unanchored=0 and dblfree_violation=0.
- Arena generic identity is rejected by the current gate: OGA-DROP-MISSING-DROP, drop_violation=1. The legacy generic identity passes and runs to output 42. This is a concrete legacy/Arena ownership-parity gap, not evidence that the generic program is safe on both paths.

### Generic-function vertical slice

- probes/generic_identity.sha: the CLI accepts identity::<عدد>(42), specializes the call to an i64 function, passes the ownership gate, compiles/links/runs, and prints 42. This is direct legacy CLI/runtime evidence for one generic function with an explicit type argument.
- probes/generic_explicit_type_mismatch.sha: the CLI incorrectly accepts identity::<نص>(42), emits Gate Accept, and lowers the call to an i64 specialization. This is a confirmed type-safety defect in the public legacy CLI path. The direct E1.5 SemanticArena test for incompatible explicit arguments also fails to produce the expected diagnostic.
- E1.5 generic function semantics: 11 passed, 4 failed. The failures are: incompatible explicit argument diagnostic, wrong generic arity diagnostic, dependent/recursive instantiation of the inner generic, and distinct concrete signatures for two different type arguments. The other 11 cells passed.
- The generic identity gate/runtime regressions are included in the final harness run using the isolated Cargo target directory.

Do not treat generic-function support as production-ready. The mismatch case is a negative type-safety test, not merely an unsupported feature. It must be rejected before MIR/ownership acceptance.



### Dynamic-array operation boundary

- dynamic_array_set_get.sha passes the ownership gate and full compile/link/run on both legacy and Arena; output 42, Gate Accept, and dblfree_unanchored=0.
- dynamic_array_grow.sha and dynamic_array_insert_remove.sha are rejected on both legacy and Arena with E20024 because the standard-library declarations have no registered implementation or ownership model.
- Therefore dynamic allocation, length, indexed write, and indexed read have positive runtime evidence. Growth, insertion, and removal are explicitly UNSUPPORTED in the current public compiler path, not silently counted as tested.



### Nested match-in-if control-flow regression

- The full SIS workload now uses a standalone exhaustive enum match, followed by a separate inventory if. It passes the ownership gate and full runtime with output 1, 1, 1, 21, 7, 21; the gate reports two checked Drop sites, six checked release/access sites, zero unanchored sites, and zero violations.
- A minimal probe that nests the same enum match inside an if and assigns an outer local is rejected with two E40001 uninitialized-local diagnostics during MIR/NLL validation.
- The standalone-match control passes with Gate Accept. The failure is therefore scoped to the tested nested match + outer-local assignment + if interaction; it is not evidence that all custom enum matching is unsupported.
- The main SIS fixture keeps the supported standalone-match form. The nested form remains a dedicated negative regression, so the integrated workload does not hide the compiler limitation.

### Linked-list and hash-map boundary

- linked_list_push.sha attempts generic list construction and one append. The legacy path rejects it with E30010 (missing ownership signatures), E20003 (borrow from unknown expression), and E20004 (field access on unknown type). The Arena path also exits nonzero before a gate verdict, with generic function/signature facts missing in the shadow comparison. No list runtime behavior is claimed.
- hashmap_insert_count.sha attempts map creation, insertion, and count. Both legacy and Arena reject all three builtins with E20024 because no implementation or ownership model is registered.
- These probes are covered by a normal negative regression requiring explicit diagnostics. List and HashMap remain semantic/declaration-level API surfaces only; they are not executable collection implementations.

### Extern-import unsafe boundary (adjacent compiler suite)

The separate extern-import boundary suite passed 5/5 after redirecting TEMP, TMP, and TMPDIR to the writable target/srp01_tmp directory. It verifies that an imported extern call without غير_آمن is rejected, the same call inside غير_آمن is accepted, ordinary imported functions remain safe, stdlib prelude calls do not become unsafe after imports, and a module's own extern remains unsafe even when a prelude is present. These tests stop after IR; they verify authorization/diagnostics, not the external ABI or runtime behavior of a real FFI call.
