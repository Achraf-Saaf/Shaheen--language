# AO-ARENA-INDEPENDENCE-READONLY-INVESTIGATION-02

**Role:** Team 2 — Evidence Executor
**Authority:** Read-Only Investigation
**Scope:** Full independence of Arena Pipeline (structural/semantic/operational)
**Status:** IN PROGRESS — Read-only investigation



## Objective

Prove or disprove whether the Arena Pipeline can analyze, build, and run Shahin programs independently of the Legacy Pipeline (SemanticAnalyzer). Use the three-way distinction: Structural, Semantic, Operational independence.

**Restrictions:** No source edits, no test edits, no --force, no Git mutations. Read-only investigation only.


## Architecture (three forms of independence)

| Form | Question | Status (from Investigation-01) |
|------|----------|--------------------------------|
| **Structural Independence** | Can Arena build its own analysis path without creating SemanticAnalyzer? | PARTIALLY VERIFIED — STRONG EVIDENCE |
| **Semantic Independence** | Does Arena have complete, independent logic for types/inference, traits/generics, builtins, function resolution, ownership/borrow/NLL, drop elaboration? | NOT YET VERIFIED |
| **Operational Independence** | Can a user run Shahin programs end-to-end (analyze?build?execute) via Arena only, with no reliance on Legacy or silent fallback to Legacy on failure? | NOT YET VERIFIED |


## 1) Call chain trace from un_arena_pipeline`n
### Entry point
- src/certification.rs:595+ un_arena_pipeline(source: &str) -> ArenaPipelineOutput: lexer/parser, normalize if ok, convert_program ? (arena, root), let mut sema = SemanticArena::new(); sema.set_pool(pool); sema.analyze(&arena, root); Then MIR via ArenaToMir::new(&sema).generate_mir(&arena, &sema, root), validation, LLVM IR via generate_ir_from_mir with &mut SemanticArena::new()? Wait - looking back at certification.rs: after MIR, it creates a new SemanticArena for IR generation? Let us check.


### Trace summary
- un_arena_pipeline (certification): no direct SemanticAnalyzer calls. Uses SemanticArena::analyze, ArenaToMir, generate_ir_from_mir with fresh SemanticArena.**n- SemanticArena production code: mostly self-contained; uses uiltin_registry, internal registries, ownership logic. Some tests use SemanticAnalyzer.analyze_with_arena as bridge (test-only in effect).**n- main.rs Arena branch (lines ~1186-1191): uses ArenaToMir::new(&sema).generate_mir(&arena, &sema, root) with sema: SemanticArena - no SemanticAnalyzer call. Legacy branch uses SemanticAnalyzer.analyze_with_arena.**n

## 2) Legacy fallback in main.rs

main.rs structure (from earlier inspection): has Arena path that goes through convert_program, builds SemanticArena, does Arena analysis, then MIR via ArenaToMir. The legacy path does SemanticAnalyzer.with_stdlib + nalyze_with_arena + st_to_mir (generate_mir_from_program). The codebase shows both paths exist in main; need to see exact branching logic.

## 2) Legacy fallback analysis (main.rs)

From inspection:
- Arena branch (if use_arena { ... }): Does AST->Arena conversion, runs shadow_mode (comparison only), creates SemanticArena, calls sema.analyze(&arena, root). If !sema.valid && !use_force -> prints error and std::process::exit(1). Does NOT call SemanticAnalyzer. Uses ArenaToMir to generate MIR from arena. Proceeds with Arena MIR through NLL validation, MIR validation, verification, PassManager, etc. No visible call to legacy ast_to_mir::generate_mir_from_program in this branch.
- Legacy branch: Calls SemanticAnalyzer.with_stdlib(...), analyzer.analyze_with_arena(&normalized_program, &mut sema_arena), flushes to session, exits if errors. Then uses ast_to_mir::generate_mir_from_program.

Finding: In the Arena branch, there is no automatic fallback to Legacy on semantic errors - it exits unless --force. Shadow mode runs but only prints comparison; it does not feed facts back to make Arena work. The code shows two separate branches. Whether they are mutually exclusive depends on flags/flow, but structurally no silent fallback is visible in the Arena branch.

## 3) Shadow Mode - does it feed Arena?

In main.rs Arena branch: after sema.analyze, it runs shadow_mode::run_shadow on the Arena AST (before pool moved? It passes &session.interner which is still the pool at that point - looks like it runs shadow before moving pool to sema). It extracts old facts from sema and compares. Shadow result is printed but not used to modify sema or to make the pipeline continue. **No feeding back observed. Shadow appears to be for comparison/verification only.**


## 4) Indirect dependencies on SemanticAnalyzer

Searched for calls from Arena path components to SemanticAnalyzer methods/instances: un_arena_pipeline has none. SemanticArena production code has none (only tests/bridges). ArenaToMir uses &SemanticArena - doesn't call SemanticAnalyzer. Shared types from crate::semantic are imported by many files (including arena-related ones) but that's type reuse, not semantic dependency. **No direct/obvious indirect call chain from Arena analysis to SemanticAnalyzer found in read-only trace.**


## 5) Verdict (per three forms)

| Form | Verdict | Evidence |
|------|---------|----------|
| Structural Independence | **PARTIALLY VERIFIED — STRONG EVIDENCE** | un_arena_pipeline doesn't create/call SemanticAnalyzer. SemanticArena has its own analyze path. Arena branch in main uses ArenaToMir with SemanticArena. |
| Semantic Independence | **NOT YET VERIFIED** | Builtins use uiltin_registry (shared SSOT) - plausible. Traits/generics/ownership have logic in arena modules but need to confirm completeness vs legacy. Fact extraction gaps suggest comparison incomplete; doesn't prove missing capability but doesn't prove completeness. |
| Operational Independence | **NOT YET VERIFIED** | Arena branch in main has no automatic fallback to legacy on errors (exits unless --force). Shadow is comparison only. But end-to-end execution of real programs not tested in this read-only trace; need to verify actual program execution. Legacy branch exists separately. |


## 6) Next steps (read-only, as requested)

1. **Trace call chains deeper**: From SemanticArena::analyze through all functions it calls to confirm no path reaches SemanticAnalyzer.
2. **Check MIR/codegen dependencies**: Trace ArenaToMir, mir_to_ir, pass_manager usage in Arena path - any calls to legacy semantic?
3. **Test real programs**: Run un_arena_pipeline on representative cases (builtins, traits, generics, ownership) and see if they work. Document what works/fails.
4. **Confirm no hidden fallback**: Check all code paths in main - is there any code that switches from Arena to Legacy based on failure conditions?
5. **Verify Shadow doesn't feed**: Already checked - appears no. Confirm no other code does this.

**Legacy removal:** NOT APPROVED. Continue to keep legacy as reference until all three forms verified.

**STOP after delivering this report.**

