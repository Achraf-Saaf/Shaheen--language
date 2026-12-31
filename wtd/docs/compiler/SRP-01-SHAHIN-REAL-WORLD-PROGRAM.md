# SRP-01 — Shahin Real-World Program
Status: DESIGN / BASELINE DISCOVERY
Date: 2026-11-04
Owner: Architecture and verification lead
Repository: A:\\wtd\\wtd

## 1. Purpose
Build one realistic, multi-module Shahin application that exercises language features through real data flow and module interactions. The application is a diagnostic workload, not a proof of memory safety and not a replacement for focused tests.

## 2. Non-negotiable invariants
1. No existing user changes are overwritten, reset, stashed, cleaned, or reformatted.
2. SRP-01 assets live in a dedicated directory and are additive.
3. A passing parse/type-check is never reported as runtime correctness.
4. A passing application run is never reported as proof of memory safety.
5. Unsupported language features are recorded as BLOCKED/UNSUPPORTED, never simulated as PASS.
6. Every test has an expected outcome, observed outcome, evidence, and status.
7. Negative tests must fail for the intended semantic reason, not merely due to parser noise.
8. No production compiler/ownership implementation changes are authorized by this test-design track.

## 3. Target application: Shahin Integrated Systems (SIS)
A small offline institution-management system, decomposed into independently testable modules:
- identity and user records
- roles and permissions
- inventory and item movement
- accounts and transactions
- document/file registry
- event/audit log
- in-memory repository
- application orchestration and CLI/reporting

The program must use actual Shahin syntax and supported features. Do not invent syntax to satisfy this plan.

## 4. Verification layers
A. Source acceptance: lexer/parser/AST and diagnostics.
B. Semantic acceptance: types, name resolution, control-flow and contracts.
C. Ownership acceptance: move/copy/borrow/aliasing/lifetime/drop facts.
D. MIR/IR acceptance: lowering, place/projection identity, dataflow parity.
E. Runtime acceptance: execute compiled/interpreted program where supported; assert outputs and state transitions.
F. Integration acceptance: cross-module calls and shared data lifecycles.
G. Adversarial acceptance: intentionally invalid variants rejected for the expected reason.
H. Regression acceptance: every discovered defect becomes a minimal focused test.

## 5. Initial scenario set
S01 Create user, transfer ownership of profile, reject use-after-move.
S02 Read shared profile fields from multiple call sites.
S03 Mutate profile through exclusive mutable access; reject overlapping shared access.
S04 Store and retrieve inventory records across function boundaries.
S05 Move a non-Copy record into a transaction; reject reuse by caller.
S06 Copy only values whose Copy authority is established.
S07 Early return while resources/owned values are live; inspect drop behavior.
S08 Error/Result paths; verify ownership on success and failure branches.
S09 Nested structures and field projections; read/write distinct fields and detect conflicts.
S10 Array/vector indexing, replacement, and element transfer.
S11 Loop-carried ownership and repeated iterations.
S12 Conditional branch joins with different move/borrow histories.
S13 Function parameters and return values across module boundaries.
S14 Event log retaining owned snapshots without illegal aliasing.
S15 Invalid permission transition must not partially mutate state.
S16 Transaction rollback/error path preserves invariants.
S17 Repeated create/update/delete lifecycle.
S18 Stress repeated operations and boundary values.
S19 Optional/Result absent/present and success/error cases where supported.
S20 Concurrency scenario only if the language/runtime exposes documented concurrency primitives; otherwise BLOCKED.

## 6. Feature coverage ledger
For every language feature record:
- feature and exact syntax
- source file / scenario ID
- parser result
- semantic result
- ownership result
- MIR/IR evidence
- runtime evidence
- negative counterpart
- known limitation
- final status: PASS / FAIL / BLOCKED / NOT_TESTED / INCONCLUSIVE

Coverage denominator must distinguish implemented features from planned or unsupported features. Never publish a single misleading percentage that mixes them.

## 7. Execution gates
Gate 0: repository and toolchain baseline, working-tree protection.
Gate 1: compile-only existing full-program fixture baseline.
Gate 2: minimal SIS vertical slice (types + functions + module boundary).
Gate 3: ownership-sensitive workflows.
Gate 4: negative/adversarial variants.
Gate 5: runtime execution and state assertions.
Gate 6: full integration and regression replay.
Gate 7: closure review with evidence and unresolved risks.

## 8. Current observations (2026-11-04)
- Existing tests/c_comprehensive.rs already has a large Arabic full-program source fixture.
- Its helper calls shahin::check(code), so that fixture is a source/semantic acceptance test; it does not itself prove runtime execution.
- Existing ownership tests are numerous and specialized; SRP-01 must complement them by composing workflows.
- The first attempted cargo test without SHAHIN_LLVM_PREFIX failed in build.rs before tests ran.
- C:\\llvm\\dummy_llvm exists and contains the required executable names, but its include tree lacks llvm-c/Core.h. Treat it as a test-only shim, not a production LLVM toolchain.
- A retry with SHAHIN_LLVM_PREFIX=C:\\llvm\\dummy_llvm is in progress; outcome not yet established.

## 9. Exclusions
No ownership redesign, no production compiler edits, no feature implementation, no claims of production readiness, no commits, no branch changes, no broad test-suite run until the targeted baseline is understood.

## 10. Acceptance criteria for SRP-01 design
- Dedicated, isolated assets.
- Each scenario has a precise expected result.
- Positive and negative paths are paired.
- Runtime claims have runtime evidence.
- Coverage report separates unsupported, untested, blocked, and passing features.
- Findings are converted into minimal regression tests and triaged before any compiler fix.

## 11. Execution update — 2026-11-04 (current source)

This section supersedes the earlier pending-build note in the initial design snapshot.

### 11.1 Current-source baseline

- Rebuilt the current-source `c_comprehensive` integration-test binary using a temporary CRT link overlay; all 9 tests in that binary passed (0 failed, 0 ignored).
- Added `tests/srp01_real_world.rs`; `cargo test --test srp01_real_world -- --nocapture` passed 3/3 tests.
- No compiler implementation files, Cargo manifests, branch names, or commits were changed for SRP-01.

### 11.2 SIS phase-A execution evidence

Source: `tests/srp01/sis_core.sha`.

The current phase-A program models a user, product, and transaction. It exercises record construction, field mutation, conditionals, arithmetic, primitive by-value read parameters, two projected text-field moves, and runtime output.

Observed full compile/link/run result:

- Exit code: 0.
- Runtime output: `1, 1, 1, 21, 7, 21`.
- Gate verdict: `Accept`.
- `uam_checked=2`, `moves_classified=2`.
- `drop_sites_checked=2`, `dblfree_sites_checked=4`.
- `dblfree_unanchored=0`, `drop_violation=0`, `dblfree_violation=0`.
- `false_move=0`, `false_copy=0`.

The program intentionally omits `اطبع_نص` calls. The separate `tests/srp01/probes/string_print_unanchored.sha` reproduces two `unknown-callee` unanchored release/access sites associated with string printing. A gate verdict with unanchored sites is not treated as complete proof.

### 11.3 Positive and negative ownership cells

- `positive_move_reinit.sha`: accepted; one real Move is checked, with no false-copy or drop/double-free violation.
- `negative_use_after_move.sha`: ordinary path rejects with E30003; forced diagnostic-only gate path reports `Reject`, emits `OGA-UAM-USE`, and records `uam_checked=1`.
- The regression harness asserts non-vacuity and zero unanchored double-free sites for the SIS core.

### 11.4 Important contract correction — call arguments

`ADR-OWNERSHIP-ARGUMENT-TRANSFER-01` defines by-value call arguments as reads, not ownership transfers. Therefore the zero Move count in the older `mc_param_move.sha` call-boundary example is expected under the current contract; its comment describing an argument transfer is stale. Do not use that fixture as proof of a Move. The actual Move evidence in SRP-01 comes from local and projected field moves.

### 11.5 Current blockers and limitations

| Area | Observed result | Classification |
|---|---|---|
| Multiple shared borrows across unrelated record types in one function | `nll_multiple_borrow_sites.sha` produces E40001; same-type control passes | Conservative region-validation rejection; investigate against the NLL contract |
| Same-scope shared-to-exclusive reborrow | Rejected; explicit branch-scoped borrow control passes | Current borrow-scope limitation; not a safety proof |
| Result constructors | `result_ctor_probe.sha` reaches E30010: no ownership signature for `نجاح` / `فشل` | Full-driver integration blocked |
| String output | `string_print_unanchored.sha` yields two `unknown-callee` unanchored sites | Ownership evidence incomplete for this builtin path |
| Mutable-reference boolean-returning call | Gate accepts borrow evidence, but full backend run reports invalid LLVM cast `i64` to `i1` | Backend/codegen blocked |
| Arena path with this SIS workload | Projected field moves are rejected during Arena AST-to-MIR; reference-parameter field typing also has unresolved facts | Unsupported / not production-ready |

The NLL closure record explicitly says no production-authoritative region/lifetime engine is available. E40001 and conservative borrow rejections are therefore tracked as feature/coverage limitations until the contract and implementation are reconciled. They are not evidence of memory unsafety, and they are not proof of safety.

The Arena TypeEngine shadow comparison on the probe workload reported 153 fact differences and unresolved field types through reference parameters. The Arena path must remain separately classified; legacy-path success does not imply Arena-path parity.

### 11.6 Toolchain and execution environment

The real LLVM distribution is nested at:

`clang+llvm-18.1.0-x86_64-pc-windows-msvc/clang+llvm-18.1.0-x86_64-pc-windows-msvc`

The workspace also contains `w64devkit`. GCC could not create temporary files under the default `A:\Temp` or user temp path. Setting `TEMP`, `TMP`, and `TMPDIR` to the writable ignored directory `target\srp01_tmp` enabled the runtime compile/link/run. Rust test-binary linking required a temporary CRT-library overlay and rust-lld flags; this workaround was process-local and was not committed.

### 11.7 Next SRP-01 expansion

1. Extend the SIS workload with arrays/collections, loops, enums, Option/Result, and audit/event records, one vertical slice at a time.
2. Keep each unsupported feature in a minimal probe with an explicit status; do not hide it inside the integrated program.
3. Add negative authorization, rollback, invalid-quantity, and lifecycle scenarios after their syntax and runtime contracts are verified.
4. Review the Arena path independently; do not treat the legacy execution result as Arena evidence.
5. Do not modify compiler implementation until each finding has a minimal reproducer, contract review, evidence plan, and separate approval.

**Current status remains: CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.**
### 11.8 Result smoke-suite failure and public-wrapper mismatch

A current-source run of `cargo test --test e3_g2_result_smoke -- --nocapture` ended with **4 passed, 8 failed**. The failing positive cases expect `نجاح` / `فشل` constructors to be accepted; the current path reports E30010 because no ownership signature is registered for those constructors. The negative payload/arity cases still reject as expected.

Inspection of `src/lib.rs::check` shows the wrapper runs both Arena and legacy analysis, then returns `legacy_errors` unconditionally even though its comment describes Arena diagnostics as authoritative. This makes the public check API reject Result forms that the Arena design intends to own. Separately, invoking the `--arena` CLI path on `result_ctor_probe.sha` also fails at the ownership-signature stage. Therefore Result is **not supported end-to-end** today; the mismatch is present in both the public wrapper and the Arena driver/ownership integration.

This is a confirmed compiler integration defect, not a reason to weaken the test. It remains outside the SRP-01 implementation scope until a separate contract/evidence review authorizes a compiler fix.
### 11.9 Phase-B collections and runtime bounds behavior

Added `tests/srp01/collections_loop.sha`: an array literal `[10, 20, 30]`, inclusive `لكل` iteration, dynamic indexing, and an accumulator. The legacy/shipping CLI path compiled, linked, and ran it successfully with output `60`; the gate accepted it with one drop site, one double-free site, and zero unanchored double-free sites.

Added `tests/srp01/probes/array_oob_loop.sha` as a negative runtime cell. It deliberately iterates through index 3 for an array of length 3. The runtime rejected the access with `array index out of bounds: 3 (length: 3)` and runtime exit code 3 (the CLI surfaces the run as failure). This is positive evidence that this tested indexing path performs a bounds check; it is not proof for every collection/indexing path.

The `--arena` path successfully completed semantic/type analysis for the array/loop source but failed Arena AST-to-MIR lowering with `AO-ARENA-ARRAY-LITERAL` and `AO-ARENA-INDEX`. Its TypeEngine shadow comparison reported 151 fact differences and an array-length disagreement (`[Number; _]` versus `[Number; 3]`). Therefore arrays/loops are executable on the legacy path in this slice, but are not yet executable through Arena MIR.

The SRP-01 harness now contains four normal gate tests and two ignored local-runtime tests. Current results: normal run **4 passed, 0 failed, 2 ignored**; explicit ignored runtime run **2 passed, 0 failed**. The runtime tests serialize access to the shared ignored `target/srp01_tmp` output directory.

This phase adds collection and bounds behavior without changing compiler implementation. The next integrated slice should add arrays to SIS data flows, then test vectors/dynamic arrays and their destruction separately.
### 11.10 Option/Result: direct Arena capstones pass, driver integration fails

A current-source run of `cargo test --test e19_option_result_contract -- --nocapture` passed **9/9**. The suite directly constructs the parser/normalized AST, runs `SemanticArena`, invokes `ArenaToMir`, generates LLVM IR, and compiles/runs executable capstones. It covers Option some/none matching, Result with distinct `T` and `E`, generic Option constructor specialization, string Option ownership, and executable behavior for both Option and Result.

This positive result must be scoped correctly: the e19 harness does **not** invoke the public `shahin::check()` wrapper or the `OwnershipForward` CLI gate. The public/driver paths remain blocked:

- `cargo test --test e3_g2_result_smoke -- --nocapture`: 4 passed, 8 failed; positive Result cases are rejected by the public check path.
- `src/lib.rs::check` still returns legacy diagnostics unconditionally after Arena analysis, despite the comment describing Arena diagnostics as authoritative.
- The `--arena` CLI path on `result_ctor_probe.sha` reports missing ownership signatures for `نجاح` / `فشل`.

Classification: **PASS** for direct Arena semantic/MIR/LLVM/executable Option/Result capstones; **FAIL** for the public wrapper parity tests; **BLOCKED** for full CLI + ownership-gate integration. Do not describe Option/Result as absent, and do not describe them as fully integrated.
### 11.11 Custom enum coverage boundary

The SIS phase-A program now stores a custom unit enum (`دور_مستخدم`) in the user record and matches it to compute permission. Full legacy-path compile/link/run remains successful with the same two Move records and zero unanchored double-free sites. Separate `custom_enum_unit.sha` and `custom_enum_in_record.sha` probes also pass at runtime. `cargo test --test c54_enums -- --nocapture` passed 5/5 declaration/type-fact tests.

Custom payload enum construction and pattern binding are not end-to-end supported: `custom_enum_match.sha` reports unresolved payload binding names on the legacy path, while the Arena CLI path reports missing constructor ownership signatures and unresolved variant facts. This does not contradict the e19 Option/Result result; those are built-in generic enum paths with dedicated direct-Arena capstones. Classification: custom unit enums **PASS** in the tested legacy runtime slice; custom payload enums **BLOCKED**.

### 11.12 Ownership adversarial harness result

