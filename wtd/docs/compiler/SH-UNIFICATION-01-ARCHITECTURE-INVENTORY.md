# SH-UNIFICATION-01 — Architecture Inventory
## Initial evidence-backed audit (2026-11-04)

**Status:** IN PROGRESS — READ-ONLY DISCOVERY  
**Branch:** `milestone/i9.3`  
**Observed HEAD:** `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b`  
**Observed working-tree entries:** 79 (modified + untracked; includes generated/temp artifacts)  
**Policy:** No compiler behavior changed during this audit.

## 1. Executive finding

The repository does not contain merely two cleanly separated compilers. It contains multiple *compositions* of legacy and Arena components:

1. An opt-in CLI Arena path selected by `--arena`.
2. A default CLI path that calls `SemanticAnalyzer::analyze_with_arena`; that method flushes registries into `SemanticArena` but delegates the actual AST walk to legacy `analyze_inner`. The default path then builds compatibility views from Arena and lowers through legacy `generate_mir_from_program`.
3. A Library `check()` path that runs Arena semantic analysis and legacy semantic analysis independently and uses both result channels.
4. An LSP lint path that runs legacy semantic analysis and Arena semantic analysis, merges/deduplicates diagnostics, then runs Arena `OwnershipPass`.
5. An LSP symbol path that uses Arena semantic analysis, with lexical recovery/backfill for incomplete documents.

Therefore “Arena is the default compiler” is false for the observed CLI entry point. “There are exactly two pipelines” is also an oversimplification: the actual architecture is a set of hybrid and parallel pipelines.

## 2. Verified entry-point findings

### 2.1 CLI argument selection

- `src/main.rs:774`: `use_arena` is true only when raw arguments contain `--arena`.
- `src/main.rs:1232-1234`: Arena compilation is guarded by `if use_arena`.
- `src/main.rs:171`: help describes `--arena` as explicitly enabling the experimental Arena path.
- The Arena branch returns at `src/main.rs:2073`.
- The default path begins at `src/main.rs:2076`.

**Conclusion:** default CLI does not enter the standalone Arena branch unless `--arena` is supplied.

### 2.2 Opt-in CLI Arena path

Observed in `src/main.rs:1241-1274`, `1326-1358`, `1391-1395`, `1449-1462`, and `1499`:

1. Converts normalized legacy AST `Program` to `Arena<Node>`.
2. Runs `SemanticArena::analyze`.
3. Runs `OwnershipPass` using Arena type properties, node type IDs and ownership signatures.
4. Generates MIR through `ArenaToMir::generate_mir`.
5. Runs NLL/move validation and drop elaboration on Arena-generated MIR.
6. Continues through backend stages in the Arena branch.

This is a distinct semantic and MIR route.

### 2.3 Default CLI path is hybrid

- `src/main.rs:2084-2100`: constructs `SemanticAnalyzer` and `SemanticArena`, then calls `analyzer.analyze_with_arena(...)`.
- `src/semantic/mod.rs:3462-3565`: `analyze_with_arena` flushes pending declarations/registries into Arena, sets `arena_for_analysis`, calls `self.analyze_inner(program)`, refreshes Arena type properties, validates trait coherence, then clears the pointer.
- `src/semantic/mod.rs:3568-3574`: legacy `analyze()` and `analyze_with_arena()` both use the same `analyze_inner`.
- `src/main.rs:2151-2177`: constructs legacy-compatible struct/enum/return-type views from `SemanticArena`.
- `src/main.rs:2195-2201`: materializes move and borrow facts from the analyzed legacy AST through Arena.
- `src/main.rs:2209-2216`: lowers using `generate_mir_from_program`, not `ArenaToMir`.

**Conclusion:** the default CLI is a hybrid: legacy semantic traversal + Arena-backed registries/facts/views + legacy AST-to-MIR lowering.

### 2.4 Library API

