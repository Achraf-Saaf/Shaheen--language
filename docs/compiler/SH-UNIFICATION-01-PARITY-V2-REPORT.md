# SH-UNIFICATION-01 — PARITY-V2 First Implementation Report

**Status:** IMPLEMENTED — SEMANTIC VERDICT + INITIAL MIR SHAPE OBSERVATION  
**Branch / baseline:** `milestone/i9.3` / `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b`  
**Authority cutover:** NOT APPROVED  
**Ownership/security certification:** NOT ESTABLISHED

## 1. Scope delivered

Added the isolated integration test `tests/sh_unification_01_parity_v2.rs`.

It does not modify compiler production code, public APIs, Cargo configuration, the Legacy route, or Arena route. It introduces:

**Focused verification:** `cargo test --target x86_64-pc-windows-gnu --test sh_unification_01_parity_v2 -- --nocapture` — **4 passed / 0 failed**. `rustfmt` was applied only to the new test file; `git diff --check` passed (exit 0).

- independent expected outcomes (`Accept` / `Reject`);
- separate parser, Legacy semantic and Arena semantic observations;
- explicit divergence attribution:
  - `Equivalent`
  - `LegacyDefect`
  - `ArenaDefect`
  - `SharedParserDefect`
  - `UnresolvedDivergence`
- a first MIR shape snapshot with function spelling, parameter count, local names, block instruction sequence, terminator kinds, borrow/move/drop record counts.

The expected language contract is declared by the test, not inferred from whichever compiler path happens to accept the source.

## 2. Semantic evidence

The first implementation contains three independently specified cases:

| Case | Expected | Legacy | Arena | Classification |
|---|---|---|---|---|
| Simple variable assignment | Accept | Accept | Accept | Equivalent |
| Number annotation initialized with string | Reject | Reject | Reject | Equivalent |
| `عدد64` numeric alias | Accept | Reject | Accept | LegacyDefect |

The mismatch test emits two Legacy diagnostics for one invalid assignment. This is retained as an observable diagnostic multiplicity issue; verdict agreement must not be mistaken for diagnostic parity.

The alias test preserves the known Legacy rejection rather than weakening the language contract or changing the old test.

## 3. MIR observation — unresolved divergence

Fixture:

```shahin
دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }
```

Both certification runners parsed, semantically accepted, and produced MIR without MIR diagnostics.

Observed MIR shape:

| Observable | Legacy producer | Arena producer |
|---|---:|---:|
| Functions | 1 | 1 |
| Parameters | 2 | 2 |
| Locals | 3 | 3 |
| Instructions in sole block | 5 | 1 |
| Instruction sequence | Assign, StorageDead ×4 | Assign |
| Terminator | Return | Return |
| Borrow records | 0 | 0 |
| Move records | 0 | 0 |
| Drop records | 0 | 0 |
| Function symbol spelling | `w_x62cx645x639` | `جمع` |
| Local debug names | parameter names present | all absent |

The test pins this as a **known unresolved MIR divergence** so it cannot disappear from the report unnoticed. It does not claim that instruction-count equality is sufficient, nor does it yet decide whether the extra Legacy `StorageDead` operations are required or redundant. That requires a lifetime/CFG contract and downstream pass evidence.

The symbol spelling difference also needs a canonical symbol contract: source-level identity, linker/mangling identity and debug display name must not be conflated.

## 4. Deliberate limitations

This first slice is not a full parity certificate. It does not yet compare:

- structured diagnostic code/severity/source span/arguments;
- resolved symbols and inferred type tables;
- generic substitutions and specialization identities;
- trait obligations, selected impls and associated types;
- full MIR operands, rvalues, projections and CFG successor identity;
- Move/Copy/Borrow provenance and initialization facts;
- NLL/region outputs;
- Drop IDs, schedule commits, retirements and ordering;
- normalized backend IR or actual runtime stdout/stderr/exit code.

Raw `TypeId`, `LocalId`, `BlockId` values must not be compared across independent arenas without canonical structural mapping.

## 5. Next implementation order

