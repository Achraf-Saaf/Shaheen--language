# AO-OWNERSHIP-GATE-INTEGRATION — Architecture Contract (REVISION 1)
## Phase 0: Contract Revision Only — NO IMPLEMENTATION

**Status:** CONTRACT READY FOR ARCHITECT REVIEW  
**Implementation:** NOT AUTHORIZED  
**Authority:** Chief Architect | **Executor:** Team 2

## 1. Authority and Objective
OwnershipForward is the sole authority. Tri-state: Accept/Reject/Unavailable. Reject and Unavailable both terminate before backend entry. Unavailable must never become Accept.

## 2. Confirmed Facts (Evidence)

**A. Pass registration (Blocker B)**
- src/ownership_gate.rs: impl Pass for OwnershipForward at 3279 (confirmed).
- src/pass_manager/mod.rs: create_ownership_gate_pass_boxed() exists (factory) — evidence from snapshot; original has same factory pattern.
- src/pass_manager/manager.rs: egister_default_pipelines() (lines 222-236, original) **does not register** ownership-gate. It registers canonicalize/validation/constant-fold/dce/copy-prop/mir-to-ir/gvn/licm and pipelines — no ownership-gate registration. 
- Conclusion (4-way distinction): factory exists; registration is NOT present in default pipelines; execution is NOT automatic via default pipelines; consumption of ownership_gate_report.verdict is the driver’s responsibility.

**B. Path B move facts (Blocker C)**
- src/semantic_arena.rs: nalyze(&mut self, arena: &Arena<Node>, root: NodeId) (1260-1273) calls materialize_move_facts(arena, root) at line 1272 — after full walk.
- src/semantic/mod.rs: nalyze_with_arena(&mut self, program: &Program, arena: &mut SemanticArena) (2892+) flushes pending entries, sets self.arena_for_analysis = Some(arena as *mut _), calls self.analyze_inner(program). It does **not** call rena.materialize_move_facts directly in the shown code. 
- **Fact:** Path A (using sema.analyze) completes move-fact materialization inside SemanticArena::analyze. Path B uses SemanticAnalyzer::analyze_with_arena which delegates to nalyze_inner and relies on arena state; whether authoritative move facts (move_facts/move_fact_ids, canonical move table consumed by gate) are fully materialized before gate consumption is **UNRESOLVED** from current read-only inspection. Minimal additional evidence required: confirm if nalyze_inner triggers move-fact materialization on the arena, or if rena.materialize_move_facts is called after nalyze_with_arena returns (Path B in main.rs does not call it explicitly).

**C. MIR construction & gate placement (Blocker A)**
- Path A (main.rs arena path): builds MIR from arena via rena_to_mir into mir_functions (arena-derived). PM context created with &mut mir_functions. Gate wired after setting pm_ctx.pipeline_stage="mir-pipeline" and runs pass_mgr.run_pass("ownership-gate", ...) consuming pm_ctx.ownership_gate_report — this is **before** canonicalize pass and optimization passes (constant-fold/dce/copy-prop/gvn/licm). Backend IR generation uses the same &mir_functions later (LLVM IR gen receives MIR buffer).
- Path B (main.rs AST path): MIR generated via generate_mir_from_program into mir_functions. PM context created; gate runs (wired) before passes; backend uses same mir_functions.

**Finding:** Current wiring evaluates gate **before** canonicalization/optimization passes. The invariant requires gate evaluates the **final MIR buffer** that enters backend. Canonicalize/optimize may rewrite MIR; if any of these mutate MIR, gate-evaluated buffer != backend buffer. The identity “same Vec variable” is insufficient if contents change. This is **UNRESOLVED** without confirming whether canonicalize/opt/dce/copy-prop etc mutate the MIR functions buffer in the PM execution path used.

**D. Fail-closed & enforcement (Blocker D)**
- Driver consumes ownership_gate_report.verdict (Accept → continue; Reject → exit 1; Unavailable/missing → exit 2). `--force` never overrides the gate (owner ruling D-1). Both paths have gate wiring. Enforcement is at driver boundary before backend entry.