- `src/lib.rs:384-455`: `check()` parses and normalizes the source, converts it to Arena AST, runs `SemanticArena::analyze`, then separately runs `SemanticAnalyzer::analyze`.
- `src/lib.rs:446-452`: Arena errors can reject; legacy errors can also reject.
- `src/lib.rs:460-469`: `check_for_lsp()` delegates to `lsp::lint::analyze`.

**Conclusion:** `check()` is a dual-analysis gate, not a single authoritative semantic core.

### 2.5 LSP diagnostics

- `src/lsp/lint.rs:100-118`: runs legacy `SemanticAnalyzer::analyze`, converts AST to Arena, then runs `SemanticArena::analyze`.
- `src/lsp/lint.rs:120-173`: Arena diagnostics are primary; legacy diagnostics supplement missing errors using normalized-message/code-line matching.
- `src/lsp/lint.rs:175-202`: runs Arena `OwnershipPass` and adapts its diagnostics to tooling.
- `src/lsp/document.rs:26-28`: document analysis calls `lsp::lint::analyze`.

**Conclusion:** LSP diagnostics are intentionally composite and can depend on both semantic engines plus a deduplication heuristic.

### 2.6 LSP symbols

- `src/lsp/symbols.rs:577-623`: symbol collection uses Arena results, with lexical fallback for parse-recovery.
- `src/lsp/symbols.rs:680-695`: `arena_symbols` converts to Arena and runs `SemanticArena::analyze`.

**Conclusion:** symbol/type navigation uses a different semantic route from default CLI compilation and composite LSP diagnostics.

### 2.7 IDE integration

- Current `shahin_ide/README.md:151` says compiler `check_for_lsp` is not yet connected to the IDE, and documents the missing machine-readable diagnostics boundary.
- A repository search for `check_for_lsp` / `lsp::lint::analyze` under `shahin_ide` found only that README reference at audit time.

**Conclusion:** compiler LSP APIs exist, but the IDE's direct connection is not proven by current source references. Team 1 must verify its active runtime integration independently.

## 3. MIR ownership split

Two public lowering implementations are present:
- Legacy: `src/ast_to_mir.rs::generate_mir_from_program` (definition near line 10403).
- Arena: `src/arena_to_mir.rs::ArenaToMir::generate_mir` (definition near line 1730).

The default CLI calls the legacy lowering; the explicit `--arena` CLI branch calls Arena lowering. Tests exercise both, including many direct `ArenaToMir` tests and many production-shape legacy tests.

The same downstream ownership-related modules are reused in parts of both paths, but the inputs and adapters differ. `src/ast_to_mir.rs` calls NLL automatic-drop insertion, drop elaboration and NLL validation (around lines 1033-1139). The Arena CLI branch has its own NLL/drop calls in `src/main.rs` (around lines 1449-1499). This is a shared implementation surface with two distinct MIR producers, not proof of a unified ownership pipeline.

## 4. Existing comparison infrastructure

- CLI `--compare` calls `regression_harness::compare_pipelines` (`src/main.rs:907-938`).
- `compare_pipelines` runs `run_old_pipeline` and `run_arena_pipeline` (`src/regression_harness.rs:601-604`).
- Current comparator compares parser errors, AST counts, declarations, semantic validity/error counts and strings, MIR function/block/instruction summaries, and normalized LLVM IR (`src/regression_harness.rs:607-816`).

**Gap:** this is useful smoke/parity infrastructure, but the inspected comparator does not compare full typed AST/type tables, generic substitutions, exact MIR places/operands, ownership facts, borrow regions, NLL facts, Drop schedules or diagnostic spans. It cannot alone certify semantic or ownership equivalence.

## 5. Initial target architecture recommendation

Retain Arena as the leading candidate for the future semantic authority, not yet ratified as the final choice. It has a native Arena AST analyzer and dedicated MIR lowering, but migration must prove feature completeness and parity.

