# AO-ARENA-INDEPENDENCE-DEEP-TRACE-READONLY-01

**Role:** Team 2 — Evidence Executor
**Authority:** Read-Only Investigation (DEEP TRACE)
**Scope:** Arena Pipeline full call-chain vs Legacy Pipeline (SemanticAnalyzer)
**Status:** IN PROGRESS — Read-only
**Goal:** Find every dependency (direct/indirect), fallback, or data-feeding between Arena path and Legacy path.


## A. Entry point trace: un_arena_pipeline`n
**File:** src/certification.rs:595-680`n

**Findings (A):** No use crate::semantic::SemanticAnalyzer, no instantiation, no method calls. Uses SemanticArena, ArenaToMir, mir_validator, generate_ir_from_mir. Passes &sema (SemanticArena) to ArenaToMir. IR generation uses a fresh SemanticArena (type_arena) - likely for type info, not calling SemanticAnalyzer.


**Trace B - SemanticArena::analyze:**
- Calls egister_primitive_types(), egister_builtins() (uses crate::builtin_registry), pre_register_functions(arena, root), isit_node(arena, root).**n- Then efresh_type_properties(), materialize_move_facts(arena, root).**n- No call to SemanticAnalyzer. Uses Arena visitor pattern over Arena<Node>.**n

**Trace C - Visitor pattern:** SemanticArena implements ArenaVisitor (imported), has ~54 isit_* methods. nalyze() calls isit_node(arena, root). This is its own traversal/analysis logic, not delegating to SemanticAnalyzer.**n

**Trace D - rena_to_mir.rs:** Uses SemanticArena (&sema) passed in. No calls to SemanticAnalyzer. No nalyze_with_arena. Works with arena data.**n

**Trace E - MIR/IR/PassManager/MIR validator:** No direct calls to SemanticAnalyzer found. These operate on MIR/IR.


**Trace F - main.rs:** Line ~1797 is in the legacy branch (after Arena branch). Arena branch uses SemanticArena + ArenaToMir, no SemanticAnalyzer. No automatic fallback to Legacy on Arena failure - on semantic failure in Arena branch it exits unless --force. Shadow mode runs for comparison only.


## 4) Builtins / Traits / Generics / Ownership

| Area | Evidence | Assessment |
|------|----------|------------|
| Builtins | SemanticArena::register_builtins() uses crate::builtin_registry::all_builtins() (SSOT). Ownership uses uiltin_ownership_signatures(). | **Source independent** (uses shared SSOT). Runtime usage needs verification but source of truth is shared, not SemanticAnalyzer. |
| Traits | Trait resolution uses 	rait_registry/TraitAwareSolver. Shadow mode feeds trait registry. No SemanticAnalyzer calls found. | **Likely independent** - needs deeper trace of trait bound checking in Arena visitor. |
| Generics | ConstraintGen handles generics; Arena visitor handles generic params. No SemanticAnalyzer calls. | **Likely independent** - needs verification. |
| Ownership/Borrow/NLL/Drop | Arena has ownership analysis, move facts, ownership gate integration. rena_to_mir uses arena data. nalyze_with_arena bridge exists on SemanticAnalyzer but used by legacy path/tests. | **Mixed** - significant logic in arena, but bridge exists; need to ensure no runtime call chain. |


## 5) Shadow Mode feeding

In main.rs Arena branch: un_shadow called with Arena AST and interner; results used for comparison/printing only. No assignment back to sema or pipeline state that would make Arena depend on Legacy. extract_old_facts takes &SemanticArena (the Arena's own semantic state) as 'old' in shadow comparison - this is comparing Arena-vs-TypeEngine, not feeding Legacy into Arena. **No feeding observed.**


## Final Verdict

| Independence | Status | Rationale |
|--------------|--------|-----------|
| **Structural Independence** | **PARTIALLY VERIFIED — STRONG EVIDENCE** | un_arena_pipeline has no SemanticAnalyzer instantiation/calls. SemanticArena::analyze uses Arena visitor over Arena<Node>, calls uiltin_registry, has own registries. ArenaToMir works with SemanticArena. Main Arena branch uses ArenaToMir, no fallback to Legacy on errors (exits unless --force). |
| **Semantic Independence** | **NOT YET VERIFIED** | Core infrastructure exists independently, but completeness for traits/generics/ownership/borrow/NLL/drop not fully proven. Shared SSOT registries are fine if used independently. Fact extraction gaps suggest comparison layer incomplete but don't prove capability missing. Need deeper verification of actual logic completeness. |
| **Operational Independence** | **NOT YET VERIFIED** | No automatic fallback found in main Arena branch. But end-to-end execution of diverse real programs not tested in this read-only trace. Need to confirm no other fallback paths exist. |

**Recommendation:** Legacy removal NOT APPROVED. Keep as reference until Semantic and Operational independence are verified with concrete evidence.

**STOP after delivering this report.**