`cargo test --test e1_or_adv -- --nocapture` ended with **26 passed, 1 failed, 2 ignored**. The sole failure is `gate_c_arity_overflow_no_backend_crash`. Inspection shows the test helper `compile_full_pipeline` gates LLVM IR generation on `mir_errors` only; it does not gate on earlier semantic diagnostics. The test expects no IR when the source has an arity/semantic error, so the helper's own stop condition is incomplete. This is classified as a **test-harness gating failure**, not evidence that the production CLI emits IR after semantic errors. Keep the failure visible; do not edit the test or pipeline in this SRP-01 track.
### 11.13 Reusable Option/Result capstone source

Copied the existing `tests/m1_capstones/capstone_e19_06_full.sha` source into `tests/srp01/probes/option_result_capstone.sha` so SRP-01 has a directly inspectable Option/Result workload. The e19 test harness uses an equivalent embedded source and verifies executable output `30`, `25`, `-2`, `-4`. Keep the direct ArenaToMir success separate from the still-failing public/CLI ownership integration.

The SIS core also now uses a custom unit enum for user role, stored inside the User record and matched at runtime. The custom enum payload probe remains blocked; do not infer payload-enum support from the unit-variant result or from built-in Option/Result support.
### 11.14 Phase-C multi-file SIS and module import

Added `tests/srp01/modules/main.sha` and `sis_policy.sha`. The main SIS program imports the public `تحقق_الصلاحية` function from `sis_policy`, stores a custom unit enum in the User record, performs the same two projected text-field moves, and constructs the transaction record. The compiler resolved the module import, generated three MIR functions, and the ownership gate accepted with `uam_checked=2`, `moves_classified=2`, `drop_sites_checked=2`, `dblfree_sites_checked=4`, and `dblfree_unanchored=0`.

The multi-file program compiled, linked, and ran successfully from an ignored scratch copy of the module directory: exit code 0; runtime output `1, 1, 1, 21, 7, 21`. The tracked source files remain under `tests/srp01/modules`; generated files remain under ignored `target/srp01_tmp`.

The SRP-01 harness now reports **6 passed, 0 failed, 4 ignored** in its normal run. Running the ignored local-runtime tests explicitly reports **3 passed, 0 failed** (single-file SIS, array bounds rejection, and multi-file SIS). Extern-import unsafe-boundary behavior is not yet part of the executed SRP-01 matrix.
### 11.15 Arena parity for Phase-C imports and unit enums

The Phase-C multi-file SIS source was also run through `--arena`. Unlike the legacy path, Arena did not resolve the imported public function `تحقق_الصلاحية` and reported redundant/unreachable enum-match patterns. The TypeEngine shadow comparison reported 159 fact differences (11 same facts). No `--force` continuation was used; semantic errors remain a hard stop.

Classification: **PASS** for multi-file import + custom unit-enum matching + ownership gate + runtime on the legacy/shipping path; **BLOCKED** for the same workload on the Arena path. Do not claim cross-engine parity.
### 11.16 Dynamic arrays and collection type contracts

Added `probes/dynamic_array_length.sha`, using `مصفوفة_جديدة(5)` and `مصفوفة_طول`. It compiles, links, and runs on both the legacy and Arena CLI paths with output `5`. Both paths report Gate Accept, one checked Drop, one checked double-free/release site, and `dblfree_unanchored=0`. This proves the tested allocation/length/destruction path, not all dynamic-array operations.

`cargo test --test e10_collection_contracts -- --nocapture` passed **9/9**. The suite proves that `مصفوفه<T>`, `قائمة<T>`, and `خريطة<T, K>` have distinct semantic type identities and that the tested declarations/basic MIR generation succeed. It does not exercise List/Map runtime operations. Dynamic-array set/get, growth, insertion, removal, and sorting remain NOT_TESTED in SRP-01.

The Arena boundary is now more precise: Arena can lower and execute the dynamic allocation/length builtins, but it still rejects array literals and dynamic index expressions at AST-to-MIR (`AO-ARENA-ARRAY-LITERAL`, `AO-ARENA-INDEX`). The legacy path runs the literal/index loop and its out-of-bounds negative cell; this does not establish Arena parity.

The SRP-01 harness now reports **6 passed, 0 failed, 4 ignored** in its normal run. Explicitly running the ignored local-runtime tests reports **4 passed, 0 failed**. The four runtime cells are single-file SIS, array-bounds rejection, multi-file SIS, and Arena dynamic-array allocation/length.
### 11.17 Explicit unsafe-block syntax

Added `probes/unsafe_block_probe.sha`, which places a harmless numeric output call inside `غير_آمن`. The legacy CLI compiled, linked, and ran it with exit code 0 and output `5`; the ownership gate accepted it. The normal SRP-01 regression harness also verifies that the source passes through MIR and the gate.

This proves only the tested unsafe-block syntax/control-flow path. It does **not** prove FFI safety, external import enforcement, or that unsafe operations are correctly restricted. Those remain NOT_TESTED in the executed SRP-01 matrix; the separate extern-import boundary suite has not been run in this track.

### 11.18 Generic-function specialization and a confirmed mismatch defect

Added two SRP-01 probes:

- probes/generic_identity.sha: explicit الهوية::<عدد>(42). Legacy CLI completed compile/link/run with exit code 0 and printed 42. The generated LLVM IR contains an i64 specialization and the ownership gate reported Accept. This is a positive vertical slice for one explicit generic identity instantiation.
- probes/generic_explicit_type_mismatch.sha: explicit الهوية::<نص>(42). The public CLI returned exit code 0, reported [GATE-REPORT] verdict=Accept, and emitted a call to the identity specialization with an i64 argument/return signature. It did not emit the required explicit-type mismatch diagnostic. This is a confirmed type-safety defect: a call whose argument type conflicts with its explicit generic argument reaches MIR and ownership acceptance.

The direct e15_generic_function_semantics suite was executed: 11 passed, 4 failed. The four failing cases are:
1. e15_incompatible_explicit_argument_is_diagnostic — expected explicit generic argument mismatch diagnostic absent.
2. e15_wrong_arity_is_diagnostic_not_ice — wrong generic arity contract fails.
3. e15_recursion_guard_terminates — dependent inner generic specialization is not emitted.
4. e15_two_specs_have_distinct_concrete_signatures — distinct concrete specialization contract fails.

The other 11 tests pass, including explicit and inferred identity, generic return type, two generic parameters, same-type specialization deduplication, and different-type specialization count. The aggregate result must remain 11/15, not be described as generic functions fully supported.

Added a positive gate regression and an ignored full-runtime regression for generic_identity.sha. The harness rerun could not replace target/debug/shahin.exe (Windows Access denied, OS error 5); this is a build-artifact lock/permission issue, not a source compilation or test failure. Manual CLI evidence for the two probes is recorded above. The negative mismatch probe remains a known failing behavior and is not silently reclassified as unsupported.

Severity: the explicit-type mismatch is a semantic correctness defect that must be rejected before MIR and ownership-gate acceptance. SRP-01 records it for a separate compiler-fix track; no production compiler code was changed in this validation track.


### 11.19 Latest SRP-01 regression closure — 2026-11-04

The final regression harness was run from an isolated Cargo target directory to avoid a Windows access-denied replacement of the existing target/debug/shahin.exe.

- Normal SRP-01 suite: **7 passed, 0 failed, 6 ignored**.
- Explicit ignored suite: **6 passed, 0 failed**. It exercised SIS single-file runtime, array bounds rejection, SIS multi-file runtime, Arena dynamic-array allocation/length, legacy generic identity runtime, and the known Arena generic ownership rejection.
- The generic identity legacy path prints **42** and passes the gate. The same source on Arena returns exit 1 with `OGA-DROP-MISSING-DROP`, `drop_violation=1`, and `dblfree_unanchored=0`. The gate correctly blocks this Arena lowering because the specialized generic local has no corresponding Drop schedule. This is an explicit ownership parity defect.
- The explicit generic type mismatch remains a separate confirmed legacy semantic defect: `identity::<نص>(42)` was accepted and lowered as an i64 specialization. Do not merge this result with the Arena Drop rejection; they are independent defects in different stages/paths.
- SIS and multi-file SIS gate outputs now show six release/access sites in the latest run, rather than the previously observed four. The tests assert a minimum of four, while also requiring zero unanchored sites and zero violations. This preserves meaningful coverage without coupling the test to an exact implementation-dependent count.

The final normal/ignored harness run is green, but the full program matrix is **not** green: the negative generic mismatch probe exposes an acceptance defect; the Arena generic identity is rejected by Drop scheduling; E1.5 generic function semantics remains 11/15; and several other limitations listed above remain. SRP-01 stays a validation track only. No compiler production code was modified as part of this run.


### 11.20 Imported extern unsafe-boundary verification

The adjacent tests/extern_import_boundary.rs suite was executed after correcting the machine's unwritable default temp directory by setting TEMP, TMP, and TMPDIR to target/srp01_tmp. Result: **5 passed, 0 failed**.

The five cells establish: (1) imported extern without an unsafe block is rejected with the expected explicit-unsafe diagnostic; (2) the imported extern call is accepted inside غير_آمن; (3) ordinary imported functions remain callable without unsafe; (4) importing a module does not accidentally make standard-library prelude calls unsafe; and (5) a module's own extern remains unsafe even with a prelude present.

This is meaningful language-boundary evidence for the unsafe marker across imports. The suite invokes the real compiler but stops after IR; it does not link or execute an actual foreign ABI call. FFI ABI correctness, pointer validity, and external memory ownership remain NOT_TESTED. The earlier 11.17 note that this suite had not yet been run is historical; this 11.20 result supersedes it.


### 11.21 Dynamic-array element access, unsupported mutators, and final harness update

Added three probes:

- dynamic_array_set_get.sha: allocation, indexed write, indexed read, and output. It compiles, links, and runs on both legacy and Arena paths, printing **42**; both paths report Gate Accept and dblfree_unanchored=0.
- dynamic_array_grow.sha: at this historical snapshot, the CLI rejected مصفوفة_كبر with E20024 on both paths; §11.42 records its later implementation and revalidation.
- dynamic_array_insert_remove.sha: the CLI rejects مصفوفة_أدرج and مصفوفة_أزل with E20024 on both paths for the same reason.

At this historical snapshot, the SRP-01 Rust harness included a positive legacy gate cell for indexed set/get, a negative contract cell requiring E20024 for the unimplemented mutators, and an ignored runtime cell that executes set/get on both legacy and Arena. Final results after those additions: normal suite **9 passed, 0 failed, 7 ignored**; explicit ignored suite **7 passed, 0 failed**. The seven ignored cells cover the six earlier cells plus dynamic-array set/get on both engines.

At that snapshot, growth, insertion, and removal were explicitly UNSUPPORTED in the public CLI. List/Map had only semantic type identity and declaration/MIR contract evidence, not runtime evidence. Do not claim full collection support.


### 11.22 Linked-list and hash-map runtime boundary

Added probes/linked_list_push.sha and probes/hashmap_insert_count.sha to test the actual standard-library surfaces rather than relying only on e10 type-identity declarations.

- Linked-list probe: legacy CLI exits nonzero with E30010 for missing ownership signatures on generic list functions, E20003 for a borrow from an unknown expression, and E20004 for reading the length field from an unknown type. Arena CLI also exits nonzero before producing an ownership-gate verdict; the shadow comparison shows missing generic function/signature facts. No linked-list runtime behavior is established.
- Hash-map probe: both legacy and Arena paths reject قاموس_جديد, قاموس_أدرج, and قاموس_عدد with E20024 because these stdlib declarations have no registered implementation or ownership model.

Added a normal negative regression requiring these unsupported collection surfaces to be rejected explicitly. Final normal SRP-01 harness result is now **10 passed, 0 failed, 7 ignored**. The seven ignored runtime/known-regression cells remain **7 passed, 0 failed** from the immediately preceding run; the last code addition only added a normal negative test and did not alter runtime fixtures.

Collection classification at that historical snapshot: Array allocation/length/indexed set/get were executable on legacy and Arena; Array growth/insert/remove were explicitly unsupported. The later array sections supersede that state: growth and numeric insert/remove are now supported and tested; generic LinkedList remains blocked by ownership/signature/type propagation, and HashMap builtins remain explicitly unsupported. e10's Array/List/Map type identity tests remain semantic contracts only and must not be presented as proof of runtime implementations.


### 11.23 Nested enum-match control-flow defect and SIS fixture correction

A late full-runtime rerun exposed two E40001 MIR/NLL uninitialized-local diagnostics in the original Phase-A SIS source. The failing construct was isolated by reductions:

- Records + unit enum construction without branches: PASS.
- Two projected text-field moves, transaction construction, and arithmetic without branches: PASS; gate Accept and runtime output 1, 1, 21, 10, 21.
- The inventory if branch with the enum match removed: PASS.
- The enum match used as a standalone statement, with the inventory if retained separately: PASS; gate Accept and runtime output 1, 1, 1, 21, 7, 21.
- A minimal enum match nested inside an if, assigning an outer local: FAIL with two E40001 uninitialized-local diagnostics during MIR/NLL.

The main SIS fixture was updated to the passing standalone exhaustive-match form. The nested match-in-if form remains isolated as probes/nested_match_if_uninitialized.sha and is covered by a normal negative regression that requires E40001. A paired standalone-match control regression requires Gate Accept. This preserves the integrated real-world workload while ensuring the unsupported interaction remains visible rather than hidden.

The corrected main SIS run now reports Gate Accept, `uam_checked=2`, `moves_classified=2`, two checked Drop sites, six checked release/access sites, `dblfree_unanchored=0`, `drop_violation=0`, and `dblfree_violation=0`; full runtime output is `1, 1, 1, 21, 7, 21`.

Final SRP-01 harness results after adding the nested-match negative/control pair: normal suite **12 passed, 0 failed, 7 ignored**; explicit ignored suite **7 passed, 0 failed**. The nested match defect is a real compiler control-flow/MIR validation issue, not a test-harness failure.

### 11.24 P01 simulated Banking Core — first serial slice

Added `tests/srp01/banking_core.sha` as an in-memory workload using synthetic account data. Its runtime scenario transfers 30 from balances 100/50, rejects replay of the request and a 200-unit overdraft attempt, and checks the resulting balances and debit/credit totals. The ignored local-runtime regression compiles, links, and executes the fixture, requiring output `70, 80, 150, 30, 30, 1, 2`. The normal gate regression requires an Accept verdict.

Important coverage limitation: the accepted gate report explicitly says **0 indexed stores checked** for this program, despite its indexed account-field writes. It also reports zero borrow and Move facts. Gate acceptance here is not evidence that these indexed writes were ownership-checked; the fixture currently supplies runtime behavior coverage only for this path. Preserve this as a validation gap and investigate MIR/store evidence separately before counting P01 as ownership coverage. No compiler code or ownership rules were changed.

The diagnostic trace [`SRP-01-INDEXED-STORE-TRACE-01.md`](./SRP-01-INDEXED-STORE-TRACE-01.md) confirms the cause: lowering emits an element-box handle and a projected field assignment, but does not record a `MirElementStoreFact` for that target shape. The gate's counter measures reachable recorded facts, not all indexed writes. No fix is applied pending review.

The paper-only evidence requirements and validation matrix are defined in [`SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md`](./SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md). This contract does not authorize implementation or change the current gate behavior.

The bounded source inventory of current `OwnershipForward` evidence channels, route differences, and detected versus undetected unavailable cases is in [`SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md`](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md). It records a baseline, not an exhaustive operation census.

The slice is serial and in-memory only. It does not validate persistence, crash recovery, concurrency, rollback after a mid-transfer failure, or production banking. After adding it, the full SRP-01 harness reports **14 passed, 0 failed, 7 ignored** normally and **7 passed, 0 failed** when the ignored local-runtime tests are run explicitly.