1. Define canonical symbol identity and structural type snapshots shared by the comparator, without changing either compiler.
2. Add structured diagnostics with stable code, severity, byte span and origin. Message text remains presentation-only.
3. Add MIR structural traversal: canonical local identities, type encodings, instruction/rvalue/operand/place projections, terminators and CFG edges.
4. Add ownership fact snapshots with provenance and explicit mapping to MIR anchors.
5. Add NLL/region and Drop schedule/commit snapshots; preserve DropId identity and retired-site evidence.
6. Add backend/runtime comparison only for fixtures that can be built and executed in both routes.
7. Convert each unexplained divergence into a failing gate. Known, independently attributed defects remain explicit and blocking for cutover until fixed; they must not be silently whitelisted.

## 6. Safety and migration decision

No default route was switched. No production source file was edited. No existing failing parity test was modified or suppressed. No branch switch, staging, commit, reset, clean or stash operation was performed.

**Current decision:** continue PARITY-V2 expansion. Do not cut over to Arena and do not retire Legacy yet. Ownership/security status remains:

`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.


## 7. PARITY-V2 source audit — certification comparator gap (2026-11-04)

A read-only source audit of `src/certification.rs` and `src/mir.rs` found that the existing certification MIR stage is not a structural parity gate:

- `normalize_mir()` renumbers basic blocks and rewrites selected terminator block references, but does not canonicalize local references throughout places/operands/instructions, nor does it normalize borrow/move/drop record anchors.
- `compare_mir()` checks MIR error count, function count, and (when function counts match) block count and local count. It does not compare instruction payloads, operand modes (`Copy`/`Move`), rvalues, projections, terminator payloads/CFG edges, local types/mutability, or ownership records.
- Therefore, equal MIR counts can currently be reported as a matched MIR stage even when executable or ownership-relevant MIR differs. The first PARITY-V2 test's `MirShape` is a useful observation but is not yet a sufficient gate either.

### Structural comparator constraints confirmed from `src/mir.rs`

`Place`, `Projection`, `Operand`, `Rvalue`, `Instruction`, `Terminator`, `BasicBlock`, `LocalDecl`, `BorrowData`, `MirMoveRecord`, and `MirDropRecord` expose the fields needed for a structural snapshot. However, IDs are per-pipeline identities and must not be compared as raw integers. In particular, `DropId` must be related through the emitted `Instruction::Drop` ↔ `MirDropRecord` identity contract, while `FactId` values are authority-local provenance handles and cannot be equated across independent semantic arenas.

`SemanticArena::types` is public and stores `ArenaTypeKind`; a test-local capture can retain each runner's type table alongside its MIR, then recursively encode type structure rather than compare raw `TypeId` values. Symbol-bearing type variants still require symbol text resolution through each runner's own intern pool; unresolved symbol/type encodings must remain explicit failures, not silently fall back to raw IDs.

### Revised implementation sequence

1. In the isolated integration test only, capture each pipeline's MIR together with its owning type table and symbol-resolution context; do not modify `certification.rs` or compiler production files while those are shared.
2. Build canonical structural encoders for types, locals, places/projections, operands, rvalues, instructions, terminators, and CFG edges. Canonicalize block/local references by validated per-function maps; reject duplicate, dangling, or unmapped references.
3. Compare borrow/move/drop records separately, preserving origin, terminal status, location mapping, fact-presence/provenance availability, retirement reason, and DropId schedule↔emission bijection. Never compare raw FactId/DropId numbers between runners.
4. Add adversarial mutation fixtures proving that a changed operand, projection, terminator target, move mode, or drop anchor causes a hard mismatch even when all aggregate counts remain equal.
5. Only after the independent gate is proven, propose a separately reviewed correction to the existing certification comparator. No production route change is authorized by this finding.

**Disposition:** confirmed certification blind spot; blocks any claim that the current MIR certification stage proves structural parity. No compiler production source was changed in this audit.


## 8. Mutation-sensitivity probe — 2026-11-04

Added `parity_v2_mir_evidence_detects_operand_semantics_mutation` to the isolated PARITY-V2 integration test. It clones an Arena arithmetic MIR function, changes `BinaryOp::Add` to `BinaryOp::Sub`, and asserts that the complete debug evidence changes. The helper is explicitly limited to same-pipeline mutation sensitivity; it is not a canonical cross-pipeline representation because LocalId, BlockId, TypeId, FactId and DropId are pipeline-local identities.

Validation:
- Direct `rustfmt --check --edition 2021 tests/sh_unification_01_parity_v2.rs`: PASS.
- `cargo test --test sh_unification_01_parity_v2 -- --nocapture`: BLOCKED before crate compilation; Windows host cannot locate `lld-link.exe` (and `link.exe` is also absent from PATH). Exit 101. No passing test result is claimed.
- Workspace-wide `cargo fmt --check` exposed pre-existing formatting differences in shared compiler files. No workspace formatting was applied; the isolated test file was formatted directly.

Only the isolated test file and this report were changed in this continuation. Shared compiler source, default route, branch, index, and commit remain untouched. Concurrent team changes and temporary artifacts were left untouched.

Disposition: the mutation-sensitivity probe is written but awaits execution on a host with the required linker. Canonical cross-pipeline MIR/type/ownership encoding remains outstanding; raw debug evidence is not an equivalence proof.


## 9. Type-context capture constraint

A follow-up read of the runner/output contracts confirms that `OldPipelineOutput` and `ArenaPipelineOutput` return `MirFunction` values but do not retain or expose the `SemanticArena` that owns their `CompilerTypeId`/`TypeId` space. `SemanticArena::types` is public and `SemanticArena::pool()` exposes the corresponding intern pool. Therefore the next canonical encoder cannot safely resolve types from the current runner outputs alone.

The isolated harness must recreate each runner's lowering boundary (without changing production `certification.rs`) and encode each MIR function while its owning `SemanticArena` and intern pool are still available. This is necessary to recursively encode `ArenaTypeKind` and resolve every `SymbolId` to text. An absent/out-of-range type or symbol must produce an explicit unresolved-identity failure; raw numeric TypeIds must never be used as a cross-run equivalence key.


## 10. Windows linker discovery and MSVC runtime resolution — 2026-11-04

Follow-up on the §8 linker block:

- Found the project-local LLVM linker at `clang+llvm-18.1.0-x86_64-pc-windows-msvc/clang+llvm-18.1.0-x86_64-pc-windows-msvc/bin/lld-link.exe` (LLD 18.1.0).
- No `link.exe` was found under the project tree. The machine does have the Microsoft linker in Visual Studio 2022 Build Tools at `...` (MSVC 14.44.35207, Hostx64/x64). `.cargo/config.toml` deliberately selects `lld-link.exe`; `link.exe` is not required for that configured route.
- The original first failure was partly an invocation issue: PowerShell's execution policy blocked dot-sourcing `setup_env.ps1`. With process-scoped Bypass, the existing script correctly auto-detected the nested LLVM extraction and resolved `lld-link.exe`.
- After linker discovery worked, the next failure was not a missing linker: the dependency build-script links lacked MSVC/UCRT runtime symbols (`__CxxFrameHandler3`, `_CxxThrowException`, `memcpy`, `memset`, etc.). The old setup supplied only Shahin's minimal Win32 import stubs and LLVM libraries, not the Visual Studio `vcruntime.lib` and Windows SDK `ucrt.lib` search paths.

### Build-environment correction

Updated only `setup_env.ps1` (no compiler production source or default linker-route change):

1. Auto-detect Visual Studio Build Tools with `vswhere`, then select the newest x64 MSVC toolchain and Windows SDK x64 UCRT/UM library directories.
2. Add both LLVM's `bin` and MSVC's `Hostx64\x64` to the current shell PATH, making both `lld-link.exe` and `link.exe` discoverable while keeping LLD as the configured linker.
3. Put real MSVC/UCRT/UM library directories ahead of the minimal project stubs in `LIB`.
4. Add explicit `/LIBPATH` plus `vcruntime.lib`, `ucrt.lib`, and `msvcrt.lib` arguments to the per-shell MSVC target RUSTFLAGS/RUSTDOCFLAGS. 8.3 short paths are used so spaces in Program Files do not split rustc's whitespace-delimited flags.
5. Extend the existing `-Persist` option to save only the LLVM/MSVC linker directories to the current user's PATH and persist `SHAHIN_LLVM_PREFIX`. The machine PATH is not changed. The full per-shell runtime/stub flags are still prepared by running the script in each build shell.

### Validation evidence

- `setup_env.ps1 -Persist` executed successfully under process-scoped PowerShell ExecutionPolicy Bypass.
- Script auto-detected the nested LLVM root, Visual Studio 2022 Build Tools 14.44.35207, and Windows SDK 10.0.26100.0.
- `Get-Command lld-link.exe,link.exe`: both resolved to the expected executables.
- `lld-link.exe --version`: LLD 18.1.0.
- `link.exe /?`: Microsoft Incremental Linker 14.44.35229.0.
- The PARITY-V2 integration test was then built and executed using the same explicit MSVC/UCRT runtime link arguments now generated by the updated script: **5 passed, 0 failed**. This includes the four existing tests and the Add→Sub mutation-sensitivity probe.
- The final script's discovery/persistence path was executed and its generated runtime flags were inspected. A second Cargo invocation after the script edit was not started because another team's `sh_uni01_dump` Cargo build was active in the shared target directory.

**Disposition:** the missing-linker diagnosis is superseded. LLD discovery is solved; the MSVC runtime search-path defect is addressed in the project setup script and the equivalent generated flags have a 5/5 test pass. The isolated structural parity engine remains the next work item. No claim of cross-pipeline semantic equivalence is made.


## 11. Canonical type context — 2026-11-04

The test-only harness now reconstructs the exact MIR-producing sequences used by run_old_pipeline and run_arena_pipeline, but retains each producer's own SemanticArena beside the MIR it owns. This avoids the prior output-contract gap without modifying the shared certification runner.

Added:
- capture_legacy_mir_with_types: Legacy parser → normalizer → SemanticAnalyzer::with_stdlib → Legacy AST-to-MIR lowering into the same fresh SemanticArena that owns the emitted MIR type IDs → MIR validation.
- capture_arena_mir_with_types: Arena parser → normalizer → AST-to-arena conversion → Arena semantic analysis → Arena-to-MIR lowering with that same analyzed SemanticArena → MIR validation.
- Recursive ArenaTypeKind canonical encoding for primitive, function, unsafe-function, future, array, pointer, reference, optional, result, struct, enum, enum-variant, type-variable, generic, Send/Sync, region, and trait-object types.
- Symbol resolution through the owning SemanticArena::pool(). Because InternPool::get returns an empty string for an invalid ID, empty symbol resolution is a hard error. Missing type IDs and ArenaTypeKind::Unknown are also hard errors; no raw ID fallback is used.
- Recursion-stack references for recursive type graphs, based on traversal depth rather than raw TypeId values.
- Canonical local-type and return-type comparison for the arithmetic fixture, plus a negative type-mutation test.

Validation using the updated setup_env.ps1 with no manually appended linker flags:
- Auto-detection and both linker resolutions: PASS.
- cargo test --test sh_unification_01_parity_v2 -- --nocapture: 7 passed, 0 failed.
- The new owned-context cross-pipeline local-type/return-type comparison passed.
- The new type mutation-sensitivity test passed.
- Existing 5 PARITY-V2 tests continue to pass, including the Add→Sub MIR mutation probe.

Boundary: this is a canonical type encoder and a test-local type-context capture, not yet a complete canonical MIR comparator. It does not yet encode full places/projections, all operands/rvalues/instructions/terminators/CFG edges, borrow/move/drop provenance, NLL regions, or Drop schedule identity. The previously observed Legacy StorageDead divergence remains unresolved and blocking; no route cutover or ownership-safety claim follows from these tests.


## 12. Integration of SH-UNIFICATION-01 team evidence — 2026-11-04

The separate compiler team delivered a measured capability-matrix update. Its reported corpus sweep covers 146 programs (`compiler/*.sha`, `src/stdlib/*.sha`, and `tests/ast_100/*`): 136 exact verdict/error-count agreements, 10 same-verdict/different-diagnostic-count cases, and **0 verdict splits**. The two former splits were the unresolved `compiler/span` import; the team reports that a single shared import-path resolver now makes both routes reject those sources.

The team also reports three behavior/parser repairs with permanent witnesses:
- `AO-ARENA-SWITCH-SILENT-DROP-01`: `SwitchValue` branches now lower rather than silently disappear.
- `AO-ARENA-SWITCH-RETURN-EXHAUST-01`: exhaustive switch-return analysis requires every arm and a default; the no-default negative case remains rejected.
- `AO-SWITCH-TAIL-STATEMENT-01`: parser no longer consumes the switch close brace twice and silently skips the following statement.

The team's report states that 99 regression cells across 14 targets passed. These are team-supplied results, not a fresh rerun by this PARITY-V2 task. The companion capability matrix records the remaining blockers: cross-file public-symbol import authority still resides in Legacy, ten diagnostic-set mismatches, no corpus-wide runtime-output comparator yet, unlowered `IfLet`, and IDE/LSP authority not yet measured. Arena remains an unratified candidate and `--arena` remains optional.

No team-owned source or test files were modified during integration of this evidence.

## 13. Canonical MIR v2 — 2026-11-04

Extended the isolated test harness with a second structural encoder:

- Per-function block IDs are translated to declaration-order identities after duplicate-ID and entry-block checks. Local references are range-checked and normalized by local declaration order.
- Places encode all current projection variants; index projections resolve through the local map.
- Operands preserve the distinction between Copy, Move and Constant.
- All current Rvalue variants are explicitly encoded, including field access, struct construction, dereference and virtual call.
- All current Terminator variants are explicitly encoded, including SwitchInt, calls, throw, tail call, yield, inline assembly, coroutine drop, break and continue. Every referenced block/local is resolved; a dangling edge is a hard error.
- Instruction order and StorageLive/StorageDead/Assign/Drop semantics remain explicit.
- Ownership-record snapshot encodes borrow kind/origin/location, move place/type/terminal/location, fact-presence (not raw FactId), and drop schedule/emission correspondence. Region IDs are normalized by first occurrence. DropId is used only to verify the local 1:1 instruction↔schedule relationship, then erased from cross-pipeline output. Unassigned IDs, duplicate IDs, missing records, mismatched places and mismatched locations fail closed.

Adversarial checks:
- pure block-ID renumbering produces the same canonical representation;
- dangling entry identity is rejected;
- an unassigned/unrecorded Drop instruction is rejected;
- empty ownership evidence is represented explicitly;
- the earlier Add→Sub and type-mutation probes remain active.

Validation on the current working tree using `setup_env.ps1`:
- direct `rustfmt --check --edition 2021 tests/sh_unification_01_parity_v2.rs`: PASS;
- `cargo test --test sh_unification_01_parity_v2 -- --nocapture`: **13 passed, 0 failed**.

**Important boundary:** Canonical MIR v2 is now a much broader test-only structural encoder, but it is not yet a complete parity certificate. The existing fixture does not exercise every Rvalue/Terminator/ownership-record variant, and the current cross-pipeline core does not yet normalize every MirFunction metadata field (method origins, struct layouts, opaque/coroutine/promoted metadata, pointer-parameter metadata, source symbol identity). The canonical ownership snapshot is implemented separately and must be integrated into a corpus runner with ownership-rich fixtures before it can gate cutover. No equivalence, runtime parity, or ownership-safety claim is made from the 13 passing tests.


## 14. MIR metadata envelope and validation — 2026-11-04

The canonical test harness now also has a metadata envelope covering return-block identity, return ABI shape, entry-point state/priority, typed-local count, borrow-source materialization state, pointer-parameter references, method-origin records, struct layouts, escape-drop sites, opaque-type summary, coroutine signature/yield points/upvars, and ownership snapshot integration.

The first metadata test exposed a real representation distinction: an empty `borrow_source` vector means “not materialized”, not “one None entry per local”. The encoder now preserves that distinction and only rejects a non-empty vector whose length disagrees with the local table.

Validation:
- `cargo test --test sh_unification_01_parity_v2 -- --nocapture`: **15 passed, 0 failed**.
- direct `rustfmt --check --edition 2021 tests/sh_unification_01_parity_v2.rs`: PASS.

Remaining fail-closed boundary: promoted MIR metadata is currently unsupported by the complete metadata envelope and causes an explicit error. Opaque-type region/definition IDs and method-origin type-variable IDs still need owner-independent normalization before these fields can participate in cross-pipeline equality. The metadata envelope also does not yet establish a stable cross-pipeline function identity. Therefore this is a test-harness expansion, not a complete MIR parity gate.


## 15. G3 direct executable parity — 2026-11-04

Strengthened the existing production-shaped E2E smoke regression in `tests/e2e_execution_sweep.rs`. It already compiled and executed each smoke fixture through both CLI routes and checked each stdout against a committed golden; it now additionally compares the two routes directly for each fixture:

- same compiler outcome class;
- same process exit code;
- same normalized raw executable stdout bytes;
- fixed harness ordering (Legacy then Arena) and complete pairs.

This deliberately reuses the existing isolated-cell runner, temporary-directory isolation, bounded compiler/runtime timeouts, ownership-gate classification, and actual produced executables. No second runtime harness was introduced.

Fresh result:
- `cargo test --test e2e_execution_sweep e2e_smoke_programs_run_on_both_paths -- --nocapture`: **1 passed, 0 failed**.
- The test exercised all 8 committed smoke fixtures on both paths (16 compiler+executable runs); every route was a clean run, every output matched its golden, and direct Legacy↔Arena verdict/exit/stdout comparisons matched.
- Rustfmt was applied and checked on the modified test.

Scope boundary: this is a direct runtime-parity witness for the committed smoke set, not a corpus-wide G3 result. It does not cover all 146 source files, all 648 recorded E2E corpus entries, diagnostics byte-for-byte, or ownership-rich negative/runtime cases. The next G3 stage is a paired corpus runner that records both paths per source and compares class, exit, and output where executable, while preserving explicit expected divergence categories rather than treating every rejection as parity.


## 16. G3 corpus tranches and branch-join ownership defect — 2026-11-04

The paired runner was extended with deterministic `SHAHIN_UNI01_START` / `SHAHIN_UNI01_N` windows and per-window evidence files. The corpus is enumerated from the same three roots as the team's 146-file decision corpus and asserts exact membership (146) before execution.

Measured tranches:
- files [0,12): 10/12 exact outcome/exit/stdout matches; 2 mismatches:
  - `compiler/combined.sha`: Legacy reaches LLVM codegen and `llc` rejects malformed IR (`%19` is `i1`, but an `or i64` expects `i64`, at generated `output.exe.ll:586`). Arena rejects earlier in its AST ownership phase with repeated `UseAfterMove` on `س` and partial-field diagnostics.
  - `compiler/lexer_state.sha`: Legacy emits an executable but it terminates with Windows access violation `0xc0000005`; Arena rejects earlier in AST ownership with `UseAfterMove` on `س`.
- files [12,24): 11/12 exact matches; 1 mismatch:
  - `src/stdlib/شبكة.sha`: Legacy clean-runs; Arena passes the ownership gate (`[GATE-REPORT] verdict=Accept`) but the IR backend refuses to proceed because `[SH-IR-LAYOUT]` cannot resolve the aggregate layout for TypeId 11 (`<empty struct_type>`, field `<aggregate>`). The sweep classifier now records this as `CODEGEN-IR`, rather than a generic nonzero exit.

Across the first 24 sources: **21 exact matches, 3 mismatches**. A match means only the paired outcome class, process exit, and normalized executable stdout agree; two matching PRE-GATE rejections are not evidence that either route implements the program.

A minimal permanent reproducer was added:
- `tests/e2e/fixtures/ownership_if_return_join.sha`
- `e2e_arena_if_return_join_false_rejection_is_pinned`: Legacy accepts and prints `مرحبا\n`; Arena rejects before MIR.

Root cause was traced to `src/ownership_pass.rs`:
- `visit_if_statement` (around line 705) visits the consequence and then the alternative sequentially without restoring/merging branch ownership snapshots.
- `visit_if_expression` has the same sequential state handling.
- `visit_conditional_expression` already uses snapshots and branch-state merges, showing the intended control-flow-aware mechanism exists elsewhere in this pass.
- Reproducer: a by-value `نص` parameter is returned in the `if` consequence and again on the fallthrough path. Each path consumes its own value exactly once; Legacy accepts, while Arena leaks the terminating branch's move into the fallthrough state and reports `UseAfterMove`.

A diagnostic-only `--force` run was also used to continue investigation without enabling code generation. It exposed later Arena MIR/NLL failures in the self-hosted compiler fixtures; it was not used as an acceptance bypass.

No production ownership/backend source was changed in this pass. The exact production repair must be a CFG-aware branch join: preserve per-branch state, exclude branches that terminate by return from the fallthrough join, include the unchanged entry state when there is no else, and retain conservative move/borrow union on genuinely reachable fallthrough paths. Add positive and negative branch-join tests; do not suppress `UseAfterMove` diagnostics or weaken the MIR ownership gate.

Durable tranche records:
- `target/e2e-sweep/sh_uni01_runtime_parity_146_000_012.txt`
- `target/e2e-sweep/sh_uni01_runtime_parity_146_012_024.txt`
- `target/e2e-sweep/sh_uni01_runtime_parity_146_022_023.txt`

The full 146-file G3 sweep is still incomplete. Arena remains unratified; no cutover or Legacy deletion is authorized by these results.

## 17. G3 continuation — corpus tranche [60,72) — 2026-11-04

Executed the paired Legacy/Arena runtime sweep against the same 146-file corpus using:
`SHAHIN_UNI01_START=60`, `SHAHIN_UNI01_N=12`.

Result: **12/12 MATCH**, all 12 were `CLEAN-RUN` on both paths, exit code 0 on both, and normalized stdout matched. The ignored Rust integration test itself passed (1 passed, 0 failed; runtime 64.23s).

Record: `target/e2e-sweep/sh_uni01_runtime_parity_146_060_072.txt`.

Correction to the interim observation in §16: the [48,60) record completed after the earlier partial read and contains 12/12 `CLEAN-RUN` matches. The earlier “10/12 until last read” was an in-progress snapshot, not the final tranche result.

Consolidated measured corpus through [0,72):
- [0,12): 10/12 matches, 2 mismatches.
- [12,24): 11/12 matches, 1 mismatch.
- [24,36): 12/12 matches.
- [36,48): 12/12 matches.
- [48,60): 12/12 matches.
- [60,72): 12/12 matches.

Total: **69/72 exact paired outcomes; 3 mismatches**. This is still an observational parity metric (class, exit status and normalized stdout), not a semantic correctness proof. The first 24 sources contain the three known mismatches described in §16; the subsequent 48 sources match. The remaining 74 corpus sources are unmeasured.


## 18. G3 closed at 146/146 measured — 2026-11-04

Completed the paired Legacy/Arena runtime sweep over the whole 146-file SH-UNI01
corpus. Tranches [72,84) (the batch left unfinished by the previous pass),
[84,96), [96,108), [108,120), [120,132), [132,144) and [144,146) were executed
with `SHAHIN_UNI01_N=12` and one Rust test run per tranche; each tranche wrote
its own durable record and was read separately, never from a combined log.

| Tranche | Selected | Mismatches |
|---|---:|---:|
| [0,12) | 12 | 2 |
| [12,24) | 12 | 1 |
| [24,36) … [132,144) | 108 | 0 |
| [144,146) | 2 | 0 |

Corpus total: **143/146 paired outcomes, 3 mismatches** — the three already
pinned in §16 (`compiler/combined.sha`, `compiler/lexer_state.sha`,
`src/stdlib/شبكة.sha`). No new divergence appeared in the 74 sources that had
not been measured before.

Composition of the 143 agreements, because the aggregate hides the real
coverage:

- 117 programs reached `CLEAN-RUN` on both routes with exit 0 and identical
  normalized stdout. This is the part that actually proves executable parity.
- 25 programs were refused before code generation on both routes (`PRE-GATE`).
  Agreement at refusal is verdict parity, not runtime parity: nothing executed.
- 1 program (`compiler/math.sha`) exited non-zero on both routes; the classes
  and exit statuses matched.

Records: `target/e2e-sweep/sh_uni01_runtime_parity_146_*.txt` (one per tranche).

This closes the G3 measurement, not the G3 gate. The 25 agreed refusals are
still unclosed capability gaps for the Arena route, the 3 mismatches remain
blocking, and the outcome comparison is observational (class, exit status,
stdout) rather than a structural equivalence proof. Arena remains unratified.