The target must have:
- one parser/normalized source representation contract;
- one semantic authority and type database;
- one generic-instantiation/trait-solving authority;
- one MIR producer;
- one ownership/borrow/NLL/drop pipeline;
- one diagnostic model with source spans;
- thin CLI, Library, LSP and IDE adapters.

Legacy code may remain temporarily as test oracle/compatibility reference, but it must not be a production authority after cutover.

## 6. Known facts vs hypotheses

### Verified
- CLI Arena path is opt-in via `--arena`.
- Default CLI uses `analyze_with_arena` plus legacy AST-to-MIR.
- `analyze_with_arena` calls legacy `analyze_inner`.
- Library `check()` runs both semantic analyzers.
- LSP lint runs both semantic analyzers and Arena ownership.
- LSP symbol collection uses Arena.
- Both legacy and Arena MIR lowerers have production/test callers.

### Not yet established
- Whether every CLI flag and subcommand shares the observed `real_main` path.
- Full production caller graph for all MIR and ownership APIs.
- Whether any IDE runtime process calls the LSP server through a non-obvious generated/IPC boundary.
- Exact feature coverage gaps of Arena relative to Legacy.
- Whether all Drop/NLL stages are semantically equivalent for identical MIR.
- Whether the comparator's current test corpus covers all active language features.

## 7. Next audit actions

1. Trace all `main.rs` branches and every public compile/check API.
2. Inventory all direct callers of both MIR lowerers, excluding unit-test-only callers.
3. Trace NLL/Drop/ownership gate invocation separately for default CLI, Arena CLI, Library and LSP.
4. Inspect `run_old_pipeline` / `run_arena_pipeline` implementation details.
5. Build a structured parity corpus with semantic/type/MIR/ownership/drop observables.
6. Produce the final entry-point matrix and duplicate-responsibility register before proposing cutover.

**No migration or deletion is authorized by this inventory.**

## 8. Ownership, NLL and Drop route refinement

The ownership stack is also composed differently by entry point:

### Opt-in Arena CLI
- Runs `OwnershipPass` on the Arena AST before MIR (`main.rs:1326-1358`).
- Runs `ArenaToMir::generate_mir` (`main.rs:1391-1395`).
- Runs NLL and move validation on generated MIR (`main.rs:1449-1468`).
- Runs shared `drop_elaboration::elaborate_drops` and commits the Drop schedule (`main.rs:1472-1511`).
- Runs Arena borrow-conflict validation and `OwnershipForward` with Arena facts (`main.rs:1800-1858`).

### Default CLI
- Legacy `AstToMir` lowering itself runs automatic drops, escape drops, drop elaboration, NLL validation, move validation, region validation and `borrow_check`; then commits Drop schedule (`ast_to_mir.rs:1017-1118`).
- The outer CLI subsequently runs `OwnershipForward` against the generated MIR using canonical move/borrow facts held in `SemanticArena` (`main.rs:2443-2478`).

**Important distinction:** the same `OwnershipForward` implementation is reused, but it is fed by different MIR producers and different fact-production paths. Shared gate code does not make the compiler pipelines identical. The Arena route also has a pre-MIR `OwnershipPass` and an explicit Arena borrow-conflict check.

## 9. Architecture implication

The unification target should not create a second ownership checker. It should define one canonical sequence and data contract:
`TypedProgram → Canonical MIR → Move/Borrow facts → NLL/Region/Borrow validation → Drop elaboration → Drop schedule commit → OwnershipForward gate → Backend`.

Whether `OwnershipPass` remains as an AST precheck or is retired must be decided by proving which obligations it uniquely covers. It must not silently duplicate or contradict the canonical MIR ownership pipeline.

## 10. Evidence quality note

This inventory is source-trace evidence, not a runtime certification. It deliberately does not claim that every branch has been executed or that any ownership route is production-safe.

## 11. Lowerer caller inventory — first-pass classification

