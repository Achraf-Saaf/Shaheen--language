# AO-ARENA-INDEPENDENCE-READONLY-INVESTIGATION-01

**Role:** Team 2 — Evidence Executor
**Authority:** Read-Only Investigation
**Scope:** Arena Pipeline independence from SemanticAnalyzer (Legacy Pipeline)
**Status:** IN PROGRESS — Read-only investigation



## Objective

Determine whether the Arena Pipeline (un_arena_pipeline in src/certification.rs) can analyze, build, and run Shahin programs without any semantic dependency on SemanticAnalyzer (legacy pipeline).

This is a read-only investigation. No code, tests, config, or Git state modified.


## 1) Direct calls from Arena path to SemanticAnalyzer

### src/certification.rs - un_arena_pipeline`n- Line ~595+: un_arena_pipeline creates lexer/parser, normalizes (if parser ok), does AST->Arena conversion via convert_program, creates SemanticArena, sets pool, calls sema.analyze(&arena, root). No SemanticAnalyzer instantiation or call found in this function (grep shows only in un_old_pipeline). **PASS: no direct dependency.**

### src/main.rs`n- Line ~21: re-exports rena_to_mir. Line ~1186-1191: Arena path uses crate::arena_to_mir::ArenaToMir. Line ~1797: instantiates SemanticAnalyzer in legacy path (after Arena attempt fails or in different branch). Arena-to-MIR in the Arena flow does not call SemanticAnalyzer directly. **No direct call in Arena branch.**

### src/semantic_arena.rs tests/code
- Many tests in src/semantic_arena.rs use SemanticAnalyzer (e.g., lines ~9607, 9692, 9761, 11080-11122) for comparison/bridge tests. These are test code - they instantiate both paths for testing. Production code in semantic_arena.rs itself does not appear to call SemanticAnalyzer methods as part of normal analysis flow. **Tests only in this file.**


## 2) Module dependencies (use crate::semantic::...)

27 files import from crate::semantic:: (see grep). These include: rena_to_mir.rs, st_to_mir.rs, orrow_check.rs, certification.rs, drop_elaboration.rs, error_reporter.rs, mangling.rs, mir_to_ir.rs, 
ll.rs, object_safety.rs, parity.rs, egression_harness.rs, semantic_arena.rs, serializer.rs, shadow_mode.rs, 	rait_checker.rs, 	rait_resolution.rs, 	ypevar_audit.rs, table.rs.

**Note:** Importing types/utilities from crate::semantic (e.g., ShahinType, enums, trait metadata re-exports) does not imply calling SemanticAnalyzer. Many shared types live in src/semantic/mod.rs. The key question is *runtime/semantic dependency* (does Arena path call methods on SemanticAnalyzer instances), not type imports.


## 3) Arena Pipeline data sources (builtins/traits/generics/ownership)

| Component | Source | Evidence | Status |
|-----------|--------|----------|--------|
| Builtins | crate::builtin_registry (SSOT) | src/semantic_arena.rs:802-852 egister_builtins() uses uiltin_registry::all_builtins(), uiltin_ownership_signatures() used by ownership (:4575-4605). | **Independent** |
| Traits (resolution) | crate::type_inference::trait_registry, TraitAwareSolver | src/shadow_mode.rs uses trait registry; src/type_inference/constraint_gen.rs has trait plumbing. Trait resolution appears to come from type-inference/trait modules, not from SemanticAnalyzer. | **Likely independent** - needs deeper trace |
| Generics | ConstraintGen visitor (src/type_inference/constraint_gen.rs) walks generic params on functions/structs/enums | No obvious call to SemanticAnalyzer for generic handling. | **Likely independent** |
| Ownership/Borrow/NLL/Drop | SemanticArena ownership analysis (ownership_gate, move facts) + rena_to_mir/ownership modules | src/semantic_arena.rs has extensive ownership/move-fact logic; src/arena_to_mir.rs works with arena. Some tests use SemanticAnalyzer.analyze_with_arena as bridge in legacy tests, but production Arena path may not require it. | **Mixed** - ownership logic exists in arena path; bridge method nalyze_with_arena exists on SemanticAnalyzer (used by main legacy path and some tests). Need to confirm if Arena Pipeline calls it. |
| Function/Type resolution | SemanticArena registries + type inference | Arena has its own registries. | **Likely independent** |


## 4) Critical findings

- **No direct call from un_arena_pipeline to SemanticAnalyzer**: Confirmed. Arena pipeline builds its own SemanticArena and calls sema.analyze(&arena, root). certification::run_old_pipeline uses SemanticAnalyzer; un_arena_pipeline does not.
- **main.rs uses both paths**: Main has Arena-to-MIR branch and also has legacy path that calls SemanticAnalyzer.analyze_with_arena(). The Arena branch in main appears to go through ArenaToMir with sema (SemanticArena) - no SemanticAnalyzer call in that specific Arena flow. The legacy flow uses SemanticAnalyzer + nalyze_with_arena + st_to_mir (not ArenaToMir in the same way).
- **Bridge method exists**: SemanticAnalyzer has nalyze_with_arena (used by main legacy path and tests). This is a bridge method that populates SemanticArena using legacy analysis logic - it exists for compatibility/bridging, not proof of Arena dependency on legacy analyzer in the Arena pipeline.
- **Shadow mode is for comparison only**: src/shadow_mode.rs compares engines; it must not be used as a data source for the Arena pipeline to function.
- **Canonical fact extraction gap**: As previously investigated, builtins/traits/generics facts may be missing from new-engine fact extraction while existing in registries - this affects parity reporting, not necessarily runtime independence.


## 5) Conclusion (preliminary)

**Based on static analysis:**
- un_arena_pipeline (src/certification.rs) does **not** instantiate or call SemanticAnalyzer. It uses SemanticArena + Arena AST. **This suggests the Arena pipeline is structurally independent of SemanticAnalyzer.**
- The Arena semantic analysis uses shared SSOT registries (uiltin_registry, trait registries) and its own logic. SemanticArena has its own type inference/analysis code.
- The main binary appears to have both paths; the Arena branch does not call SemanticAnalyzer directly.

**However, independence is not fully proven:**
- **Bridge usage**: SemanticAnalyzer.analyze_with_arena is used by the legacy path in main. Some code/tests use it. Need to confirm no production Arena code path calls it.
- **Shared types/imports**: Many files import from crate::semantic for types - this is normal (shared type system), not dependency.
- **Hidden dependencies**: Need to trace actual runtime behavior on real Shahin programs (builtins, traits, generics, ownership, complex cases).
- **Fact extraction vs capability**: Missing facts in comparison don't mean missing capability - but need to verify.

**Recommendation:** Run read-only tests with un_arena_pipeline on representative Shahin programs (builtins like ??????_???, traits, generics, ownership cases) and compare behavior. The structural evidence suggests independence is plausible; runtime verification is needed to confirm.**n
**STOP after delivering this report.**

