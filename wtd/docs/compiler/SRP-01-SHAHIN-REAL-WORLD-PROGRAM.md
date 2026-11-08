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
- dynamic_array_grow.sha: the CLI rejects مصفوفة_كبر with E20024 on both paths because the stdlib declaration has no registered implementation or ownership model.
- dynamic_array_insert_remove.sha: the CLI rejects مصفوفة_أدرج and مصفوفة_أزل with E20024 on both paths for the same reason.

The SRP-01 Rust harness now includes a positive legacy gate cell for indexed set/get, a negative contract cell requiring E20024 for the unimplemented mutators, and an ignored runtime cell that executes set/get on both legacy and Arena. Final results after these additions: normal suite **9 passed, 0 failed, 7 ignored**; explicit ignored suite **7 passed, 0 failed**. The seven ignored cells cover the six earlier cells plus dynamic-array set/get on both engines.

Current collection support is therefore more precise: dynamic allocation, length, indexed write, and indexed read have positive runtime evidence on both compiler paths; growth, insertion, and removal are explicitly UNSUPPORTED in the public CLI; List/Map have only semantic type identity and declaration/MIR contract evidence, not runtime evidence. Do not claim full collection support.


### 11.22 Linked-list and hash-map runtime boundary

Added probes/linked_list_push.sha and probes/hashmap_insert_count.sha to test the actual standard-library surfaces rather than relying only on e10 type-identity declarations.

- Linked-list probe: legacy CLI exits nonzero with E30010 for missing ownership signatures on generic list functions, E20003 for a borrow from an unknown expression, and E20004 for reading the length field from an unknown type. Arena CLI also exits nonzero before producing an ownership-gate verdict; the shadow comparison shows missing generic function/signature facts. No linked-list runtime behavior is established.
- Hash-map probe: both legacy and Arena paths reject قاموس_جديد, قاموس_أدرج, and قاموس_عدد with E20024 because these stdlib declarations have no registered implementation or ownership model.

Added a normal negative regression requiring these unsupported collection surfaces to be rejected explicitly. Final normal SRP-01 harness result is now **10 passed, 0 failed, 7 ignored**. The seven ignored runtime/known-regression cells remain **7 passed, 0 failed** from the immediately preceding run; the last code addition only added a normal negative test and did not alter runtime fixtures.

Collection classification: Array allocation/length/indexed set/get are executable on legacy and Arena; Array growth/insert/remove are explicitly unsupported; generic LinkedList is blocked by ownership/signature/type propagation; HashMap builtins are explicitly unsupported. e10's Array/List/Map type identity tests remain semantic contracts only and must not be presented as proof of runtime implementations.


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
