# SH-UNIFICATION-01 — Entry-Point Matrix
## Initial verified routing matrix (2026-11-04)

| Entry point | Parser / AST | Semantic authority actually invoked | MIR / ownership route | Current classification |
|---|---|---|---|---|
| CLI default | Legacy parser + normalized AST | `SemanticAnalyzer::analyze_with_arena`; internally calls legacy `analyze_inner`, while registering/storing metadata in Arena | `generate_mir_from_program` (legacy AST-to-MIR) with Arena-derived compatibility views and AST-materialized move/borrow facts | **Hybrid default production route** |
| CLI `--arena` | Legacy parser + conversion to `Arena<Node>` | `SemanticArena::analyze` | `OwnershipPass` + `ArenaToMir::generate_mir` + Arena branch NLL/Drop checks | **Opt-in experimental route** |
| CLI `--compare` | Shared source passed to harness | `run_old_pipeline` and `run_arena_pipeline` | Compares pipeline snapshots | **Comparison utility, not production compilation** |
| Library `check()` | Parser + normalized AST + Arena conversion | Runs `SemanticArena::analyze` and then `SemanticAnalyzer::analyze` independently | This API returns semantic acceptance/errors; it does not prove executable/MIR parity | **Dual semantic gate** |
| Library `check_for_lsp()` | Delegates to LSP lint | Same composite LSP path below | Same LSP ownership diagnostic path | **Adapter to composite tooling analyzer** |
| LSP diagnostics (`lsp::lint::analyze`) | Parser + normalized AST + Arena conversion | Legacy analyzer + Arena analyzer; Arena primary, Legacy supplemental/deduped | Arena `OwnershipPass` | **Composite diagnostics path** |
| LSP symbols | Parser + normalized AST + Arena conversion | Arena analyzer | Arena symbol visitor + lexical recovery/backfill | **Arena-only semantic tooling path** |
| Direct integration/unit tests | Varies by fixture | Many directly instantiate Legacy analyzer or SemanticArena | Both MIR lowerers called directly | **Mixed test harnesses; caller intent must be classified** |

## Evidence anchors

- CLI flag parse: `src/main.rs:774`.
- `--arena` guard: `src/main.rs:1232-1234`.
- Arena analysis: `src/main.rs:1261-1274`.
- Arena ownership: `src/main.rs:1326-1358`.
- Arena MIR: `src/main.rs:1391-1395`.
- Arena NLL/drop: `src/main.rs:1449-1499`.
- Arena branch return: `src/main.rs:2071-2074`.
- Default hybrid semantic entry: `src/main.rs:2084-2100`.
- Default AST-to-MIR: `src/main.rs:2151-2216`.
- `analyze_with_arena` implementation: `src/semantic/mod.rs:3462-3565`.
- Legacy analyzer shared body: `src/semantic/mod.rs:3568-3574`.
- Library `check`: `src/lib.rs:384-455`.
- Library `check_for_lsp`: `src/lib.rs:460-469`.
- LSP composite semantic/ownership route: `src/lsp/lint.rs:100-202`.
- LSP symbols Arena route: `src/lsp/symbols.rs:680-695`.
- LSP document caller: `src/lsp/document.rs:26-28`.
- IDE README integration note: `shahin_ide/README.md:151`.
- Comparator: `src/regression_harness.rs:601-816`.

## Required follow-up before final approval

This is a source-proven initial matrix, not yet the complete caller inventory. Still required:
1. All public APIs and CLI subcommands/flags.
2. IDE process/IPC runtime call graph.
3. Tests split into unit, integration, production-shape and source-text guard tests.
4. Non-test callers for each MIR lowerer and ownership component.
5. Exact backend routing and any alternate compile entry points.
6. Drop/NLL/ownership gate path comparison.

Do not use this matrix alone to authorize migration or delete a route.

## Ownership route detail

| Entry point | Pre-MIR ownership | MIR lowering | NLL / Drop | Final gate |
|---|---|---|---|---|
| CLI default | Legacy semantic analysis plus Arena-backed fact materialization | Legacy `generate_mir_from_program` | AstToMir runs automatic/escape drops, Drop elaboration, NLL/move/region checks and borrow_check; commits Drop schedule | `OwnershipForward` on MIR with canonical facts from `SemanticArena` |
| CLI `--arena` | Arena `OwnershipPass` | `ArenaToMir::generate_mir` | CLI runs NLL/move validation and shared Drop elaboration, then commits Drop schedule | Arena borrow-conflict check + `OwnershipForward` with Arena facts |
| LSP lint | No MIR lowering in this lint route | None | No compiler MIR Drop pipeline shown in this route | Arena `OwnershipPass` diagnostics |
| Library `check()` | Dual semantic analysis | No MIR in this API | Not certified by this API | Semantic error return only |

The same `OwnershipForward` gate is reused in both CLI branches, but the upstream MIR and fact sources are different. This is a shared verifier over non-identical evidence, not a unified compilation path.

## Additional lowerer callers

| Caller | Legacy lowerer | Arena lowerer | Classification |
|---|---|---|---|
| Certification | `certification.rs:534` | `certification.rs:636-637` | Cross-pipeline certification tooling; exact execution role still under review |
| Determinism | `determinism.rs:71` | Not found in first-pass direct-constructor search | Additional Legacy consumer; classify build/runtime role |
| Fuzzer | `fuzzer.rs:463` | `fuzzer.rs:510-511` | Dual-pipeline fuzzing path |
| Regression harness | `regression_harness.rs:378` | `regression_harness.rs:506-507` | Intentional test/comparison oracle |
| Debug binary | Not found | `src/bin/debug_e16.rs:33-34` | Debug/tooling consumer |
| Unit/integration tests | Many | Many | Must be classified as contract tests, direct unit tests or stale tests |

This table is a first-pass direct-reference inventory. It is not yet the complete indirect caller graph.

## Authority veto evidence

The Library `check()` row should be read as a dual-veto path, not “Arena primary with harmless Legacy telemetry”:
- Arena diagnostics are collected and can reject.
- Legacy analysis is still executed.
- Any Legacy error also returns `Err`.

The test `e3_g4_f02_alias_parity` has 3 failures out of 9 when invoking this public API, including `خيار<عشري>` and `عدد64` cases. This makes the Legacy second pass behaviorally authoritative for any case it rejects.

Source comments conflict:
- `lib.rs:406` labels Arena authority.
- `certification.rs:500-504` labels Legacy current authority.
The contract must replace both conflicting descriptions with one approved architecture statement after migration, not before.
