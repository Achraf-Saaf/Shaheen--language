# AO-OWNERSHIP-GATE — REVISION 2 EVIDENCE REPORT (READ-ONLY)

**Status:** Read-only investigation. No implementation. No file/Git changes.

## B1 — One-MIR Identity

**Confirmed (facts):**
- Path A: arena_to_mir produces mir_functions (Vec<MirFunction>). PM created with &mut mir_functions (main.rs 1644-1654). Passes run mutate via PM/context operating on same buffer. Backend: generate_ir_from_mir(&mir_functions, ..., &mut sema, ...) at 1826-1838. Same variable mir_functions is referenced.
- Path B: generate_mir_from_program produces mir_functions (2068-2094). PM gets &mut mir_functions (2156-2166). Backend: generate_ir_from_mir(&mir_functions, ..., &mut sema_arena, ...) at 2344-2355. Same buffer.
- Transformations after MIR creation and before backend (in original wiring): canonicalize, mir-validate, constant-fold, dce, copy-propagation, gvn, licm, then mir-to-ir pipeline elements as registered; backend takes &mir_functions. 

**Observed vs inferred:** Using same variable name proves object identity (same Vec) — **content identity** is not guaranteed by name alone if any pass mutates elements. The question is whether passes actually rewrite MIR functions (canonicalize/optimize generally transform MIR). Current gate point (pre-canonicalize/opt in original wiring) evaluates buffer **before** those transforms; backend sees buffer **after** transforms. Therefore content identity between gate-evaluated and backend-passed MIR is **not provable** at current placement.

**Conclusion:** B1 = **OPEN**. Evidence insufficient to prove content identity at current placement. Require: identify all passes that mutate MIR between proposed gate point and backend; either move gate to post-final-transform (final MIR) or add immutable snapshot + content identity check (hash/marker of shipped MIR) at evaluation vs backend; specify exact comparison.

## B2 — Path B Move-Fact Completeness

**Facts:**
- semantic_arena.rs: nalyze() calls materialize_move_facts(arena,root) at line 1272 (after full walk). Path A uses sema.analyze(...) (main.rs ~1314) — so Path A gets move facts materialized.
- semantic/mod.rs: nalyze_with_arena() (2892-2995) flushes pending structs/enums/traits/impls, sets rena_for_analysis = Some(arena as *mut _), calls nalyze_inner(program). No direct call to rena.materialize_move_facts() visible in nalyze_with_arena. Path B calls nalyzer.analyze_with_arena(&normalized_program, &mut sema_arena) at 1982.

**Conclusion:** B2 = **OPEN**. Path B does not explicitly call sema_arena.materialize_move_facts() after analysis. Completeness is unproven. Need read-only inspection of nalyze_inner to see if it materializes move facts on arena; also confirm whether gate (if placed) evaluates after any such materialization. Cannot infer from Path A.

## B3 — Explicit Production Execution & Verdict Consumption

**Facts:**
- Factory: create_ownership_gate_pass_boxed() exists (mod.rs). impl Pass for OwnershipForward exists (ownership_gate.rs 3279).
- Registration: egister_default_pipelines() (manager.rs 222-236) does **not** register ownership-gate. 
- Execution: Original main.rs has **no** un_pass("ownership-gate", ...) in either Path A or Path B (both paths run canonicalize/validate/opt directly; gate wiring exists in snapshot copies, not necessarily in original A:\wtd\wtd). 
- Consumption: verdict consumed from PassContext.ownership_gate_report.verdict with explicit exit on Reject/Unavailable/missing (per snapshot wiring). No evidence in original driver shows this consumption.
- Authority: no evidence original uses OwnershipPass result as gate authority in these paths.

**Conclusion:** B3 = **OPEN**. 4 claims separated: factory exists (true), registration absent (true), execution absent in original driver (true), consumption absent in original driver (true). Integration requires explicit execution + verdict consumption in both paths; cannot rely on default pipelines.

## Overall
B1: OPEN | B2: OPEN | B3: OPEN  
Implementation authorization: NOT AUTHORIZED  
No files/Git state changed.