## 3. Revised Proposals (Evidence-backed)

**P1 — Gate registration/execution (resolve B)**
- Factory exists; default pipelines do NOT register gate. Therefore: (a) do NOT assume pass execution via default pipelines; (b) integration must ensure gate executes in both paths (explicit run or registration+execution). Proposal: in each path, after PM is constructed and before passes that may transform MIR into backend form, explicitly run ownership-gate pass (or ensure it’s registered and invoked) and consume report. This matches existing wiring in snapshot.

**P2 — One-MIR Identity (resolve A)**
- Identify “final MIR” as the MIR buffer passed to LLVM IR generation in each path. 
- Options: (1) Evaluate gate **after** all MIR-transforming passes that are allowed to run before backend, but before IR gen — requires verifying no further transforms exist. (2) If transforms must run, gate must evaluate post-transform final buffer. (3) Enforce freeze: do not mutate MIR between gate evaluation and backend entry (document invariant). 
- **Proposal (minimal):** determine exact transform set between current gate point and backend in both paths; if canonicalize/opt mutate MIR, move gate to after final transforms and before IR gen. Otherwise, document immutability guarantee. **AC-6** must compare buffer identity (e.g. pointer/identity marker or content hash of the shipped MIR) at evaluation time vs at backend entry time — not just variable identity.

**P3 — Path B move facts (resolve C)**
- **Minimum evidence required (read-only):** inspect end of nalyze_with_arena and nalyze_inner to see if rena.materialize_move_facts is called; inspect how Path B constructs OwnershipInput (does it rely on arena after analyze_with_arena?). If missing, specify contract requirement: either analyzer must ensure move-fact materialization completes on arena before gate, or caller must call rena.materialize_move_facts after analysis. Do not fabricate fallback.

**P4 — Fail-closed & --force**
- Missing report → Unavailable → exit 2 (no accept). Reject → exit 1. **`--force` never overrides the ownership gate**: the driver halts on any non-`Accept` verdict (`Reject` → exit 1, `Unavailable` → exit 2) irrespective of `--force`. `--force` never bypasses, skips, or short-circuits gate evaluation and never converts `Reject`/`Unavailable` into `Accept`. See the owner ruling D-1 in `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md` (which supersedes the earlier "unless --force" phrasing). This is independent of other validations.

## 4. Concrete Acceptance Evidence (updated)
AC-1 Accept (real binary): fixture reaches backend; evidence includes backend-entry marker and exit behavior.  
AC-2 Reject: real production-path rejection exits nonzero before backend; expected diagnostics present; backend marker absent.  
AC-3 Unavailable: genuine production-path case yields Unavailable with nonzero exit before backend (unit-only insufficient).  
AC-4 --force resistance: rejecting/unavailable fixtures with --force must not become Accept; with `--force` the driver still halts (`Reject` → exit 1, `Unavailable` → exit 2) - `--force` never overrides the gate (owner ruling D-1).  
AC-5 Both paths: demonstrate enforcement on Path A and Path B with real inputs; if one unreachable, document evidence.  
AC-6 One-MIR Identity: prove evaluated buffer == backend buffer (identity marker/hash + trace showing no mutation between).  
AC-7 Missing report: absent report cannot permit backend entry (exit 2).  
AC-8 No obligation regression: existing ownership-obligation behavior unchanged.

## 5. Unresolved Questions (blocking until resolved)
1. **One-MIR Identity:** Do canonicalize/opt passes mutate MIR in the PM paths used? If yes, current gate point is too early.
2. **Path B move facts:** Does nalyze_with_arena (via analyze_inner) ensure materialize_move_facts runs on the arena? If not, when?
3. **Registration:** Integration must not rely on default pipelines registering gate (they don’t). Explicit mechanism needed.

## 6. Phase-0 Status
CONTRACT READY FOR ARCHITECT REVIEW. NOT AUTHORIZED for implementation. No source/tests/fixtures/build/Git ops performed. Original worktree unchanged.