### 11.25 Nested-match-in-if reproducer closed as a false reject (measured 2026-11-10)

`AO-LEGACY-MATCH-EXHAUSTIVE-FALLTHROUGH-01` (#179) proved exhaustiveness of a closed builtin/enum match by canonical discriminants and replaced the phantom `Goto(merge)` after the last arm with `Unreachable`. That removed the merge path on which the maybe-uninit engines had been reading an arm-result temp that no path actually left unwritten — so the minimal reproducer `probes/nested_match_if_uninitialized.sha` (exhaustive `طابق` over a unit enum inside `اذا`, assigning the pre-initialized outer local `مسموح`) is now **accepted on both routes and prints `1`** (binary `c1ae4ccd`: legacy rc=0 verdict=Accept; arena rc=0 verdict=Accept; logs `.temp/regress/nestedif.legacy.log` / `.arena.log`).

The former regression cell pinned the old E40001; it has been **restated, not silenced**: `enum_match_inside_if_lowers_without_false_uninitialized_diagnostic` now requires success, zero E40001, `verdict=Accept`, and program output `1` on both routes. The maybe-uninit axis stays armed through the non-exhaustive counterpart in `tests/ao_nested_enum_fallthrough.rs::non_exhaustive_used_match_is_still_rejected_on_legacy` (still 2× E40001, rc=1). The §11.23 historical record above is preserved as the state at the time of writing.

### 11.26 P01 banking slice 2 — legacy region-namespace collision closed (measured 2026-11-10)

**Defect `AO-LEGACY-BORROW-REGION-VID-COLLISION-01`.**

While extending `banking_v2.sha` (a deposit performed through `&متحرك حساب`), the default legacy route rejected a legal program:

`[errorE40001] اختبار بقاء المنطقة فشل: '1' لا تعيش أطول من '48' (mutable borrow invariant (reverse) at block 31, stmt 3)`

The `--arena` route accepted the same source. Reduction produced a minimal pair, `probes/borrow_region_vid_early_local.sha` and `probes/borrow_region_vid_late_local.sha`, which are identical apart from two integer locals declared before the borrowed struct (and therefore the printed expression, `15` vs `18`). Measured before the repair: the early half was accepted, the late half was rejected with `'1' لا تعيش أطول من '<n>'`. The verdict depended only on local numbering, which ruled out every semantic explanation of the program.

**Root cause.** In `src/borrow_check.rs`, `generate_constraints_for_rvalue`, the `Rvalue::Borrow` arm derived both region ids from the wrong namespaces:

- the borrow's own region was `mir.borrows.len()` — a *count* used as a region vid, so any function with exactly one borrow produced vid `1`, which is the reserved `fn_body` universe (`0` = `'static`, `1` = `fn_body`, `2+` = parameters);
- the borrowed referent used the raw local id as its region vid, which could equal a reserved universal id or another borrow's id.

Because `BorrowKind::Mutable` also pushes the reverse invariant constraint (`borrow: borrowed`), a collision surfaced as a false liveness failure instead of a silent accept.

**Repair (namespace only).** Both ids are now re-based into the existential range and never derived from a count: `borrowed_region = num_universal + borrowed_local`, and `borrow_region = num_universal + num_locals + borrow_index`, where `borrow_index` is resolved by matching the borrow's recorded `Location` (`block`, `statement`). No ownership rule, diagnostic, or acceptance criterion was changed; the edit only stops two different universes from sharing a number. Per the standing constraint, this was possible without touching an ownership decision — so it did not require a separate decision entry.

**Measured after the repair** (binary built from this tree; logs `.temp/regress/`):

- both witness halves: legacy rc=0 `verdict=Accept`, arena rc=0 `verdict=Accept`, zero E40001 on both routes.
- `banking_v2.sha`: legacy rc=0 `verdict=Accept`, arena rc=0 `verdict=Accept`.
- gate evidence identical on both routes: `borrows_checked=2`, `uam_checked=1`, `moves_classified=1`, `borrows_classified=1`, `nll_checked=1`, `deref_store_checked=1`, `deref_store_violations=0`, `drop_gap=0`, `drop_violation=0`, `dblfree_gap=0`, `dblfree_violation=0`, `false_move=0`, `false_copy=0`.
- runtime output identical on both routes: `سالم, 85, 80, 165, 30, 30, 1, 2, 15`.
- chain unchanged: lib suite 2037 passed / 0 failed / 7 ignored; G2 canonical table byte-identical (146 rows, 137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 UNPARSED); G3 fresh 13 windows on 146 programs = 145/1, the single MISMATCH still `compiler/combined.sha`.

**Regression cells added.** `single_mutable_borrow_verdict_does_not_depend_on_local_numbering` runs both halves on both routes and requires success, zero E40001, a terminal Accept verdict, and `deref_store_checked=1` / `deref_store_violations=0` — i.e. it proves a real store through the mutable reference was checked, not an empty accept. Its ignored counterpart `single_mutable_borrow_runs_on_both_routes` executes both halves and requires `15` and `18`.

**P01 milestone-1 harness inventory** (this slice): normal run **21 passed / 0 failed / 12 ignored**; explicit ignored run **12 passed / 0 failed** in 61.3 s. The P01-specific cells are:

| Cell | Proves |
| --- | --- |
| `banking_v2_gate_carries_real_borrow_move_and_store_evidence` | both routes Accept `banking_v2.sha` with the full counter set quoted above (no Unavailable, no Reject) |
| `banking_v2_full_scenario_executes_on_both_routes` (ignored) | compile/link/run, exact output sequence on both routes |
| `banking_mutations_are_rejected_with_named_evidence` | two intentional violations are refused on both routes with a named witness, not a generic failure |
| `single_mutable_borrow_verdict_does_not_depend_on_local_numbering` | the defect above cannot return silently |
| `single_mutable_borrow_runs_on_both_routes` (ignored) | the two witness programs execute (`15`, `18`) |

**Targeted mutation results** (both routes, fresh CLI runs):

- `probes/banking_mut_uam_text_move.sha` — a client's name is moved into the stored record and then read again: rc≠0, `verdict=Reject`, witness `OGA-UAM-USE`.
- `probes/banking_mut_shared_ref_store.sha` — a balance field is written through a shared `&حساب`: rc≠0, `verdict=Reject`, witness `OGA-DEREF-STORE-SHARED-REF`.

Both mutations are pinned as required-reject cells, so a future widening of acceptance would fail the suite rather than silently pass.

**Capability matrix for `banking_v2.sha` in this slice:**

| Surface | Status |
| --- | --- |
| records, field projection, move of a field into a constructor, array literal of records, indexed field read, inclusive `لكل` loop, `طابق` over a unit enum, deposit through `&متحرك`, integer/text printing | ACCEPTED on both routes and executed |
| write through a shared `&T` | REFUSED BY DESIGN (named gate witness) |
| re-use of a moved text field | REFUSED BY DESIGN (named gate witness) |
| ownership evidence for indexed writes | **NOT ESTABLISHED** — both routes report `0 indexed stores checked` in `[GATE-OBL] OGA-ELEMENT-BORROW-CONFLICT`; runtime behaviour is covered, ownership checking of those writes is not (unchanged §11.24 gap) |
| borrow of a *boxed* aggregate array element (`&متحرك` into a slot holding an aggregate pointer) | REFUSED on both routes with no artifact emitted; inline scalar/`نص` element borrows remain ACCEPTED (`AO-ARENA-BOXED-ELEMENT-BORROW-01` cells) |
| persistence, crash recovery, concurrency, rollback after a mid-transfer failure | OUT OF SCOPE for the serial in-memory slice |

**Suite status.** The full workspace suite was run with `--no-fail-fast` (a plain `cargo test` stops at the first failing target and therefore cannot be used for a red-name comparison): **262 targets, 4383 passed, 17 failed, 46 ignored**. The failed test names are exactly the 17 names in `.temp/e18fix/red_names_baseline_17.txt` (set equality after stripping the target prefix) — no new red name appeared and no baseline name was silently dropped. Their causes are the previously classified type-system/mono/instrument items, not ownership: the visible one in this run is `c26_differential_validation::differential_certificate`, failing on its own classifier (`UNCLASSIFIED must be 0`, one `Unrecognized("UNRECOGNIZED: fn:main")` record).

**Disclosed residual — unanchored release sites.** `dblfree_violation=0` on both routes, but `dblfree_unanchored` differs: legacy `1` (`unknown-effective-value:1`, with `drop_sites_checked=8`, `dblfree_sites_checked=11`), arena `4` (`no-allocator-anchor:4`, with `drop_sites_checked=11`, `dblfree_sites_checked=14`). These counters describe released sites whose provenance model cannot anchor them; they are an evidence-scope asymmetry between the two lowering routes, not a runtime difference (output and exit status are identical). They must not be presented as violations, and must not be read as proof that those sites are safe.

**What this slice does not establish.** It does not certify memory safety, does not prove every indexed write is ownership-checked, and does not validate any persistence or recovery path. Absence of a crash is not treated as evidence of soundness.

### 11.27 P01 step 1 — indexed field store measured; the evidence track is isolated as a decision (2026-11-10)

The highest-priority P01 item was the documented evidence gap behind `0 indexed stores checked`. Before any code could be considered, the contract's semantic-control stage was measured on a new synthetic probe, `probes/indexed_field_store.sha`: one constant-index field write (`حسابات[0].رصيد = 42`), one loop-variable-index field write (`حسابات[فهرس].رصيد = حسابات[فهرس].رصيد + 5`), then reads of the updated field, a third element, a sibling field, and a sibling element.

| Observation | Legacy | Arena |
| --- | --- | --- |
| compile through MIR + gate | rc=0, `verdict=Accept` | rc=0, `verdict=Accept` |
| executed output | `47, 35, 0, 2` | `47, 35, 0, 2` |
| lowered shape | `shahin_array_element_box` + `Assign(temp[Field(1)], value)` | `shahin_array_element_box` + `Assign(temp[Deref, Field(1)], value)` |
| `element_store_facts` | `[]` | `[]` |
| `OGA-ELEMENT-BORROW-CONFLICT` | `0 indexed stores checked` | `0 indexed stores checked` |

The three `shahin_array_set` calls present in both dumps belong to the array-literal initialisation blocks, not to the two source-level field writes, and likewise produce no recorded fact. So the semantic control passes (the store is real, updates only the intended field, and both routes agree) while the ownership-evidence gap is re-confirmed on today's binary.

**Adjudication: this is not a one-line evidence fix, and it is not implemented here.** Attaching `MirElementStoreFact::Set` to the handle producer is unsound (the producer performs no assignment and may install a box), and incrementing the counter without a validated record would report an unchecked store as checked. A sound implementation needs a distinct evidence record (container, index, producer, handle, final store, field path, temporal state) plus independent reconciliation in the gate, and — under option B — recognized-but-unproven candidates must become `Unavailable`, which changes ownership verdicts. Per the standing rule, that position is stopped and isolated: [SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01](./SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01.md) records the measurement, the options (A shadow evidence with unchanged verdicts, B gate consumption with measured corpus delta, C defer), the recommended bounded slice, and the fact that corpus impact for B is **unmeasured** and must not be guessed.

**Regression cells.** `indexed_field_store_runs_with_the_documented_evidence_gap` (both routes) requires success, a terminal Accept, and keeps `0 indexed stores checked` and `element_store_facts: []` visible — a deliberate visibility pin that must be **restated, not relaxed**, when the evidence track lands. The ignored `indexed_field_store_executes_on_both_routes` requires the exact output `47, 35, 0, 2` on both routes. No compiler, MIR-schema, gate, or ownership-rule change was made in this step, so the chain measured in §11.26 (lib 2037/0/7, G2 byte-identical, G3 145/1, 17 red names = baseline) still describes this tree; only the SRP-01 target changed: **22 passed / 0 failed / 13 ignored** normally, **13 passed / 0 failed** when the ignored cells are run explicitly (64.3 s).

### 11.28 P01 Option A — bounded shadow evidence, no new gate authority (2026-11-10)

The owner subsequently authorized **Option A**. Both lowerers now emit a
separate `ProjectedFieldStoreFact`, and `--dump-projected-store-shadow` reconciles
it against shipping MIR after the gate has evaluated. The producer is not
mislabelled as an element Set, and no shadow result affects ownership verdicts.
The flag is explicitly incompatible with `--compare` (which runs no ownership
chain). Option B gate consumption remains a separate, unapproved decision.

**Identity, not coordinates.** The real loop probe exposed block renumbering
between lowering and shipping MIR (store block 11 became block 10). The reporter
now requires unique whole-function matches for the handle producer and exact
handle/field-path store; original locations are breadcrumbs. Independent
box/handle/get-result inventory exposes unrecorded field stores, including
simple copy/cast/borrow aliases. Duplicate or ambiguous records cannot validate.
The supported identity slice and conservative unavailable reasons are specified
in [the Option A decision and measurement ledger](./SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01.md#6-authorized-option-a-implementation-and-boundaries).

| Program | Legacy facts / validated / derived | Arena facts / validated / derived | Unavailable / orphan sites / orphan facts |
| --- | --- | --- | --- |
| `banking_core.sha` | 6 / 6 / 6 | 6 / 6 / 6 | 0 / 0 / 0 on each route |
| `banking_v2.sha` | 4 / 4 / 4 | 4 / 4 / 4 | 0 / 0 / 0 on each route |
| `probes/indexed_field_store.sha` | 2 / 2 / 2 | 2 / 2 / 2 | 0 / 0 / 0 on each route |

**Measured authority invariance.** Binary
`289f5ce8824be9b97c903634d5a75e27b6fcb041edde8c14f62a5b355327fe49`,
149 programs × two routes = 298 rows, of which 252 reach the gate and 46 stop
before it. Collected `[GATE-`/`[NLL-` lines are identical against the
pre-relocation-repair baseline and with shadow off/on; flag exit differences=0.
That baseline already contained partial Option A, not a pristine pre-A binary.
The 146 canonical programs alone recognize zero positive shadow sites among
those reaching the gate; the three SRP programs are essential positive coverage.

**Regression and runtime.** SRP01 normal run: **44 passed / 0 failed / 13
ignored**; explicit ignored run: **13 passed / 0 failed** (63.87 s). The 20
`shadow_review` tests include corrupted evidence links, unavailable effects and
control flow, orphans, relocation, duplicate records, read-only determinism and
six concrete false-validation witnesses found and fixed during two reviews.
The final two (index consumption and nested-container projected extraction)
were reproduced as failing tests before repair; the interrupted full-suite
attempt was stopped before changing source and is not a completed measurement.
The runtime probe still produces `47, 35, 0, 2` on both routes (two static
field-store sites, four dynamic writes because the loop range is inclusive).
Its visibility pin was renamed to
`indexed_field_store_has_shadow_evidence_but_no_new_gate_authority`; it retains
`element_store_facts: []` and **`0 indexed stores checked`** and adds exact shadow
counters plus gate flag-invariance assertions.

**Chain.** G2 remains byte-identical: 137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0
UNPARSED (semantic parity, not ownership parity). On the final `289f5ce8...`
binary, G3 measured all 13 fresh windows: 146 unique programs, 145 MATCH /
1 MISMATCH, every window file byte-identical to its saved baseline. The sole
mismatch remains `compiler/combined.sha` (Legacy CODEGEN-LLC failure / Arena
CLEAN-RUN). The complete serial Cargo surface measured **262 result groups:
4406 passed / 17 failed / 47 ignored**, including library 2037/0/7. The primary
runner covers library + 255 integration targets; the subsequent supplement
covers five binary targets + doctests. All 262 raw logs were independently
recounted and all 17 complete `target::test` red identities exactly match the
baseline: no new or removed name. Source fingerprints (36,072 recorded files)
and the final compiler hash remained unchanged. The increase from §11.26 is
23 passing cells and one ignored cell, matching the SRP01 inventory change
from 21/0/12 to 44/0/13. No interrupted or partial sweep is counted as complete.
Evidence: `.temp/regress/projected_shadow/full_suite_summary.json`, `suite/`,
`supplement/` (preceding measurements in `pre_review2/`).

**Boundary.** `validated` means bounded identity reconciliation, **not Proven
Safe**. Borrow overlap, bounds, layout, allocation provenance, lazy box
installation effects, full aliases/FFI/interprocedural effects are not proved.
The gate still has no authoritative indexed-field-store check for this shape;
Option A closes shadow visibility and identity linkage, not the ownership-safety
gap. No NLL redesign, weakened diagnostic, ownership-rule change, or safety
certification is included.

---

### 11.29 #186 AO-CONDITIONAL-MOVE-FALSE-PATH-LEAK-01 — conditional-move false-path leak closed (measured 2026-11-11)

**Defect.** A whole-value `Move` of an owned `نص` (Str) local inside one
`SwitchInt` arm consumed the original allocation on the taken path, but the
bypass (false) arm — where the move never executes — had no `Drop` of the
original slot. The original 8-byte text allocation leaked on the false path.
Pre-repair tracked-memory witness on compiler
`289f5ce8824be9b97c903634d5a75e27b6fcb041edde8c14f62a5b355327fe49`:
`whole_text_conditional_move` live bytes `[0, 8, 8]` on **both** routes;
`no_move_control` `[0, 0, 0]` on both routes.

**Repair (bounded, purely additive).** Complete the *existing* last-use drop
scheduler at the dead bypass edge; do not replace NLL, add an ownership rule,
or change any gate verdict/check. Two functions were added to `src/nll.rs`
(163 lines, `2257–2419`) plus 10 regression tests (269 lines, `3142–3410`);
`diff` against the pre-repair snapshot `nll_before.rs` is **432 added / 0
removed**, and the only `DBG` strings in the file (`SHAHIN_NLL_DBG`,
`SHAHIN_CAND_DBG`) pre-exist in the snapshot — no temporary scaffolding was
introduced.

- `is_conditional_text_move_owner` (nll.rs:2265) admits only a non-parameter
  owned local of type `Str` with a single fresh literal definition and an
  actual whole `Move`; it retains the existing alias / view / consuming-call
  exemptions (`transfers_owned_value_into_destination`,
  `consumed_by_consuming_allocator`, `call_result_aliases_array_argument`) and
  excludes redefinitions, borrowed referents, and partial/projection ownership.
- `complete_conditional_text_move_drops` (nll.rs:2361) requires a `SwitchInt`
  fork with a live and a dead successor for that local under the *existing*
  liveness, requires definite initialization before the fork (a `MaybeInit`
  slot is never guessed initialized), and splits the dead edge into an appended
  `Drop(local)` + `Goto(original_target)` block. Destruction is never placed
  before the branching decision or at a shared target.

**Wiring.** The completion is the final statement of the shipping scheduler
`pub fn insert_automatic_drops` (nll.rs:1959), invoked at nll.rs:2257 immediately
after `mir.apply_statement_remap(&remap)` (2256), so all existing statement and
fact anchors are preserved and no existing instruction moves. `insert_automatic_drops`
runs on the shipping lowering path (`ast_to_mir.rs:1117`, `main.rs:1689`); the
paired-runtime memory measurement below confirms both routes are affected. The
repair uses `mir.build_cfg()` (the `ControlFlowGraph`, which does **not** compute
dominators), so it is independent of the latent `MirCfg::intersect` defect
registered below.

**Post-repair evidence (compiler `b5cdeb9ff9881a6bc2e2c22cc36cb1bfd1b68ce610bd30ad7228de8cb3670c84`, source frozen).**
8 paired IR rows + 4 runtime-execution rows + 4 tracked-memory rows; 0 negative
programs executed; `memory_all_zero = true`; every memory row `prediction_match = true`
against the pre-registered prediction `[0,0,0]`.

| Case | Route | Live bytes before | Live bytes after | Runtime output (exact) |
| --- | --- | --- | --- | --- |
| `whole_text_conditional_move` | legacy | `[0, 8, 8]` | `[0, 0, 0]` | `17` / `payload` / `17` |
| `whole_text_conditional_move` | arena | `[0, 8, 8]` | `[0, 0, 0]` | `17` / `payload` / `17` |
| `no_move_control` | legacy | `[0, 0, 0]` | `[0, 0, 0]` | `payload` / `payload` / `payload` |
| `no_move_control` | arena | `[0, 0, 0]` | `[0, 0, 0]` | `payload` / `payload` / `payload` |

Both positives retain terminal `Accept` and `program_exit = 0` on both routes.
The negative use-after-move and `MaybeInit` refusals remain (the gate/drop
elaboration still reject unsupported shapes; no diagnostic was suppressed), and
neither negative was executed. Tracked-memory delta is a runtime allocation
measurement only — **not** ASan and **not** a general safety proof.

**Unit regression (10/10).** `conditional_move_bypass_*`: false path destroys the
original once; shared target and fact anchors preserved; idempotent after
elaboration; two-move arms not split; no destruction before a join read;
`MaybeInit` is not permission to release a slot; borrowed referents excluded;
partial aggregate ownership excluded; redefinitions/aliases/parameters excluded;
switch targets deduplicated. Library `2047 / 0 / 7` (= 2037 baseline + these 10).

**Targeted chain (frozen, 5/5 complete).** `2110 passed / 0 failed / 21 ignored`,
no red names: lib `2047/0/7`, conditional_ir `5/0/1`, conditional_memory `1/0/0`,
srp01 `44/0/13`, srp01_runtime `13/0/0`. Source fingerprint and binary hash
unchanged between targets. Evidence: `targeted/summary.json`, `targeted/freeze.json`.

**G2 (canonical semantic parity).** Byte-identical to the 146-row baseline:
`137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 UNPARSED`, freshly measured on
`b5cdeb9f…` (115.95 s). This is semantic parity, not ownership parity.
Evidence: `parity/g2_summary.json`, `parity/g2_final.tsv`.

**G3 (paired runtime).** All 13 fresh windows measured on `b5cdeb9f…` (650.81 s):
146 unique programs, `145 MATCH / 1 MISMATCH`, and **every window file
byte-identical to its saved baseline** (13/13). The sole mismatch remains
`compiler/combined.sha` (Legacy `CODEGEN-LLC` failure rc=1 / Arena `CLEAN-RUN`
rc=0) — unchanged from §11.28, not introduced by this repair. Evidence:
`parity/g3_summary.json`, `parity/g3_final/`, `parity/g3.log`
(`ALL WINDOWS DONE (every window freshly measured)`).

**Full suite (red-identity, frozen).** `262 / 262` targets complete on the same
binary `b5cdeb9f…`: `4418 passed / 17 failed / 48 ignored`, lib `2047 / 0 / 7`.
The 17 red names are **set-identical to the 17-name baseline**
(`.temp/e18fix/red_names_baseline_17.txt`): `new_red = []`, `removed_red = []` —
#186 introduced no new failure and removed none. `source_unchanged = true`; the
frozen chain asserted the source fingerprint and binary hash before/after every
target, completeness, `failed == len(red_names)`, and `rc == (101 if failed else 0)`,
and exited 0. The 17 remain the known-open type-system / monomorphization /
instrument families (e16, e18 recursion, e3 bool-and, mfc, golden, c26,
element-join), unchanged from §11.28. Evidence: `suite/summary.json`,
`suite/freeze.json`, `chain_suite.log`.

**Latent defect registered as a separate decision (NOT fixed in #186).**
`AO-MIRCFG-INTERSECT-NONMIN-ENTRY-HANG-01`: `MirCfg::intersect` (src/mir_cfg.rs:~193)
compares **raw block ids** as if they were Cooper–Harvey–Waterman postorder
numbers, with `idom[entry] = entry`. When the entry block id is not the minimum,
`intersect` can reach a non-decreasing fixed point and spin forever (observed as
a >300 s hang in a #186 fixture that set `mir.entry = 3`). It is **latent on the
shipping corpus** (the common lowering path creates the entry first → id 0, and
the full suite is green), but `mir.entry` is assigned from a variable at many
sites, so a non-minimal entry is possible in principle — a robustness/DoS risk on
hand-built or future MIR, not a current corpus verdict defect. Because dominators
are consumed by `borrow_check` / `drop_elaboration` / must-init, the fix
(true postorder numbering, or a fail-closed non-decreasing-step guard) is
rule-touching and requires its own decision plus a fresh G2/G3/full-suite
re-measurement. The #186 unit test was redesigned to keep `mir.entry = 0` (a
forward diamond) so it still proves "MaybeInit is not permission to release a
slot" without triggering the latent bug. Full note:
`.temp/regress/mircfg_intersect_defect.md`.

**Boundary.** This closes a measured false-path allocation leak for the bounded
whole-text conditional-move shape on both routes. It is **not** a safety
certification, does not enable indexed-store Option B (still unapproved), does
not change any ownership rule or gate authority, and does not generalize to
borrowed, partial, redefined, or alias-owned roots. The `MirCfg::intersect`
robustness defect remains open as a separate decision.

### 11.30 SH-UNIFICATION-01 Stage 0b — measurement instrument upgraded to the shipping path (measured 2026-11-12)

**Scope.** Instrument upgrade ONLY (owner authorization 2026-11-11 "ترقية أداة
القياس أولاً", sub-items أ–هـ). The PARITY-V2 canonical encoders were promoted
from the test-only harness to a production module `src/parity_observable.rs`, and
the shipping driver emits its own full Observable contract behind the inert
`--dump-observable <path>` flag at both gate points (legacy + arena), after
`OwnershipForward::evaluate` and before `match report.verdict`. **No ownership /
gate / NLL / drop rule change, no semantic-authority change, no verdict change.**
This is observability: it decides nothing and gates nothing. Arena is **not**
ratified; the default route remains legacy.

**Delivered slices.**
- *Slice 1* — production module + inert flag + emitter; 7/7 unit cells; the
  re-pointed `sh_unification_01_parity_v2` test 15/15 with every `assert_ne`/`assert!`
  preserved (no weakening).
- *Slice 2* — CLI oracle on W1–W6 under frozen binaries: T1′ (verdict == `[GATE-REPORT]`)
  10/10, T2′ (stats byte-identical) 10/10, T3′ (drop/move records after terminal-stmt
  normalization) 10/10, T9 (flag-absent == pre-slice1) 14/14, T9add 14/14. Two
  instrument corrections proven: build non-determinism (hash equality dropped as a
  fidelity criterion → output-diff) and arena stdout non-determinism (unordered
  `[UNSUPPORTED:]`/`[UNCLASSIFIED:]` blocks → line-multiset identity).
- *Slice 3a/3b* — `parity_compare` bin + CLI driver; full Observable contract on the
  146-program corpus: 123 gate-reaching, **16 MATCH / 107 CONTRACT-DIFF / 23
  NOT-OBSERVED / 0 VERDICT-SPLIT**, **T8 zero-artifact = true**, **0 ownership-fact
  (move/borrow/drop) divergence**. Positive control W2 (`gate_reject_double_release.sha`,
  legacy Reject / arena Accept) proves the comparator detects a split (exit 1).
- *Slice 3c* — full-suite + G3 re-measurement on the post-fix tree (below).

**INV-14 incident (§9 stop #2, fixed not weakened).** Slice 1's promotion left
`parity_observable.rs:880/885` using the explicit path `crate::semantic_arena::TypeId(...)`,
tripping the INV-14 textual scan (18th red vs the 17-baseline; architecture 34/1).
Fixed to the imported bare `TypeId(...)` (same type, pure name resolution,
behavior-preserving; consistent with the module's `canonical_type(ty: TypeId)`
signatures). New source sha256 `54114746…` (pre-fix `061b48c3…` backed up).
`cargo test --test architecture` = **35/0**, `inv14_canonical_public_type_identity` green.
INV-14 was **not** weakened.

**T7 — full suite red-name identity (PASS).** 256 targets, **4198 green / 17 red /
43 ignored**, lib **2054/0/7** (= 2047 baseline + 7 parity_observable cells),
architecture 35/0, 9 FAILED targets. Red-name set **== 17-baseline**: `new_red=[]`,
`removed_red=[]`. The +35 green delta vs the pre-fix run (4163→4198) is fully
explained: the runner sums green only from `ok` targets, and pre-fix architecture
FAILED so its cells were uncounted. The 17 remain type-system / monomorphization /
instrument families — **zero ownership**. Evidence: `suite3c_runner.log`,
`red_names_slice3c.txt`, `inv14fix/T7_result.txt`.

**G3 — paired runtime, 13 fresh windows (PASS, byte-identical).** Sweep start epoch
1794482756; #120/#122 freshness guards enforced (no stale `_000_146`). **146 rows,
145 MATCH / 1 MISMATCH**; sole mismatch `compiler/combined.sha` (legacy CODEGEN-LLC
rc=1 / arena CLEAN-RUN rc=0), unchanged from §11.28/§11.29. **13/13 window files
byte-identical to baseline `g3_post/`**, and `ALL_ROWS.txt` byte-identical to
`g3_final_tally.tsv`. Evidence: `g3_post3c/` (`STAGE0_CLOSURE.md`, `tranche_*.log`
`ALL WINDOWS DONE`, `ALL_ROWS.txt`).

**Three-axis reconciliation (owner limits applied — these agree on the VERDICT axis only).**
G2 semantic (ownership **RUN**) = 137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 split;
G3 runtime = 145/1; Observable contract = 0 verdict split on 123 gate-reaching.
None of these establishes ownership parity, coverage completeness, or codegen parity.
Specifically: (1) G2 does not prove ownership parity (ownership run); (2) `0
ownership-fact divergence` means the *observed* facts match, not that every operation
that should produce a fact is represented; (3) `16/107/23` is **not** "full parity" —
the 107 "benign" label stays backed by its classification + evidence, and NOT-OBSERVED
means the measurement obtained no evidence (pre-gate failure), not agreement. **W2 is
OUTSIDE the 146 corpus** (verified: absent from `corpus_names.txt`); the corpus 0-split
does not cover the double-release shape.

**Open findings carried forward (independent, gated — NOT closed by Stage 0).**
Owner final order 2026-11-12: Stage 0 → **#20** MirCfg::intersect correctness
investigation (dominators underpin borrow_check/drop_elaboration/must-init/element-store;
prove vs an independent reference across CFGs/block orders/non-zero entry; no speculative
fix) → **#21** Option B evidence contract (paper only, after CFG assumptions are fixed) →
**#18/#19/#22** Arena blockers. Three independent Arena blockers, never merged:
**W2** (#18, dblfree verdict split), **ast.sha** (#19, arena lowers 0 module functions vs
legacy 4 → part of the program never enters analysis), **Arena lvalue** (#22,
`array[i].field=value` lowers differently with runtime output `42,7,2` legacy vs `1,7,2`
arena, both Accept/0-checked — a semantic-parity/correctness finding, **independent of
Option B**; fixing provenance does not fix behavior). Indexed stores are **two distinct
gaps**: `array[i]=value` records `Set` and is checked (inspected shape); `array[i].field=value`
records no fact → vacuous `Satisfied` (`ownership_gate.rs:5926` skips empty-fact functions);
structural mutation is partial. Goal reframed: **SemanticArena = Correct + Complete
Evidence + Deterministic + Single Authority**, not merely `Accept`.

**Boundary.** Stage 0b upgrades the *measurement instrument* and re-measures the
baseline; it changes no compiler semantics and certifies nothing. "Zero ownership
errors" (the 17 reds contain none) is **not** "completeness of ownership coverage."
No migration, no Legacy retirement, no ratification, and no v2.4 signature before the
blockers and remaining stage requirements close (no signature before G7). Evidence root:
`.temp/regress/instrument_upgrade/`; pre-reg
`SH-UNIFICATION-01-STAGE-0B-INSTRUMENT-PREREG-2026-11-11.md`; roadmap
`SH-UNIFICATION-01-ONE-PATH-ENGINE-PLAN.md` §6.

### 11.31 #20 MirCfg repair verified + #24 consumer defects proven (measured 2026-11-12; reconstructed 2026-11-13)

> **Restoration note.** The original §11.31 text was lost in the 2026-11-13 tree
> restoration (uncommitted). Reconstructed here verbatim-in-substance from the frozen
> evidence in `.temp/regress/mircfg20/postrepair/`; every number below is measured and
> preserved, none assumed.

**#20 repair (frozen `src/mir_cfg.rs` `ed16dd51…`, pre-repair `ec45ef67…`).** Rank-based
intersect with progress assertions, full idom coverage, entry-backedge dominance frontier,
natural loops by predecessor closure per header (self-loops included), depth = distinct
headers, innermost = unique inclusion-minimal else None, deterministic ordering. Verified:
new permanent `tests/mir_cfg_reference.rs` **13/13** (independent set oracle + node-deletion
crosscheck; **1898/1898** legal cases MATCH on every axis); existing CFG tests **12/12**
unchanged; lib **2054/0/7**; shipping replay **298/298 MATCH** with production frozen.
Full chain on one frozen binary: **G2 137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 split,
byte-identical** (ownership RUN); **Observable 16 MATCH / 107 CONTRACT-DIFF /
23 NOT-OBSERVED**, old-vs-new **246/246 observed routes MATCH, zero contract drift**,
raw-only 20/20 MATCH; **G3 146 programs in 13 fresh windows, 145 MATCH / 1 MISMATCH
(combined.sha only), byte-identical**. An independent second review found no remaining
MirCfg defect. **#20 is NOT closed** — closure is gated on #24 below.

**#24 — two CFG consumer defects at backedge-to-entry (proven, 10/10 byte-identical
repeats, frozen provenance).** (1) `ownership_gate.rs` re-seeds the entry IN from the
function-initial state ALONE at THREE sites (`DblfreeState::analyze` ~2696 `self.clone()`;
`collect_pointee_aliases` ~4583 Origins seed; release evaluator ~4821 `seed_parameter`),
ignoring processed predecessor OUT states → a loop-carried double release through an entry
backedge/selfloop is invisible and the gate **false-ACCEPTS with full authority**.
(2) `memory_ssa.rs` entry phi `incoming` is filled from real CFG edges only, so the
live-on-entry initial version is unrepresentable (measured `has_initial=false`).
Two-stage pre-registered probe: stage 1 (partial authority) gave overall **Unavailable**
(non-materialized move table) — correctly NOT called false Accept; stage 2 (full synthetic
authority: raw-pointer Copy props, materialized empty move table) measured `linear_double`
Reject/Failed R1 checked=2, `linear_once` Accept, `nonentry_loop` Reject, **`entry_backedge`
ACCEPT (false)**, **`entry_selfloop` ACCEPT (false)**, memory `incoming=[(0,v2)]`
`has_initial=false`. **These are raw synthetic MIR witnesses, NOT a shipping-source false
Accept and NOT a runtime exploit.** The shipping corpus does contain entry backedges
(`combined.sha.arena.f17` 6→0, `f19` 7→0); the repeated-release effect there was NOT
measured pre-fix and is not claimed. Fix spec: seed = virtual start-path JOINed with
processed predecessor OUTs at entry too (Call normal-return-edge transforms and nonentry
unseeded-wait preserved); `Phi.live_on_entry: Option<MemoryVersion>` = Some(initial) only at
`cfg.entry`, no fake BlockId. **#24 blocks #20/#21 closure.** Evidence:
`postrepair/consumer_prereg.json`, `consumer_full_input_prereg.json`,
`consumer_full_input_results.txt`, `consumer_repeat_summary.json`.

### 11.32 #24 consumer fix implemented + full post-fix chain green; #24/#23/#20 closed (measured 2026-11-13)

**Fix (production, implemented directly — not copied from the credit-exhausted agent):**
- `src/ownership_gate.rs` (sha256 `81d7af39…`): all three entry-IN reseed sites now seed =
  virtual start-path JOINed with every processed predecessor OUT. Call normal-return-edge
  transforms (mint/forget/assign_whole/assign_partial) preserved; nonentry unseeded-wait
  preserved; site counters deduped (seen_sites). Merge semantics verified: DblfreeState
  powerset bit-OR, ReleaseState per-token bit-OR + pointee union, Origins BTreeSet extend;
  transfers constant-reset/monotone ⇒ terminating fixpoint via the existing changed-check;
  all three sites re-enqueue reachable successors including entry backedges.
- `src/memory_ssa.rs` (sha256 `79b6c7b2…`): `Phi.live_on_entry: Option<MemoryVersion>` =
  Some(initial_version) only at cfg.entry, no fake BlockId. Both in-file matchers use `..`,
  single constructor, no other exhaustive matcher in src.
- Frozen binary: `shahin.exe` `a6017f51…`, `parity_compare.exe` `ce5d90a3…` (rlib `8f666ffc…`
  rebuilt). `freeze_manifest.json` covers 36892 entries; later integrity re-check: 0 drift.

**New permanent regressions `tests/mir_cfg_entry_consumers.rs` (sha256 `6812f092…`): 9/9 green.**
The two former false-Accept witnesses now Reject: entry_backedge / entry_selfloop /
nonzero_entry_backedge (entry=1, dense ids) ⇒ Reject/Failed `DBLFREE-RELEASE-R1`. Controls
unchanged: linear_double Reject checked=2, linear_once Accept checked=1, nonentry_selfloop
Reject checked=1. No-over-reject control `entry_backedge_alloc_per_iteration_accepts` ⇒
Accept/Satisfied/0 violations. MemorySSA entry phi `live_on_entry=Some(MemoryVersion(0))` +
real backedge incoming; nonentry phi None. MirCfg dense-id contract preserved
(`blocks[i].id==i`; preds filter `to<num_blocks`); nonzero ENTRY tested with dense ids;
non-dense ids are a separate known limitation, not part of #24.

**Post-fix chain re-measured on one frozen binary (`postfix/`, `postrepair` baseline preserved):**

| Check | Result | Verdict |
|---|---|---|
| Existing CFG battery | 125/125 across 9 targets | unchanged |
| mir_cfg_reference | 13/13 | unchanged |
| cargo test --lib | 2054/0/7 | unchanged |
| G2 (146) | 137 AGREE/9 SAME_VERDICT_DIFF_SET/0, byte-identical, changed_rows=[] | ownership RUN (semantic axis) |
| Observable (146) | 16 MATCH/107 CONTRACT-DIFF/23 NOT-OBSERVED; old→new 246/246 MATCH, changed_routes=[]; raw-only 20 MATCH; 298 funcs 278 MATCH+20 ENCODING-ERROR | zero contract drift vs postrepair |
| G3 (146) | 145 MATCH/1 MISMATCH (combined.sha), byte-identical, 13 fresh windows | unchanged |
| Full suite | 258 targets, 4415 passed/17 failed/43 ignored; green_successful_targets=4220; added_red=[] removed_red=[] source_changes=[] | red set == 17-name baseline exactly |

`check_chain.py suite` EXIT=0 (asserts red==baseline and no source changes); normalized red
identity 17==17. The nine failing targets are the baseline red targets
(c26/e16/e18/e3/element_borrow_place/golden_test/mfc_a1/mfc_a2/mfc_a4). **No new red ⇒ no
over-rejection from the fix.**

**Doc-loss recovery:** the 2026-11-13 tree restoration had discarded 26 checkpoint-committed
docs beyond the plan/ledger. All recovered byte-exact from git checkpoint `8a1e2de8`
(2026-11-10), including the four Option B source docs
(TRACE-01/CONTRACT-01/INVENTORY-01/DECISION-01). No dangling links remain in plan/ledger.
Six SH-OWNSEC-S6 `.runstdout` files are legitimately empty (match checkpoint).

**Claim limits (binding, never collapse):** G2 ownership RUN ⇒ 137/9/0 does not prove
ownership parity. Zero observed contract drift ≠ ownership-coverage completeness (no census).
23 NOT-OBSERVED = evidence not obtained (pre-gate failure), not agreement. #24 witnesses are
raw synthetic MIR; no shipping-source false Accept and no runtime exploit claimed; the
repeated-release effect at combined.sha entry backedges was not measured. The green suite is a
no-regression comparison, not a safety certification; the 17 baseline reds are unresolved by
this slice. SRP-01 is not a safety certificate.

**Closure:** #24 (both defects fixed and verified), #23 (chain re-run green), #20 (MirCfg
correct reference+shipping+consumers fixed+full chain) — **CLOSED**. #21 (Option B paper
contract) now unblocked; it builds on the existing Option A schema (`ProjectedFieldStoreFact`,
shadow, no verdict authority, implemented 2026-11-10). No implementation and no schema/gate
change before separate authorization. #18/#19/#22 remain blocked by #21. Evidence:
`postfix/freeze_manifest.json`, `postfix/g2/summary.json`, `postfix/observable_summary.json`,
`postfix/corpus/summary.json`, `postfix/g3/summary.json`, `postfix/suite_summary.json`,
`postfix/suite/`, `postfix/red_names_postfix.txt`, `postfix/check_chain.py`.

### 11.33 #21 Option B bounded paper contract delivered (2026-11-13, no implementation)

Deliverable: [SRP-01-INDEXED-STORE-OPTION-B-CONTRACT-01](./SRP-01-INDEXED-STORE-OPTION-B-CONTRACT-01.md)
(388 lines, paper-only). It separates the three owner-mandated indexed-write forms and builds on
the **existing Option A** `ProjectedFieldStoreFact` shadow schema (DECISION-01 §6, implemented
2026-11-10) rather than re-deriving it:

- **Form 1** `array[i]=value`: `Set` fact checked for the inspected branch; nested `array[i][j]`
  (Legacy descriptor-temporary fact lacks outer lineage / Arena `AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE`),
  `مصفوفة_عين`, and literal-init `shahin_array_set` record no `Set` fact.
- **Form 2** `array[i].field=value`: no complete proof chain on either route; hollow `Satisfied`
  at the current anchor `src/ownership_gate.rs:5933` (`element_store_facts.is_empty() &&
  borrows.is_empty() → continue`).
- **Form 3** structural mutation: push checked, free fail-closed, `كبر/أدرج/أزل` E20024, rest
  unproven; handle/element relationship validity across growth/insert/remove/realloc not represented.

The contract fixes: normative outcomes (Proven Safe/Violation/Unavailable/Not Applicable);
per-form gate consumption; fail-closed + census rules closing the hollow `Satisfied`; schema
linkage extending Option A; a 22-case adversarial matrix (B1–B22) extending CONTRACT-01 §7; a
**pre-registered, unmeasured** corpus acceptance-delta plan (shadow-first, classify every delta,
owner review before activation); the explicit **#22 boundary** (Arena lvalue `42,7,2` vs `1,7,2`
is a separate semantic-parity finding, NOT Option B; a provenance fix does not fix behavior);
acceptance criteria for a separately authorized implementation; and binding claim limits.

Verified: all internal doc links resolve; every cited diagnostic
(`AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE`, `AO-ARENA-ELEMENT-MUTATION-PLACE`, E20024,
`shahin_array_push_move`/`set_owned`) exists in the current codebase. **No compiler, MIR schema,
gate, ownership rule, runtime, or test was changed.** #21 paper deliverable complete;
implementation requires separate authorization. #18/#19/#22 remain independent findings blocked
by #21. The four Option B source docs were recovered byte-exact from checkpoint `8a1e2de8`
(see §11.32 doc-loss recovery).

### 11.34 #18 AO-ARENA-FN-NAME-UNSANITIZED-01 — W2 double-release verdict split closed; full chain green (measured 2026-11-13)

Defect doc: [AO-ARENA-FN-NAME-UNSANITIZED-01](./AO-ARENA-FN-NAME-UNSANITIZED-01.md). Track #18
(W2), the first of the three independent Arena adoption blockers named in the owner's Stage-0
review (2026-11-12). **Root cause (measured, not speculative):** `arena_to_mir.rs::lower_function`
left the plain user-function MIR definition name **raw** in Arabic (`ك`) while every call site
sanitizes it (`w_x643`). The gate keys interprocedural release summaries by `func.name`
(`ownership_gate.rs:5486`) and looks them up by the call symbol (`:5413`); the mismatch fell into
the `DBLFREE_UNANCHORED_UNKNOWN_CALLEE` branch (`:342/:5457`, "reported, not judged"), so the
callee's release was never propagated → **unsound Accept** of a genuine double-release on Arena
while Legacy correctly Rejected. Codegen re-sanitizes (`mir_to_ir::sanitize_name`), so the defect
lived **only in the MIR the gate consumes** — an evidence-completeness gap, not a runtime crash.

**Fix (producer-side, one line + comment, no rule weakened):** sanitize the non-main MIR name in
`lower_function` to match call sites and Legacy. The unchanged gate logic then sees the callee and
reaches the correct Reject. W2 witness `tests/gate_reject_double_release.sha`: both routes now
**Reject**, exit 1, `OGA-DBLFREE Failed`, U1+R1, **4 sites checked / 0 evidence gaps**, Arena gate
report byte-identical to Legacy, `unknown-callee=0`.

**Full chain re-measured on frozen binary `eec67255…` (no src edits during sweeps, no concurrent cargo):**

| Stage | Result |
| --- | --- |
| G2 semantic parity (ownership RUN) | 137 AGREE / 9 SAME_VERDICT_DIFF_SET, byte-identical, changed_rows=[] |
| G3 runtime parity (146, 13 windows) | 145 MATCH / 1 MISMATCH (combined.sha), byte-identical, changed_rows=[] |
| Full suite (258 integration targets) | 4417 passed cells / **17 red names set-identical to baseline** (added=[], removed=[]) / 43 ignored; source drift=0; binary==frozen |
| Observable contract (146, legacy↔arena) | **16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED byte-identical (histogram UNCHANGED)**; 0 gate-verdict changes; legacy observable byte-identical |
| Lib suite | 2055 passed / 0 failed / 7 ignored (baseline 2054 + 1 new producer pin) |

**Observable classification (the honest delta).** The pre-registered hypothesis that name-alignment
would move the legacy↔arena histogram is **refuted**: it stayed `{16,107,23}` and the
`compare_shipping.py` baseline assert passed unchanged (no restatement, no weakening).
`classify_observable_shift.py` found **5 section-transitions, all `CONTRACT-DIFF → CONTRACT-DIFF`**:
the opaque `function-set` mismatch was replaced by precise per-function `fn:<sanitized>:contract`
divergences (combined 20×, lexer_state 5×, span 4×, math 2×, شبكة 2×). Mechanism: before #18 the
name mismatch **skipped** per-function comparison; after #18 names align so it **runs** and reveals
previously-masked encoding differences — **more evidence (Complete Evidence), not a regression**.
`diagnostic.sha` is the 6th arena-artifact change but NOT a transition (its legacy↔arena section-set
is stable; its `function-set` divergence is a genuine residual structural difference). Binding
invariants all held: `into_verdict_split=[]`, `legacy_route_observable_drift=[]`, NOT-OBSERVED stable
23==23, `gate_verdict_changes=0`. Old-vs-new per-route (vs both `postrepair` and `postfix`): 246
pairs, 240 MATCH / 6 CONTRACT-DIFF, all 6 arena-only. `combined.sha` also shows the defect repaired
inside the corpus: arena `dblfree_unanchored 1→0`, `sites_checked 473→474`, obligation stays
`Satisfied`, verdict unchanged.

**Claim limits (owner discipline preserved).** This closes the W2 *verdict split* by restoring
evidence completeness; it is **not** a claim that Arena ownership coverage is complete («صفر أخطاء
ملكية» ≠ «اكتمال تغطية الملكية»), and **not** Arena ratification. No ownership rule weakened, no
diagnostic silenced, no assertion relaxed (INV-14: the full-shape `assert_ne!` in parity_v2 is
preserved; 8 defect pins restated to the corrected legacy-aligned contract, 2 tests added).
**#19 (ast.sha lowering completeness) and #22 (Arena lvalue `array[i].field` 42,7,2 vs 1,7,2)
remain open independent findings; #22 stays out of Option B.** CAUTION — OWNERSHIP/SECURITY NOT
PRODUCTION-READY remains in force.

### 11.35 إغلاق #19: دوال الوحدات المستوردة ومواضعها في Arena (2026-11-13)

وثيقة العيب: [AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01](./AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01.md)، خصوصًا §4.3–§5.1. إصلاح من جهة المنتج، بلا تغيير قاعدة ملكية: تحميل الوحدات بترتيب الاعتماد عبر محلّل المسارات المشترك، منع الدورات وتكرار الاستيراد الماسي، وتحويل تعريفاتها قبل البرنامج الرئيسي دون إعادة إضافة prelude. الشاهد ast.sha: بدل entry فارغ وحيد، تُنزّل Arena الدوال المستوردة الأربع نفسها التي يُنزلها Legacy. تُحذف نقطة الدخول الزائفة فقط حيث لا توجد جمل تنفيذية.

وجدت المراجعة نقصًا ثانيًا قبل الإغلاق: المصدر المستورد لم يكن مسجّلًا في SourceManager، فاختفى موضع تشخيصه. أُصلح بتمرير مدير المصادر المشترك وتسجيل كل مصدر قبل التحليل؛ تُحفظ هوية الملف ومواضعه عبر AST→Arena، ويعرض CLI مسار الملف المستورد. شاهد الاستيراد المتداخل يثبت السطر 2/العمود 12 مثل تشغيل الوحدة منفردة. سبعة اختبارات استيراد ناجحة؛ M5 يثبت الآن 23 ملفًا/سطرًا/عمودًا مستوردًا في ast_printer بدل تثبيت غيابها، مع حفظ محور الرموز والعدّ.

**السلسلة النهائية على `96e67421…` في `.temp/regress/w2_19_source_positions/`:** G2 ‏137/9 مطابق بايتًا ببايت (الملكية لا تُشغّل)؛ G3 ‏145/1 مطابق على 146 صفًا و13 نافذة جديدة؛ المجموعة **259 هدفًا / 4424 ناجحًا / 17 اسم فشل معروف مطابق للأساس / 43 متجاهلًا**، added=[] وremoved=[]؛ Lib ‏2055/0/7 (داخل عدّ المجموعة، لا يُضاف مرتين). لا تغيّر في 36892 بصمة مصدر؛ المترجم والمقارن مطابقان للتجميد النهائي.

**Observable وحدود القياس:** بقي المدرج 16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED. مقابل ما بعد #18: تغيّر عقدا ast وdiagnostic على Arena فقط بإضافة دوال span الأربع (عقودها مطابقة لتشغيلها منفردة)، وظهر عقد lexer Arena لأول مرة: 20 دالة، منها خمس مستوردة، دون تشخيص بوابة. مقابل ما قبل إصلاح المواضع: **247/247 MATCH**، دون تغير حكم أو توافر أو Legacy؛ 20 فحص CFG خام مطابق.

**استثناء معلن لا نتيجة خضراء مصطنعة:** شرط ثبات التوافر الحرفي الأصلي فشل لأن lexer كسب دليلًا؛ المقارنة الفاشلة وassert الأصلي محفوظان. قُبل هذا المكسب المحدد بعد نسبته إلى الإصلاح، بموجب تفويض القرار الهندسي، لا بتعطيل الشرط أو إسقاط الدليل. لم تُفقد أي مشاهدة ولم يظهر انقسام حكم جديد. بقاء 23 NOT-OBSERVED لا يثبت اكتمالًا: lexer Legacy ما زال غير مرصود. تعديل manifest الأول بأثر رجعي محفوظ بأثر تدقيقي (§4.3)؛ التجميد النهائي لا يحمل تعديلًا.

**حدود الإغلاق:** #19 مغلق للعيب المسمّى، لا لتغطية الملكية عالميًا. فجوة الاستيراد المتداخل في Legacy باقية ومثبتة (3 دوال على Arena مقابل 2 على Legacy)، و#22 يبقى مانعًا مستقلًا خارج Option B. لا تصديق Arena ولا تغيير حالة CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.

### 11.36 إغلاق #22: تكافؤ lvalue المفهرسة في Arena بالتحقق من الموجود (2026-11-14)

الشاهد التاريخي `42,7,2` مقابل `1,7,2` أُعيد قياسه على الثنائي المجمّد `96e67421…` وفي خمسة ثنائيات محفوظة أقدم: **المساران يطبعان `42,7,2` في كل ثنائي محفوظ**، ولا يوجد ثنائي محفوظ يعيد `1,7,2`. الشفرة الحالية تُنزّل `array[i].field` عبر `shahin_array_element_box` ومقبض مُنوَّع و`Assign[Deref,Field]`؛ لم يُؤلف #22 إصلاحًا إنتاجيًا مكررًا. مصفوفة الحدود المسجلة مسبقًا أثبتت تطابق scalar وloop (`47,35,0,2`، نهاية شاملة) وإجهاض OOB على المسارين، **دون انقسام دلالي بين تنفيذين**.

عزل القراءة/الكتابة فصل الفجوات المتبقية عن دلالة الكتابة: Arena يُنزّل كتابة الحقل النصي وحدها مع `element_box`، لكنه يرفض **قراءة** القيمة المملوكة المفهرسة بـ`AO-ARENA-INDEX-OWNED-VALUE-CONTEXT`؛ والمسار الحقلي المتداخل يرفض بـ`AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED`. استهلاك binding ثم قراءته مرفوض على المسارين، مع تباعد سطح تشخيص (`E30003` على Legacy مقابل MIR validation `used after move` على Arena). هذه مسارات مستقلة، لا إعادة فتح للشاهد العددي المسمّى.

**الحدود الملزمة:** كل صف منفَّذ ما زال `0 indexed stores checked`؛ لا إغلاق لفجوة أدلة الملكية ولا Option B (#21)، ولا تصديق Arena ولا توقيع G7. CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY قائمة. الموانع الثلاثة المستقلة التي سمّاها المالك (#18/#19/#22) مغلقة الآن بالقياس المحدود لكل منها؛ تنفيذ Option B يتطلب تصريحًا منفصلًا.

### 11.37 إغلاق #28: قراءة القيمة المملوكة المفهرسة في Arena — التصميم B بسلسلة كاملة خضراء (مقاس 2026-11-14)

وثيقة العيب: [AO-ARENA-INDEX-OWNED-VALUE-CONTEXT-01](./AO-ARENA-INDEX-OWNED-VALUE-CONTEXT-01.md). الفجوة التي فصلها عزل القراءة/الكتابة في §11.36: Arena ترفض **قراءة** حقل مملوكة مفهرسة `م[0].اسم` بـ`AO-ARENA-INDEX-OWNED-VALUE-CONTEXT` لأن ذراع الفهرسة لا تجد وجهة ربط للنسخة العميقة. الإصلاح موقع إنتاجي واحد في ذراع قراءة FieldAccess (`src/arena_to_mir.rs:7263-7300`): عندما يكون الكائن `IndexExpression` مباشرًا ونوع العنصر `Struct` يحتاج drop، يُعرض مؤقت هيكلي مستقل عبر `initializer_dest_hint` فتنسخ ذراع الفهرسة العنصر عميقًا عبر `shahin_array_get` (شكل Legacy نفسه) ويُقرأ الحقل من المالك المستقل. **التصميم A (القراءة عبر مقبض `element_box`) رُفض ببرهان كودي** لأن `place_type_id` في البوابة لا يحل عبر جذر Pointer/Ref (تخطيطات Struct فقط)، فلا تُسكّ توكنات جديدة لنتيجة القراءة — إصلاحه تغيير واسع في سطح الملكية لا #28 الأدنى. لا تغيير في nll ولا البوابة ولا backend ولا مسار الكتابة؛ كل شكل آخر يبقى fail-closed.

**الشهود على ثنائيين مجمّدين (release ‏`5cd68c3b…` ثم debug ‏`0f4929b5…`، نتائج متطابقة):** W1 قراءة نص/عدد `أ,7`، W2 تحكم غير needs-drop `1,7`، W3 كتابة ثم قراءة `ب` (المساران يتعايشان)، W4 قراءة مكررة `أ,أ` (**الحاوية لا تُستهلك**)، W7 خارج الحدود إجهاض rc3 على المسارين — كلها Accept وخرج متطابق وrc0 بلا فساد كومة. **ثلاث فجوات مستقلة سابقة مثبتة بالتحكم، ليست انحدارًا من #28:** #31 إسقاط نتيجة قراءة حقل نصي محمولة عبر الحلقة (عامة، [AO-ARENA-LOOP-FIELD-READ-DROP-01](./AO-ARENA-LOOP-FIELD-READ-DROP-01.md))، #32 false-Copy مشترك لربط قراءة مفهرسة باسم (واقعة Bind بلا ناقل، [AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01](./AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01.md)) ‹**أُعيد تكييفه في §11.39**: عيب قدرة (ناقل + نوع)، الإصلاح الأدنى مَدحوض ومَرودّ؛ الرفض عند lowering لا البوابة›، #29 المسار الحقلي المتداخل. قبل #28 كانت #31/#32 مرفوضتين عند lowering على Arena؛ بعده عند البوابة — كلا الحالتين fail-closed، **لا حكم مقبول تحرّك**.

**السلسلة الكاملة على التجميد الجديد في `.temp/regress/w2_28_read/chain/` (الأساس `w2_19_ast_fix`):** G2 ‏137/9 مطابق بايتًا ببايت وصفر صف متغير (الملكية لا تُشغّل)؛ G3 ‏145/1 مطابق بايتًا ببايت على 146 صفًا و13 نافذة جديدة (الانحراف الوحيد `combined.sha` ‏CODEGEN-LLC المسمّى)؛ المجموعة **259 هدفًا / 4424 ناجحًا / 43 متجاهلًا / 17 اسم فشل مطابق للأساس** (added=[] وremoved=[]، الأهداف التسعة الفاشلة نفسها بالاسم)؛ Lib ‏2055/0/7؛ Gate ‏211/211. لا تغيير في 36892 بصمة مصدر؛ الشحن مطابق للتجميد قبل وبعد.

**Observable وحدود القياس:** المدرج 16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED. مقابل ما قبل #19: ‏247/247 MATCH، صفر تغير حكم بوابة، صفر انزياح توافر، صفر انزياح بايت Legacy، ‏20/20 فحص CFG خام MATCH. **المقارنة المباشرة مع ما بعد #19 (قبل #28 مباشرة): 292/292 عقد json مطابقة بايتًا ببايت، وصفر تغير حكم.** ملفات mir العشرة المتأثرة أعيد ترتيب خريطة `struct_layouts` غير المرتبة فيها فقط — تحكم بالثنائي نفسه مرتين يثبت أنه ترتيب per-process (مطابقة متعدد-الأسطر، ومعيار البايت لـmir غير صالح).

**خطأان معلنَان في الأداة لا نتيجتان منتجيتان:** (1) take 1 للـobservable شُغّل من cwd خاطئ ففشلت استيرادات `compiler/span` النسبية للجذر في ast/diagnostic/lexer بـE20004 على المسارين — حُفظ في `corpus_take1_cwd_failed/` وأعيد القياس من جذر المستودع؛ (2) معيار البايت لـmir صحّح إلى متعدد-الأسطر بعد إثبات التحكم. النسبة نظيفة: الفرق الوحيد عن تجميد ما بعد #19 هو `src/arena_to_mir.rs`.

**حدود الإغلاق:** #28 مغلق للعيب المسمّى (قراءة حقل مملوكة مفهرسة مباشرة في سياق تعبير/طباعة تكافئ Legacy شكلًا وحكمًا وخرجًا)، **لا** لتغطية الملكية عالميًا («صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»). كل صف منفَّذ ما زال `0 indexed stores checked`؛ فجوة أدلة الملكية وOption B (#21) مفتوحان وتنفيذ Option B يتطلب تصريحًا منفصلًا. #29/#30/#31/#32 مستقلة ومفتوحة. لا تصديق Arena، لا تقاعد Legacy، لا توقيع v2.4 قبل G7. **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** قائمة.

### 11.38 إغلاق #31: إسقاط نتيجة قراءة حقل نصي محمولة عبر الحلقة في Arena — تعميم nll الفراغي بسلسلة كاملة خضراء (مقاس 2026-11-15)

وثيقة العيب: [AO-ARENA-LOOP-FIELD-READ-DROP-01](./AO-ARENA-LOOP-FIELD-READ-DROP-01.md). أول الفجوات المستقلة الثلاث التي فصلها #28 (§11.37) أُغلقت بالقياس المحدود. Arena كانت ترفض `OGA-DROP-MISSING-DROP` لنتيجة قراءة حقل `نص` مملوكة (strdup) محمولة عبر حلقة/فرع ومستهلكة باستدعاء فراغي (`اطبع`). **عام سابق لـ#28** مثبت بالتحكم غير المفهرس (`س.اسم` في الحلقة يرفض مماثلًا)، مستقل عن #29/#32. السبب الجذري بأربعة أدلة كودية+قياسية (تحقيق قراءة-فقط `INVESTIGATION_RESULTS.md`، ‏C1–C4 كلا المسارين `SHAHIN_NLL_DBG=1`): ‏`drop_scope_locals` يكنس روابط `define_var` المسماة فقط، وكنس العودة يستثني المؤقّت عبر `AO-ARENA-SWEEP-MUST-INIT-01` (مسار صفر-التكرار/الفرع الشقيق لا يهيّئه)، وفرع حدّ الـterminator في `nll.rs` كان يطابق `destination: Some((_, target))` **فقط** فيتخطى الاستدعاء الفراغي (`destination: None`)، وLegacy ينجو لأن مُخفِّضه يكنس كل محلّيات الكتلة. البوابة ترفض soundly (fail-closed) — الفجوة من جهة المنتج لا ائتمان زائد.

**الإصلاح موقع إنتاجي واحد أدنى** في `src/nll.rs` (فرع حدّ الـterminator، ~2052): تعميم نمط `Terminator::Call` ليربط حقل `target` (الموجود لكلا حالتي destination) بدل `destination: Some((_, target))`. كل مواقع البناء `target == destination.1` ⇒ حافظ للسلوك للقيمة-المُعادة، ويضيف حالة الفراغ المفقودة. كتلة الاستمرار صحيحة مساريًا (تُبلَغ فقط في التكرارات التي أنشأت المؤقّت). Legacy محمي بـ`already_dropped` + أن last_use لمؤقّتاته هو إسقاط المُخفِّض الداخلي. لا تعديل بوابة/مُخفِّض/قواعد ملكية/nll آخر؛ ليس تضعيفًا بل إضافة تدمير مفقود. **تحكّم integrity:** ‏`control_nll_delta.py` يثبت فرق nll.rs عن تجميد #28 == الموقع الواحد فقط (عكسه يعيد بصمة `f674b4e4…`)؛ رموز `live_out`/`complete_conditional_text_move_drops` في diff التراكمي عمل #28 سابق لا #31.

**الشهود على ثنائيين مجمّدين (debug `3da167d5…` ثم release `29e96e03…`، نتائج متطابقة):** C1 مستقيم Accept بإسقاط **واحد** (لا ازدواج، 4 مواقع)، C2 حلقة مفهرسة Accept (6 مواقع)، C3 حلقة **غير مفهرسة** Accept (الحالة العامة، 3 arena/2 legacy)، C4 فرع Accept (4 مواقع) — كلها `drop_violation=0`/`dblfree_violation=0`/`drop_gap=0` وخرج صحيح. W1–W8 بلا انحدار: W6 يتحول Accept على Arena مطابق Legacy، W5/W8 يبقيان رفضهما المستقل (#32/#29). 4 خلايا انحدار جديدة في `tests/arena_nll_partial_drop_coverage.rs` (الهدف 9 passed+1 ignored).

**السلسلة الكاملة على التجميد الجديد في `.temp/regress/w2_31_loop_drop/chain/` (الأساس `w2_19_ast_fix`):** G2 ‏137/9 مطابق بايتًا ببايت وصفر صف متغيّر؛ G3 ‏145/1 مطابق بايتًا ببايت على 146 صفًا و13 نافذة طازجة (`changed_rows=[]`، ‏`cmp` مستقل مطابق، الانحراف الوحيد `combined.sha` ‏CODEGEN-LLC المسمّى)؛ المجموعة **259 هدفًا / 4428 ناجحًا / 43 متجاهلًا / 17 اسم فشل مطابق للأساس** (added=[] وremoved=[]، الأهداف التسعة الفاشلة نفسها بالاسم، green_successful_targets=4233=4229+4)؛ Lib ‏2055/0/7؛ Gate ‏211/211 (`cargo test --lib ownership_gate`). لا تغيير في 36892 بصمة مصدر؛ الشحن مطابق للتجميد قبل وبعد.

**Observable والتحوّل المنسوب:** المدرج 16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED، صفر انزياح حكم/توفر/بايت Legacy، ‏20/20 CFG خام MATCH. مقابل ما بعد #28 مباشرة: ‏246 MATCH / 1 CONTRACT-DIFF — **تحوّل واحد منسوب لـ#31 بالبرنامج والرمز**: `diagnostic.sha` arena ‏`drop_violation 1→0`، ‏`OGA-DROP Failed→Satisfied`، ‏+1 `Drop(local 5)`، الحكم **Reject ثابت** بسبب رفض مستقل `OGA-DEREF-STORE-SHARED-REF`؛ legacy مطابق بايتًا. موثّق صفًا-بصف في `OBSERVABLE_ADJUDICATION.md`؛ لم يُعاد baselined بصمت.

**خطأان معلنَان في الأداة لا نتيجتان منتجيتان** (`chain/INSTRUMENT_NOTE.md`): (1) سائق G3 exited 1 لأن تأكده الأخير ضمّن مسار POSIX (`/a/wtd/…`) داخل `Path()` في Python على Windows — لا يحوّله MSYS2 (بعكس وسيط السكريبت المستقل) فـFileNotFoundError؛ القياس نفسه نجح (145/1) وأُعيد التحقق بـ`cmp` مستقل وصُحّح السائق إلى مسار Windows. (2) أول suite فسُد بتزامن سلسلتين: مدة المجموعة ~27 دقيقة تتجاوز سقف أداة الخلفية 10 دقائق، فـTaskStop أوقف السائق الأعلى **لكن طفل `run_suite.sh` بقي يتيمًا يعمل**، وأضاف إعادة إطلاق nohup سلسلة ثانية تشاركه `suite_runner.log` و`test-tmp` (496 done/2 ALL DONE/green 6173/ignored 75/red 18، باسمَي `e2e_execution_sweep` زائدَين من تصادم tmp و`mfc_a2` ناقص من سباق الاقتطاع). **رفضه حارس `len(done)==target_count`** فلم يُنشر رقم فاسد؛ عُزلت الأدلة (`*_CONCURRENCY_CORRUPTED.*`) وتأكد موت كل العمليات ثم أُعيد تشغيل suite واحدة معزولة نظيفة. الدرس: لا توقف+تعيد إطلاق suite طويلة؛ TaskStop لا يقتل شجرة أطفال MSYS2 بموثوقية.

**حدود الإغلاق:** #31 مغلق للعيب المسمّى (إسقاط نتيجة قراءة حقل نصي مملوكة محمولة عبر حلقة/فرع ومستهلكة باستدعاء فراغي)، **لا** لتغطية الملكية عالميًا («صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»). كل صف منفَّذ ما زال `0 indexed stores checked`؛ فجوة أدلة الملكية وOption B (#21) مفتوحان وتنفيذ Option B يتطلب تصريحًا منفصلًا. #29/#30/#32 مستقلة ومفتوحة (لم يمسّها #31). لا تصديق Arena، لا تقاعد Legacy، لا توقيع v2.4 قبل G7. **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** قائمة.

### 11.39 إعادة تكييف #32: ربط قراءة حقل مفهرس باسم — عيب قدرة (ناقل + نوع)، الإصلاح الأدنى مَدحوض ومَرودّ (مقاس 2026-11-15)

وثيقة العيب: [AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01](./AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01.md)؛ الحكم الكامل في `.temp/regress/w2_32_bind_fact/ADJUDICATION.md`. ثاني الفجوات المستقلة الثلاث التي فصلها #28 (§11.37). **هذه إعادة تكييف لا إغلاق** (كان #32 **عيب قدرة مفتوحًا** آنذاك؛ أُغلق بعد السلسلة في §11.40)، والإصلاح الأدنى المقترح (رفض واقعة Bind لقراءة الحقل المفهرس) **مَدحوض بالقياس ومَرودّ بالكامل**. الرفض fail-closed الحالي صحيح ويبقى؛ لم يُضعَف اختبار/بوابة/قاعدة ملكية.

**دحض H2 بالقياس (على `7f471ea7`، `verify_debug/`):** الشاهد `متغير س = م[0].اسم; اطبع(س)`. Legacy تحوّل إلى `gate=Accept` لكن **`stdout=["2417908612880"]`** (مؤشر كومة يُطبع كعدد) بدل `["أ"]` — **miscompile صامت**؛ Arena `gate=Reject` بـ`DBLFREE-RELEASE-R1` (نسخ سطحي لمؤقّت النتيجة + إسقاط مزدوج)، لا exe. كل الشهود الأخرى بلا تغيير (الضابط غير المفهرس Accept المسارين `["أ"]`، W1–W4/W6/W7/W8 كما هي). وفق القاعدة الملزمة («إن ظهر انحدار DBLFREE/أحمر/false-Move يُوقف الإصلاح ويُعاد النظر، لا يُضعَف اختبار/بوابة») ⇒ ردّ فوري.

**السبب الجذري الحقيقي (مثبت بـMIR لا تخمين):** قراءة الحقل تُنتج **مؤقّت نتيجة طازجًا** (local4، Str) بنسخ عميق من الحاوية (الحاوية لا تُستهلك — #28 صحيح). **ربط** `س = <المؤقّت الطازج>` هو **نقل ملكية** حقيقي لذلك المؤقّت أحادي المالك. فالسلطة **محقّة** في سكّ واقعة Bind، والناقل يجب أن **يخدمها بنقل local4 إلى `س`** (وإسقاط dropه) لا بنسخ سطحي. الناقل **يفشل**: `source_projection` (Arena) و`projected_move_place` (Legacy) يحاولان حسم أصل النقل كإسقاط من الحاوية (`م`+`[Index,Field]`) غير القابل للحسم لجذر مفهرس ⇒ Arena `MOVE-ORIGIN-GAP` عند lowering، Legacy لا سجل نقل ⇒ واقعة غير مخدومة ⇒ false-Copy بالبوابة. الرفضان fail-closed صحيحان.

**تصحيح §0.1 الملزم:** خلط التسجيل المسبق بين **قراءة الحقل** (نسخ عميق، الحاوية لا تُستهلك) و**ربط مؤقّت الناتج الطازج** (نقل حقيقي)، فرفض فرضية وثيقة العيب («توفير ناقل لواقعة Bind»). القياس عكس هذا: واقعة Bind صحيحة، والناقل لا يخدمها. رفض الواقعة (إصلاحي) أنتج نسخًا سطحيًا ⇒ double-free (Arena) وmiscompile مكشوف (Legacy). ضابط h1 (`3da167d5` قبل أي تعديل) يثبت أن عيب نوع Legacy (`س`=TypeId0) **سابق للإصلاح** وأن MIR Legacy لم يتغير — الإصلاح أزال فقط الواقعة غير المخدومة فقلب Reject→Accept وكشف miscompile كان مستورًا بالرفض.

**العيبان الحقيقيان (بنود عمل #32 المعاد تكييفه؛ أُنجز لهما تحقيق قراءة-فقط وتسجيل مسبق مجمّد قبل أي تنفيذ):** (أ) **الناقل — أصل النقل:** يجب نقل مؤقّت النتيجة المادّي (local4) إلى الربط وإسقاط dropه لا الإسقاط من الحاوية (`arena_to_mir.rs` ‏`consuming_transfer`/`source_projection` ‏~1457–1607؛ `ast_to_mir.rs` ‏`projected_move_place` ‏~3824–3854 / F-PMF3 ‏~3643–3669). (ب) **Legacy — استنتاج نوع الربط:** `متغير س = م[0].اسم` يستنتج Number(TypeId0) بدل Str (مؤكد بـh1 أنه سابق ومستقل عن واقعة النقل)؛ حتى مع (أ) يبقى Legacy يطبع المؤشر كعدد دون (ب). كلاهما مطلوب لقبول سليم؛ حتى ذلك الحين الرفض fail-closed صحيح ويبقى.

**التحقيق التالي أُنجز (قراءة-فقط، 2026-11-15؛ الفرضيات والعتبات مجمّدة):** التسجيل الكامل `.temp/regress/w2_32_bind_fact/CARRIER_TYPE_INVESTIGATION_PREREGISTRATION.md`. أثبت بالكود: (1) نقل المؤقّت ممثَّل في الإسقاط/التصفير (`drop_elaboration.rs:520`، `mir_to_ir.rs:3637`) وسجل `MirMoveRecord{place: مؤقّت, fact: Bind}` يطابق شروط البوابة (`collect_emitted_moves` 1869، المطابقة 6204، حضور FactId 6400)؛ (2) **لا** فحص `fact.root` مقابل `record.place` في مسار UAM (6174–6445)، وفحص use-after-move يعتمد `rec.place` ⇒ نقل المؤقّت لا يعلّم الحاوية منقولة؛ (3) فارق المسارين مفسَّر: Legacy يملك `consume_anonymous_owned_temp` (3538/4290) وArena لا يملكه عند الربط (5095) ⇒ الإسقاط المزدوج على Arena فقط في التجربة المَرودّة؛ (4) عيب النوع محدَّد: `infer_type_from_expression` 4433–4463 + `get_struct_name` 11135–11235 بلا ذراع `IndexExpression` ⇒ السقوط إلى `number_type()` 4814. النطاق المجمّد لأول شريحة: مضيف الربط فقط، كائن مفهرس بمستوى واحد، حقل غير Copy، مؤقّت أُنشئ في RHS نفسه؛ ما عدا ذلك يبقى fail-closed. **لم يُعدَّل أي ملف إنتاجي، ولم يُبنَ شيء**؛ الثنائي `c2ee478a…` كما هو، و#32 يبقى مفتوحًا حتى ثبوت (أ)+(ب) معًا بالقياس.

**تنفيذ (ب) وحده (مقاس 2026-11-15، ثنائي `527caf69…`):** التغيير موضعي في `infer_type_from_expression` (ذراع `FieldAccess` لكائن `IndexExpression` مباشر)، لا ناقل/بوابة/NLL/backend. **W5 Legacy بقي Reject** بالعلامتين نفسهما (`OGA-UAM-FALSE-COPY`+`OGA-MOVE-FALSE-COPY`)، لا exe، لكن **`س`=TypeId(7)=نص** بدل TypeId(0)؛ وجدول الإسقاط انتقل من `{4,3,1,0}` إلى `{3,2(س),1,0}` — إسقاط المؤقّت `local4` أُلغي عبر `consume_anonymous_owned_temp` القائم و`س` يُسقط مرة واحدة ⇒ مالك واحد، وهو الشكل الذي يحتاجه إصلاح (أ). **W5 Arena بلا تغيير** (`AO-ARENA-MOVE-ORIGIN-GAP` عند lowering، لا MIR/exe)، والضوابط `["أ"]`/`["أ","7"]`/`["أ","أ"]` كما هي. **لم يُمنح Accept للشاهد**، ولم يُضعَّف اختبار/بوابة؛ (أ) والسلسلة الكاملة خارج هذه الخطوة. القياس (سجل `type_only/run/results.json`).

**تنفيذ (أ) — ناقل المؤقّت في مضيف الربط (مقاس، ثنائي `76567582…`):** الواقعة تُخدم بنقل مؤقّت النتيجة نفسه: `indexed_field_read_binding_transfer` في Arena (مضيف `LetStatement` قبل `consuming_transfer`) و`indexed_field_read_binding_operand` في Legacy (`lower_variable` قبل `consume_anonymous_owned_temp`)، بسجل `MirMoveRecord{place: local_only(temp), fact: Bind}` و`Operand::Move(Str, local_only(temp))`، بشرط كائن `IndexExpression` مباشر ومؤقّت أُنشئ في RHS نفسه ومُنتَج بفعل `Rvalue::FieldAccess`. **W5 صار Accept على المسارين** بخرج `["أ"]`، و`false_copy=0`/`move_false_copy=0`/`drop_violation=0`/`dblfree_violation=0`/`drop_gap=0`، و`uam_checked=1`؛ الحاوية تبقى حية (`["أ","أ"]` بعد الربط)، والضوابط وW1/W4 بلا تغيير، والمؤقّت `local4` بلا إسقاط (مالك واحد). 5 أهداف اختبار (54 اختبارًا) rc=0. **السلسلة الكاملة (G2/G3/observable/suite/gate 211) نُفّذت بعدها واجتازت عتباتها ⇒ أُغلق #32 للعيب المسمّى في §11.40**، وحدود تغطية الملكية/Option B لم تتغير.

**الردّ والتحقق (تم، لا `git checkout` — الشجرة فيها تعديلات سابقة غير ملتزمة):** رُدّت المواقع الثلاثة إلى أصلها بدقة (`transfer_source.rs` كاملًا إلى 3-وسائط، بابا `semantic_arena.rs`، مستدعيا `semantic/mod.rs`)؛ `grep` لـ`duplicates_indexed_object_field|DuplicatedIndexedObjectField` في `src/` ⇒ صفر. إعادة بناء debug (`c2ee478a`) والتحقق السلوكي (`revert_check/`): W5 Legacy **Reject** `OGA-UAM-FALSE-COPY`+`OGA-MOVE-FALSE-COPY` لا exe ✓ مطابق h1؛ W5 Arena رفض عند lowering **`AO-ARENA-MOVE-ORIGIN-GAP`** لا exe ✓؛ الضابط غير المفهرس Accept المسارين `["أ"]` ✓؛ W1 Accept `["أ","7"]` ✓. الشجرة عادت إلى السلوك fail-closed السليم، لا انحدار.

**درس الأداة (ملزم):** H1 تحقّق أن القراءة نسخ عميق وأن الناقل مبوَّب بالواقعة، لكنه **لم يتحقق** أن رفض الواقعة يُنتج **مادّية ربط صحيحة** (نوع + جدول إسقاط). التسجيل المسبق + ضبط fix-vs-restate أمسكا الدحض عند مرحلة الشهود قبل السلسلة الكاملة — كما صُمّم بالضبط. لا يُقاس نجاح بـ«Accept» وحده: Accept بإخراج خاطئ ليس صحة (هدف المالك Correct + Complete Evidence + Deterministic + Single Authority، NOT just Accept).

**حدود الادعاء (ملزمة، لا تتغير):** إغلاق #32 **للعيب المسمّى** لا يُقرأ كإصلاح لتغطية الملكية («صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»). كل صف منفَّذ ما زال `0 indexed stores checked`؛ فجوة أدلة الملكية وOption B (#21) مفتوحان وتنفيذ Option B يتطلب تصريحًا منفصلًا. #29/#30 مستقلان مفتوحان؛ #32 ينضم إليهما كعيب قدرة مستقل (ناقل + نوع). لا تصديق Arena، لا تقاعد Legacy، لا توقيع v2.4 قبل G7. **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** قائمة. لم يُضعَف أي اختبار/بوابة/قاعدة ملكية؛ الإصلاح غير السليم رُدّ بالكامل.

### 11.40 إغلاق #32 للعيب المسمّى: اجتياز السلسلة المجمّدة (2026-11-15)

**السلسلة نُفّذت على ثنائي (أ)+(ب) `76567582…`** في `.temp/regress/w2_32_bind_fact/chain/`
(36892 بصمة مصدر، الأساس `w2_19_ast_fix`)، بأدوات #28 المثبتة ومسارَاتها المستبدلة فقط:

- **G2:** ‏146 صفًا، **137 AGREE / 9 SAME_VERDICT_DIFF_SET**، **بايت-متطابق**، `changed_rows=[]`.
- **G3:** ‏13 نافذة طازجة، **145 MATCH / 1 MISMATCH** (الانحراف المسمّى `combined.sha`
   ‏CODEGEN-LLC كما في الأساس)، **بايت-متطابق**، `changed_rows=[]`.
- **Observable:** ‏**16/107/23**، صفر gate-verdict change، صفر VERDICT-SPLIT، صفر NOT-OBSERVED
  drift، raw-only 20/20 MATCH، `legacy_byte_drift=[]`، والمصادر 36892 بلا تغيير.
  **مقابل التجميد المباشر السابق (#31): 250/250 ملف route JSON بايت-متطابق** (الفرق
  الوحيد `manifest.json`)؛ الانحراف الوحيد مقابل w2_19 هو `diagnostic.sha` arena
  (`drop_violation 1→0`) المنسوب إلى #31 في §11.38.
- **Suite:** ‏259 هدفًا / **4428 ناجحًا** / 43 متجاهلًا / **17 اسمًا أحمر مطابقًا**
  (`added_red=[]`، `removed_red=[]`، الأهداف التسعة نفسها)، 4233 خلية خضراء (=4229+4)
  كما في #31، و0 تغيير مصدر أثناء الاجتياز.
- **Lib:** ‏2055/0/7. **Gate:** `cargo test --lib ownership_gate::` ⇒ **211/211**، 0 فشل.
- **ملاحظة أداة (معلنة):** `cargo test` أعاد بناء `target/debug/shahin.exe` ببيئة ربط مختلفة
  (بايت مختلف، المصادر نفسها)؛ استُعيد الثنائي المجمّد من `chain/freeze/` قبل فحص الشحن ⇒
  `shahin.exe == freeze`، ولا أثر على أي قياس.

**القرار:** كل عتبات التسجيل المجمّد مستوفاة وصفر صف تغيّر ⇒ **#32 مغلق للعيب المسمّى**
(ربط قراءة حقل مفهرس باسم: نقل مؤقّت النتيجة + نوع Legacy). **حدود الإغلاق:** لا يُقرأ
إغلاقه كتغطية ملكية أو تصديق Arena؛ `0 indexed stores checked` قائمة، وOption B (#21)
مفتوح ويحتاج تصريحًا، و#30 مستقل (و#29 أُغلق لاحقًا في §11.41)، ولا تقاعد Legacy ولا توقيع v2.4 قبل G7،
وCAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY قائمة.

> تحديث لاحق (2026-11-16، §11.41): **#29 أُغلق للعيب المسمّى** (29-A/29-B/29-C) و**#53**
> (عيب IR في سلسلة `أو` على Legacy) — والحدود أعلاه قائمة بلا تغيير.

**ملحق (2026-11-15، مقاس في تسجيل #29):** الشكل نفسه ينطبق على **حقل هيكلي غير Copy**
(`متغير ص = م[0].موقع; اطبع(ص.مدينة);`): بعد #32 صار **Legacy Accept** بخرج صحيح وواقعة
نقل واحدة وكل عدادات الملكية صفرية (كان Reject قبل `c2ee478a`)، بينما Arena بقي مرفوضًا.
الشكل داخل النطاق المجمّد حرفيًا («حقل غير Copy») لكنه **لم يكن في شهود #32** ⇒ فجوة تغطية
مسجّلة، لا انحدار ولا إعادة فتح؛ تُوسَّع مسطرة الشهود به قبل أي ادعاء لاحق، ومسار Arena
له يبقى في #29-C. القياس في `.temp/regress/w2_29_nested_path/`.

### 11.41 إغلاق #29 للعيب المسمّى (29-A/29-B/29-C) و#53 معه — السلسلة المجمّدة اجتازت (2026-11-16)

وثيقتا العيبين: [AO-NESTED-FIELD-PATH-29C](./AO-NESTED-FIELD-PATH-29C.md) و
[AO-LEGACY-BOOL-MIXED-WIDTH-01](./AO-LEGACY-BOOL-MIXED-WIDTH-01.md). الأدلة الكاملة في
`.temp/regress/w2_29_nested_path/` و`.temp/regress/w53_combined/`.

**29-C (الشريحة الأخيرة من #29) — ما أُصلح:** عيب ثلاثة أجزاء في **مسار المكان المتداخل**
على مسارَي المترجم: (1) نوع ربط Legacy (`س` كان `عدد` رغم أن قراءته `نص` — miscompile
صامت يستره الرفض)، (2) حارس ناقلي #32 كان يقبل كائن `IndexExpression` مباشرًا فقط فرفض
الكائن `FieldAccess`، (3) إعادة توجيه النقل من «إسقاط من الحاوية» إلى **نقل المؤقّت الورقي**
(`Place::local_only(temp)`) الذي يحمل نسخة عميقة مستقلة. **لم تُضعَّف قاعدة الملكية:**
الشكل الذي لا مؤقّت ورقي فيه — الإرجاع `ارجع ن.داخلي.حقل` — يبقى Reject على المسارين
(محفوظ بخلية صريحة + ضابط CLI).

**كشف التسجيل (معلن قبل الشريحة 2، لا بعده):** التسجيل المجمّد كان **متناقضًا داخليًا** —
§1 «لا تغيير في أي اختبار» مقابل H2 «قبول N8» — والتحقيق الأصلي أغفل **مسمارَي رفض
قائمين** في `arena_projection_move.rs`. أُعلن التناقض وأُجمّد ملحق تصحيحي
(`PREREGISTRATION_29C_ADDENDUM.md` §1–§5) **قبل أي كود**، مع **بوابة تجريبية ملزمة**
(§6): لا إعادة صياغة لأي مسمار قبل بناء ثنائي الشريحة 2 وإثبات الصوتية تجريبيًا.
هذا **نقص تحقيق في التجميد**، لا عيب منتج، وسُجّل في مكانه.

**البوابة التجريبية (§6) قبل إعادة الصياغة:** 121/121 PASS على **debug وrelease**
و`DEBUG==RELEASE`: H2/H3 (N3/N8 ⇒ Accept، `stdout=["س"]`، `س_ty=7`، كل العدادات 0)،
H5 (الضوابط الثمانية مطابقة بايتًا لقياس slice-1)، الشكل المطابق (`["ق"]`)، ضابط الإرجاع
(**Reject المسارين**)، ضابط الطباعة (`["س"]`). بعد اجتيازها فقط أُعيدت صياغة المسمارين إلى
**قبول صوتي بتأكيدات أقوى**، وأُضيفت **خلية إقفال** للإرجاع (14 → 15 خلية، لا إضعاف).

**#53 — عيب مستقل اكتشفه G3:** `compiler/combined.sha` كان الصفّ الأحمر الوحيد في G3
(`CODEGEN-LLC` على Legacy مقابل `CLEAN-RUN` على Arena). القياس المرحلي أثبت السبب:
مولّد IR الـLegacy كان يُصدر `or i64 %a, %b` مع `%b: i1` في سلسلة `أو` من مقارنات
(`ح == 32 أو ح == 9 أو …`)، لأن الزيادة `zext` كانت تحدث مرة واحدة لا عند كل عملية؛
وأظهر عيبًا تراتبيًا (`ret i1` من مكان `i64`) تعامل معه الإصلاح بالتحويل الصحيح.
**ملف واحد** (`src/mir_to_ir.rs`)، والخلية الجديدة **فشلت قبل الإصلاح فعليًا** ثم نجحت.

| المحور | 29-C (على ثنائي #53 النهائي) | #53 |
|---|---|---|
| G2 | 137/9، `verdict.tsv`+`outcomes.tsv` **بايت-مطابق** | لا تغيير |
| G3 | **146/146 MATCH** (كان 145/1) | الصف المتحرّك الوحيد `combined.sha` |
| Corpus | CORPUS-NEUTRAL على 292 مسارًا | لا تغيير |
| Observable | 16/107/23، صفر split | لا تغيير |
| Suite | 260 هدفًا، **17 اسمًا أحمر نفسه**، `added_red=[]`، `removed_red=[]` | كما هي |
| Lib / Gate | **2056/0/7** (‏2055 + خلية #53) · **211/211** | كما هي + زيادة مسمّاة |
| الشهود N1–N10 | **Accept المسارين**، كل العدادات 0 | — |

**إعادة صياغة حارس معلنة (#53):** `e2e_instrument_sees_its_own_failure_modes` كان يستخدم
`combined.sha` شاهدًا لفئة `CODEGEN-LLC`، والتعليق ينصّ «عند إصلاح العيب يُعاد صياغة
الشاهد لا يُحذف». نُفّذ النص: صار `combined.sha` **CLEAN-RUN على المسارين** (ادّعاء أقوى)،
7 حالات، `7 passed`. **فقدان تغطية معترف به:** لم يبقَ شكل معلوم يصل `llc` ويفشل، فالفئة
فقدت شاهدها المستقل ⇒ **بند مفتوح `#53-T7-coverage`** (شاهد مناعة/تحليل ثابت لـ`.ll`)؛ لا
يُدّعى أن المصحّح محصّن.

**حدود الإغلاق (ملزمة، لا تتغير):** الإغلاق **للعيب المسمّى** لا لتغطية الملكية —
«صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»، و`0 indexed stores checked` قائمة؛ Option B
(#21) و#30 مفتوحان ويحتاجان تصريحًا منفصلًا؛ لا تصديق Arena، لا تقاعد Legacy، لا توقيع
v2.4 قبل G7، و**CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** قائمة. لم يُضعَف أي
اختبار/بوابة/قاعدة ملكية (إعادة الصياغة الوحيدة لخليتين كانت **مكشوفة ومسبقة الشرط**،
وأضافت تأكيدات لا حذفتها، وخلية ثالثة أُضيفت رغم ذلك).

### 11.42 Array growth implementation and current evidence

The later growth fix registers `مصفوفة_كبر` with a `MutBorrow` receiver and a new
logical-length parameter, lowers it to `shahin_array_grow`, and records a
matched `Structural` fact in both Legacy and Arena MIR. The gate rejects a live
element borrow; the existing boxed-element stability rule remains limited to
separately allocated boxes.

The C runtime validates the array descriptor without requiring eight-byte
slots, preserves existing bytes, zeroes newly exposed elements, rejects a
negative length, and never shrinks. Focused C coverage includes four-byte
elements. On `tmp-linux-check`, B24 runs growth on both routes and verifies
`4, 7, 14, 0, 28`; the focused C runtime safety executable passed. Targeted
Rust validation passed B24 (16), the census (1), B3/B3F/B3G/B3H/B3I (50),
stdlib/extern boundary checks (15), B17/B22 (20 passed, 1 ignored), and the
runtime ABI declaration check (1). SRP-01 reported 44 passed and 14 ignored.

At the earlier report snapshot, `مصفوفة_أدرج` and `مصفوفة_أزل` were accepted calls
without a matching structural-fact route, and runtime behavior on both routes
was not yet claimed. The growth implementation described above was validated
on the preceding working branch and has now been reapplied to `tmp-linux-check`;
its current-tree evidence is recorded below. Other open ownership, backend, and
Arena parity findings remain open; this is not a certification or a claim that
the language is defect-free.

### 11.43 Numeric insert/remove structural evidence (measured 2026-12-31)

Legacy and Arena MIR now record `Structural` facts for `shahin_array_insert_at`
and `shahin_array_remove_at`. The ownership gate and opt-in census require the
fact to match the mutating call's container and block; the census test exercises
insert, remove, grow, reverse, rotate, and sort on both routes and checks
`matched_facts=11` with the existing unmatched projected-field candidate still
visible.

Validation: B24's sixteen runtime/ABI/type-boundary cases and the B3/B3F/B3G/B3H/B3I
shifted-handle suites (50 cases) passed. The separate census regression also
passed on Legacy and Arena. Numeric insertion/removal runtime behavior is
covered, including out-of-bounds preservation; non-numeric and unresolved
generic array calls remain rejected. This closes only the named evidence gap,
not the broader ownership or production-readiness boundaries.

### 11.44 Array algorithm facts and runtime parity (measured 2026-12-31)

The Legacy lowerer already emitted structural facts for reverse, rotate, and
sort, while Arena did not; the gate and census also treated those calls as
unmatched mutators. Arena now emits the same facts, and the gate/census match
all three symbols to their container call. The census regression checks all
three on both routes.

B24 now executes reverse, one-step left rotation, ascending sort, and
descending sort on numeric arrays on both routes, rejects sorting a non-numeric
array, and verifies reverse/rotation preserve string slots on both routes.
These checks use exact output assertions. Unsupported element-layout behavior
remains bounded by the runtime checks. This closes the observed MIR evidence
mismatch and adds runtime evidence for the supported algorithm cases.