A source-wide search of `src` found these non-test / non-unit-test caller groups in addition to direct test calls:

### Legacy lowerer
- Production CLI default: `src/main.rs:2209`.
- Certification path: `src/certification.rs:534`.
- Determinism path: `src/determinism.rs:71`.
- Fuzzer path: `src/fuzzer.rs:463`.
- Regression comparator old runner: `src/regression_harness.rs:378`.
- Internal ownership-gate transport tests and `lib.rs` test module also call it.

### Arena lowerer
- Opt-in CLI: `src/main.rs:1391-1395`.
- Certification path: `src/certification.rs:636-637`.
- Fuzzer path: `src/fuzzer.rs:510-511`.
- Regression comparator Arena runner: `src/regression_harness.rs:506-507`.
- Debug binary `src/bin/debug_e16.rs:33-34`.
- Many direct tests in `arena_to_mir.rs` and integration tests.

This proves both lowerers are not merely dead historical code. They are used by CLI, certification, fuzzing and comparison tooling. Each caller must be classified by intended authority before migration.

## 12. Open caller classification

The above is a first-pass search, not final proof of production status for every module. In particular:
- `certification.rs` must be checked for whether it is release/CI production tooling or only optional certification.
- `determinism.rs` and `fuzzer.rs` must be checked for their call graph and build/test feature constraints.
- Debug binaries and source-internal tests must be separated from shipped product entry points.
- All indirect callers and function pointers remain to be traced.

## 13. Capability audit and executed evidence

A detailed matrix is now recorded in `SH-UNIFICATION-01-CAPABILITY-MATRIX.md`.

### Contradictory authority claims in source comments

- `src/lib.rs:406-425` calls Arena the semantic authority.
- `src/lib.rs:438-452` then runs Legacy `SemanticAnalyzer` and returns Legacy errors as a second rejection gate.
- `src/certification.rs:500-504` describes Legacy as the current authoritative implementation for default binary, `crate::check`, tests and self-host bootstrap.
- The observed default CLI route is a hybrid Legacy semantic traversal + Arena facts/registries + Legacy MIR.

These comments and routes do not describe one consistent authority contract. The actual behavior is dual-veto in Library `check()`, hybrid in default CLI, and Arena-only in opt-in CLI.

### Executed tests

- `e032_differential_parity`: 9 passed / 0 failed. Its catalog printed 10 cases with 6 exact normalized-message agreements and 4 disagreements; catalog and gap tests are informational, so the suite remains green despite those disagreements.
- `e3_g4_f02_alias_parity`: 6 passed / 3 failed. The three failures occur through public `shahin::check()`; source confirms the Legacy second analyzer can veto after Arena analysis. This is concrete observable dual-authority behavior.
- The failing alias tests are retained as evidence; no test was modified or weakened.

### Consequence

The current parity tests cannot authorize a semantic authority switch. A passing test binary is not equivalent to zero parity gaps when some tests only print mismatches. The next gate must fail on unexplained semantic differences and must compare stable structured facts rather than message text alone.

## 14. Three comparison mechanisms are not one certification gate

The audit has now distinguished:
1. `tests/e032_differential_parity.rs`: small semantic corpus; informational mismatch reporting plus category checks.
2. `src/regression_harness.rs`: AST/declaration/semantic counts, coarse MIR function/block/instruction summaries, normalized LLVM IR.
3. `src/certification.rs`: stage comparator; MIR normalization renumbers blocks, while MIR comparison checks only error/function/block/local counts. Runtime comparison checks LLVM IR availability, not execution output.

The certification module's top-level note calls Legacy deprecated/reference-only, but the comment at `run_old_pipeline` calls it current authoritative for default CLI and `crate::check`. This is a second contradictory source comment.

No current comparator inspects the complete MIR instruction semantics plus move/borrow/drop records and source provenance required for ownership equivalence.
