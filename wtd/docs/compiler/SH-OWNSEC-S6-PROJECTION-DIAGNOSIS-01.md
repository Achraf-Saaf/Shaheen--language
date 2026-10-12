# AO-SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01 (READ-ONLY)

**Investigation ID:** AO-SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01  
**Authority:** Chief Architect (READ-ONLY)  
**Parent:** AO-SH-OWNSEC-S6  
**Date:** 2025-10-10  
**Repo toplevel:** `A:/wtd`  
**HEAD:** `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`  
**Branch:** `milestone/i9.3`  
**Working tree:** `243` porcelain entries (pre-existing milestone state) — preserved. No modifications made by this investigation.

---

## 1) Objective and Target

Investigate the still-failing regression:
`ownership_gate::tests::dblfree_projection_move_then_root_drop_is_r2_no_exemption`

**Primary question:** Why does moving a projected field leave the subsequent root-level destruction unsafe/inconsistent with moved ownership?

**Test body (exact):**
```rust
const FIELD_MOVE: &str =
    "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ط = ن.حقل; }";
let (input, mir) = golden_drive(FIELD_MOVE);
let report = OwnershipForward::new(input).evaluate(&mir);
assert!(report.dblfree_sites_checked >= 1, "the sweep must inspect the struct-root drop site");
assert!(report.dblfree_violation_count >= 1, "root drop over a moved field is R2 — projections get NO exemption");
assert!(report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R2));
assert_eq!(report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status, ObligationStatus::Failed);
```
(Source: `ownership_gate.rs:5532–5552`)

---

## 2) Preservation/State Verification

- HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, branch `milestone/i9.3`, toplevel `A:/wtd`. Scoped S6 files: `src/arena_to_mir.rs = MM`, `src/mir_to_ir.rs = M` (pre-existing). Full tree `243` porcelain entries preserved.
- Deliverable `wtd/docs/compiler/SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01.md` did not exist prior to this report (verified). Only this report created.
- Related artifacts: `docs/compiler/SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` (reviewed), `docs/compiler/SH-OWNSEC-S6-EVIDENCE/` (36 files) all preserved.

---

## 3) Trace: semantic move fact, source place, MIR/place mapping

**Semantic producer (`semantic_arena.rs`):**
- `move_fact_for_node(node)` ~3473: lookup canonical FactId only (no fabrication).
- `materialize_move_facts` ~3870 calls `collect_move_facts_at` ~3804. Recorded only at: LetStatement value (Bind, 3814–3817), Infix `=` (Assign, 3817–3837) when LHS is FieldAccess OR bound Identifier of registered type, StructLiteral field values (StructField, 3838–3849), ReturnStatement value (Return, 3850–3859). DFS; facts never re-recorded.
- `maybe_record_move_fact` ~3770–3799: skips if fact already exists for source; requires `root_symbol_of_place(arena, source)` to return Some (places/identifiers/projections are candidates, 3780–3782). Classifies type: Copy→return; Move/Unresolved→record fact (3793–3797).
- `root_symbol_of_place` resolves root symbol of a place (projection chain) — so a projected source like `ن.حقل` is a place node (FieldAccess chain) and is a candidate for move-fact recording at an appropriate host.

**Assignment host (Assign case):** For `متغير ط = ن.حقل;` the assignment is `InfixExpression` with `=`; LHS is Identifier `ط` (bound/registered) so the `if (is_field || is_bound)` branch triggers (3823–3837) and calls `maybe_record_move_fact(..., Assign, *right, node)` where `right` is the RHS node `ن.حقل` (FieldAccess). Since `root_symbol_of_place` accepts projections and type is Move/Str-typed struct field (String), semantic will record a golden `MoveFact` for the **projected source node** `ن.حقل` (hosted at this assignment). That means the golden authority table contains a move event for the projected place `ن.حقل` (root `ن`, projection to field `حقل` in effect).

**Projected-place → MIR-place mapping:** The MIR represents places as `Place::Local { local, projection: Vec<Projection> }` (field/index projections). Lowering must map `ن.حقل` (AST place/expression result location conceptually) to the corresponding MIR place (local `ن`, projection `[Field(field_idx)]`) when storing/loading that field. The carrier’s `consuming_transfer` takes the `op: Operand` (produced by lowering RHS) and inspects `op.place.projection().is_empty()` (1040). Also the record stores `place: (*place).clone()` from the operand (1046).

---

## 4) Transfer lowering and `MirMoveRecord` creation

**`consuming_transfer` (arena_to_mir.rs ~1018–1069):**
```rust
if let Operand::Copy(ty, ref place) = op {
  if place.projection().is_empty() {
    if let Some(fact) = semantic.move_fact_for_node(source_node) {
      mir.add_move_record(MirMoveRecord { place: (*place).clone(), ty, location: Location{block,statement}, terminal, fact: Some(fact) });
      return Operand::Move(ty, (*place).clone());
    }
  }
}
op
```
Key guard: **only flips when projection is empty** (1040–1041). 
- If RHS lowers to an `Operand::Copy(local_n, place_proj=[Field(f)])` (projected field read/value), the `if place.projection().is_empty()` is false → function returns `op` unchanged (remains `Copy`). No `MirMoveRecord` created.
- If RHS lowers to whole-local `Copy(local_n, empty_proj)`, and fact exists → flipped to `Move` and record created with `fact: Some(fact)`, `terminal` propagated.

**Assignment lowering (Identifier LHS, projected RHS):** `lower_assignment` Identifier case (~6599–6626): gets `(rhs, block)=lower_expression(right, ...)` where `right = ن.حقل` (FieldAccess). `lower_expression` for FieldAccess produces an operand representing the field value (often `Operand::Copy` of a temp or conceptually the field location/value) — in any case the returned `rhs` is the operand to be stored into LHS. The code then does:
```rust
let stmt_idx = mir.blocks.get(block).map_or(0,|b|b.instructions.len());
let rhs = self.consuming_transfer(mir, semantic, right, rhs, block, stmt_idx, false);  // right is source_node (ن.حقل)
...
b.push_instruction(Instruction::Assign(place, Rvalue::Use(var_ty, rhs)));
```
(Source: ~6614–6622)

So `consuming_transfer` is called with `source_node = right = ن.حقل` (the projected place node). Semantic has a move fact for this projected node (from Assign host). But the operand `rhs` produced by lowering `ن.حقل` is almost certainly a **projected-place operand** (field access result) — its MIR `place` has `projection = [Field(f)]` (or is represented in a way that `place.projection().is_empty()` is false). Consequently the guard fails and **no flip occurs; operand remains `Copy`**. Also **no `MirMoveRecord` is appended**.

**Field-store assignment case (LHS is FieldAccess):** The other branch (~6628–6752) resolves field target and later calls `consuming_transfer` again with `right` (~6724–6726) when storing into the field place; same guard applies.

**Conclusion (transfer):** The carrier’s move flip is strictly whole-local (`projection().is_empty()` required). Projected moves produce no `Operand::Move` and no `MirMoveRecord`, even though semantic may record a move fact for the projected source node. This is a **provenance/flip-predicate mismatch**: golden authority can see projected-move events, but execution/channel records do not exist for projections.

---

## 5) Drop scheduling, `MirDropRecord` production, consumption

**Drop records from sweep (`arena_to_mir.rs`):**
- `drop_all_active_locals` ~930–1006 iterates locals in reverse `(0..total).rev()` and for each with `needs_drop` pushes `Instruction::Drop(place.clone())` and appends `MirDropRecord { place, ty: decl.ty, location: Location{block, statement = b.instructions.len()}, terminal: false, fact: None }` (~982–996).
- Sweep runs at block ends with guards: implicit main ~2050, `lower_function` ~3755, `lower_method` ~3941, closure ~6523 skip if block already returned; Return arm calls sweep with `val.as_ref()` excluded (~4209) to avoid dropping returned operand.

**For the fixture:** `متغير ن = م { حقل: "ق" }; متغير ط = ن.حقل;` 
- `ن` is a struct local (needs_drop). `ط` gets the field value (moved conceptually). Function ends after assignment; scope-exit sweep drops all active locals in reverse order (including `ن` and `ط` as applicable). Root `ن` is dropped as a whole struct via `Instruction::Drop(Place::local_only(n_local))` with no projection — this is a root drop of the struct value.
- No `MirDropRecord` exists for a “partial drop” of field `حقل`; drops are whole-local `MirDropRecord` entries for locals that are dropped. The sweep is the universal LIFO drop of locals (carrier-only). Field-level drops are handled in IR codegen for `Instruction::Drop` of structs (`emit_field_drops`, mir_to_ir.rs ~2591–2595+), not by creating per-field `MirDropRecord`s.

**OGA consumption (`ownership_gate.rs`):**
- `collect_emitted_moves` ~759–800 scans instructions/terminators and collects every `Operand::Move` with its location (pushes when `Operand::Move` appears). `collect_emitted_drops` ~852–862 collects `Instruction::Drop` sites.
- `effective_record_location`/`effective_drop_location` re-anchor terminal records. Move use-after-move/coverage uses projection-aware place identity (Local+Projection*, ~868–875 context).
- DBLFREE state machine reasons about destruction sites and consumption state. For the test case, the expectation is R2: “root drop over a moved field is R2 — projections get NO exemption”. That means DBLFREE must treat the root drop as violating exactly-once/double-destruction when some sub-representation (field) was moved out. 

**Critical point:** Because the projected move produced **no `Operand::Move` and no `MirMoveRecord`**, the move channel has no record of “field حقل of local ن was moved”. The only move records present (if any) would be whole-local moves. The root `ن` remains a single local dropped whole. Without partial-move records/provenance, the DBLFREE detector cannot see partial consumption of the struct’s substructure via the move-record channel; it sees the struct drop as a normal drop of an initialized local. The test demands projection-aware reasoning (R2) — but the carrier/S6 record model implemented here does not record partial moves at all.

---

## 6) IR nulling and `shahin_free` emission

**Prologue/nulling discipline (`mir_to_ir.rs`):**
- Entry zero-init for non-param `type_needs_null` locals ~2454–2480 via `null_owned_value`.
- `null_moved_place(&place)` nulls moved source slots (called in codegen when operand is Move). 
- `Instruction::Drop(place)` codegen ~2575+: for owned heap paths emits null-guarded `shahin_free`. Free sites: compute i8* from slot, `icmp eq i8*, null`, branch to free or skip; do `call void @shahin_free(i8*)` then store null back (guarded free). Declarations present (~534). `shahin_free` sites observed in fixture IR counts (e.g. v00b has 3). 

**Effect for projected move:** Since no `Operand::Move` was produced, `null_moved_place` is never invoked for the projected source `ن.حقل`. The slot/field backing `ن.حقل` remains non-null (and may still be considered “live” by the struct’s state in the current representation). The root struct `ن` is dropped whole at exit — IR generates field-level drops inside `emit_field_drops` for struct `Drop`; that will free the heap memory backing `حقل` again (if not nulled), producing a double-free. But the move was never recorded/nullified because it was never treated as a Move by the carrier.

This matches the R2 expectation (root drop destroys a moved-out subrepresentation) — the unsafe behavior is real. The test’s failure is that DBLFREE does not currently diagnose R2 for this case (it sees insufficient evidence/recording of partial move). The gap is: no partial-move recording → DBLFREE cannot establish partial consumption.

---

## 7) Compare to control (no partial move)

**Control v00b (`متغير س = "نص"; متغير ب = س;`):** whole-local move `ب = س` flips to `Operand::Move` at assignment (source is whole-local Identifier), carrier appends `MirMoveRecord` with fact. `null_moved_place` nulls source slot `س`. Root/single-local drops happen once; no double-free. DBLFREE/OGA satisfied as expected (clean).

**This case:** projected source, flip guard fails → no Move, no record, no null of projected source → root drop re-destroys the field. DBLFREE expects R2 but implementation’s partial-move tracking is absent.

---

## 8) Root cause (evidenced)

**Primary cause:** **Missing projection-aware move provenance/recording in the carrier**.
- `consuming_transfer` requires `place.projection().is_empty()` (~1040) — flips only whole-local. Projected moves (`a.b = c.d` style RHS projections consumed as moves) are never turned into `Operand::Move` and never produce `MirMoveRecord`.
- `collect_move_facts_at` can record a move fact for a projected source node (place candidate), but the execution/channel (carrier record + `Operand::Move` + nulling) does not exist for projections. This creates an asymmetric channel (golden fact may exist without carrier move record) or simply no partial-move execution record.
- `MirMoveRecord`/`MirDropRecord` model is whole-local centric (records store places; drops are whole-local locals). No partial consumption records (moved fields/subplaces) are emitted.
- Consequently DBLFREE (projection-aware by design intent per test name/doctrine) cannot see partial moves of struct subfields via carrier records — it sees root struct drop as normal. The test expects R2 but evidence is missing.

**Secondary contributing factors (distinctions):**
- Flip predicate is mirrored in semantic (`collect_move_facts_at` hosts mirror carrier flip sites conceptually), but the “whole-local only” constraint exists only in carrier (`consuming_transfer` guard). Tightening semantic to not record facts for projected moves that carrier cannot flip would align channels; loosening carrier to handle projections requires projection-aware move records, nulling of projected slots, and DBLFREE partial-consumption tracking.
- IR drop of struct is field-wise (`emit_field_drops`) but the high-level move consumption state is not propagated to struct drop semantics for partial moves in this model.
- Call/FieldAccess object reads remain Copy (by design). Projection moves are a different case (value moved out of a projected place).

**Evidence references (exact):**
- `semantic_arena.rs`: 3473 (move_fact_for_node), 3770–3799 (maybe_record_move_fact), 3780–3782 (root_symbol_of_place allows projections), 3804–3865 (collect_move_facts_at hosts).
- `arena_to_mir.rs`: 1018–1069 (`consuming_transfer`) — guard at 1040–1041 (`projection().is_empty()`), flip+record at 1042–1061; hosts: Let 4151, Return 4197–4199 (terminal), Const 4521, assignment Identifier RHS 6614–6616, assignment FieldAccess RHS 6724–6726.
- `mir.rs`: 310–355 (`MirMoveRecord`), 774–778 (`add_move_record`).
- `arena_to_mir.rs`: 930–1006 (`drop_all_active_locals`), 982–996 (`MirDropRecord` append).
- `mir_to_ir.rs`: 2454–2480 (prologue), 2575+ (Drop codegen), ~2701–2843 (null-guarded free), 2992+ (`null_moved_place`).
- `ownership_gate.rs`: 759–800 (`collect_emitted_moves`), 852–862 (`collect_emitted_drops`), 868–875 (projection-aware place identity context), 5532–5552 (failing test).

---

## 9) Can current representation soundly support partial moves?

**Short answer:** **Not as-is.** The current carrier record model is whole-local only (no partial-move records, flip guard blocks projections). Supporting partial moves requires nontrivial changes to:

1. **Carrier lowering:** `consuming_transfer` must accept projected places. Flipping `ن.حقل` to a move means: the field value is moved out of that projected place; we need (a) `Operand::Move` (or equivalent partial-move representation) for that projected place, (b) a `MirMoveRecord` that records the **projected place** (Local+Projection chain) and its fact provenance, (c) codegen that nulls the projected source slot/field (`null_moved_place` must handle projections), (d) the flip predicate must be aligned with semantic (semantic already allows projections as place candidates).
2. **Move records:** `MirMoveRecord.place` is `Place` (with projections) — struct allows projection chain (Place is Local+projection). So the data structure supports projections; the code that creates records (`consuming_transfer`) currently refuses to create them for projections.
3. **Drop/DBLFREE:** Need projection-aware consumption tracking. Root drop of struct over a moved field is R2 (test states). DBLFREE must know “field f of local l was moved” → root struct drop that would destroy f again is a violation (R2). Current whole-local drop records are insufficient; DBLFREE needs partial-consumption state derived from partial move records or from place coverage.
4. **UAM/use-after-move:** `place_covered_by_moved(moved, read)` already uses projection-aware identity (ownership_gate.rs ~868–875+ shows place-identity logic). So UAM side has projection-aware coverage; move-record channel is the gap.

**Soundness concerns if extended carelessly:**
- Partial moves create partial initialization state (struct becomes partially valid). Reinit of moved field (`ن.حقل = "ن2"`) must restore that field; root drop becomes legal again only if all moved-out parts are reinitialized or the model treats partial state correctly (test `dblfree_ambiguous_reinit_is_evidence_not_guessed` at 5626+ expects ambiguous reinit → Unavailable, not guessed).
- Nested projections (`a.b.c`) need correct place identity and nulling.
- Overlapping moves: moving field then moving root? Or moving different fields — must be consistent.
- Record location/indexing same rules apply.

Current representation **cannot soundly support partial moves without extending the move-record channel to projected places**. The “whole-local only” is a deliberate conservative constraint in the carrier flip.

---

## 10) Narrowest safe remediation options

### Option A (narrowest conservative): Reject projected moves at carrier/semantic boundary (language-contract choice)
- **Change semantic**: in `collect_move_facts_at`/`maybe_record_move_fact`, do not record move facts for projected source nodes when the carrier cannot flip (i.e. if source place has non-empty projection, treat as non-move transfer or require explicit copy). This aligns golden authority with carrier execution.
- **Carrier**: keep `consuming_transfer` guard as-is (whole-local only). 
- **Effect:** `ن.حقل = ...` as a move would not produce a move fact → treated as Copy by UAM/MOVE/DBLFREE? Or the assignment is not classified as move; then moving a field value out without a move record means the source field remains “owned” by struct and is destroyed at root drop — but also the destination gets a copy; this changes semantics (shallow copy vs move). For `Str` (owned heap) shallow copy creates aliasing/double-free risk — so better to reject via diagnostics.
- **Pros:** Minimal change, preserves whole-local soundness, no new projection-aware DBLFREE logic needed.
- **Cons:** Narrows language (disallows moving from projections). Requires updating tests/docs if language contract expects projection moves.

### Option B (support projections): Extend channel to projected places
- **Carrier**: remove/relax `projection().is_empty()` guard in `consuming_transfer` (1040). When source is projected, flip to `Operand::Move` for that projected place and append `MirMoveRecord` with `place = projected_place` (including projection chain) and same fact provenance.
- **Codegen**: `null_moved_place` must null the projected slot (handle projections; current `null_moved_place` takes `&Place` and operates on local — need to handle field/index projections: null the specific field slot in the struct). Also ensure IR nulling targets the correct memory location.
- **DBLFREE**: extend to reason about partial consumption. Root drop over moved field is R2 (test requires). Need logic: a drop of a place `p` that covers any moved subplace `moved_sub` with no intervening reinit of that subplace is a violation (double-destruction of moved-out part). This is projection-aware coverage of moved sets.
- **UAM/MOVE**: already have projection-aware coverage; records now include projections.
- **Pros:** Matches expected language semantics (move from projection) and the test’s R2 expectation.
- **Cons:** Larger surface (nulling projections, partial state, DBLFREE rules). Risk of subtle partial-init bugs; must satisfy adjacent cases (reinit of moved field, move different fields, nested projections).

### Option C (hybrid): Treat projected moves as evidence gap or require explicit handling — not recommended.

---

## 11) Affected invariants

- **I1 (exactly-once destruction):** Partial moves break whole-local view. Without projection-aware tracking, root drop can destroy moved field again (double-free). 
- **I2 (moved-out never destroyed):** A moved projected subplace must not be destroyed later; root drop is destruction of the whole — must be treated as destroying moved-out part → R2 (violation) is the correct diagnosis under “no exemption”. Test requires R2.
- **I4 (reinit restores):** If projections supported, reinit of moved field must clear partial-move state for that field (test `dblfree_ambiguous_reinit_is_evidence_not_guessed` expects careful handling).
- **UAM/MOVE obligations:** Projection-aware coverage exists but channel incomplete.
- **DBLFREE (OGA_DBLFREE):** Central to this test — needs partial-consumption semantics.

---

## 12) Adjacent cases (brief inspection)

- **move one field, then root drop:** As above — R2 expected (test). Not diagnosable with current channel.
- **move one field, then use remaining field:** Remaining field still valid; struct partially consumed. UAM must allow reads of non-moved subplaces, forbid reads of moved subplace. Projection-aware coverage exists; needs partial-move records to know which subplace moved.
- **reinitialize moved field, then root drop:** Becomes legal again for that field. Test expects ambiguous cases to be Unavailable (evidence gap) rather than guessed — partial state tracking required.
- **nested projections:** If supported, place identity must be correct (Local + chain). Data structures support this; lowering/nulling more complex.

---

## 13) Recommendation (READ-ONLY)

**Narrowest safe path:** **Option A (conservative rejection)** is the least invasive change that preserves soundness of the whole-local model. However, the test `dblfree_projection_move_then_root_drop_is_r2_no_exemption` explicitly expects R2 behavior (projection-aware DBLFREE). That means the language/contract as encoded expects projection moves to be supported with R2 diagnosis.

Given the test is part of the S6 regression set and states “projections get NO exemption”, the intended behavior is **Option B** (projection-aware support) — but it requires extending move-record channel to projected places plus DBLFREE partial-consumption tracking.

**Concrete next steps (non-implementing):**
1. **Align channels (minimal fix direction):** Either stop recording move facts for projected sources (A) to match carrier, OR extend carrier to emit projected move records (B). The asymmetry (semantic allows projections, carrier rejects) is the source of missing evidence.
2. **If B chosen:** Relax `consuming_transfer` guard to allow projections; create `MirMoveRecord` with projected `place`; extend `null_moved_place` to null projected slots; extend DBLFREE to compute partial consumption coverage (moved subplaces) and emit R2 when root drop covers any moved subplace with no reinit. Leverage existing projection-aware identity in UAM.
3. **If A chosen:** Update `collect_move_facts_at`/`maybe_record_move_fact` to not record facts when source has non-empty projection (and/or when carrier cannot flip) — this makes projected moves non-move (Copy) by authority; then the test expecting R2 is inconsistent with this choice and must be revisited by contract.

**Recommendation:** The evidenced root cause is the whole-local-only flip guard in `consuming_transfer` combined with whole-local move-record model. To satisfy the existing test’s expected R2 behavior, the narrowest correct extension is **Option B** (support projected move records) with corresponding DBLFREE partial-consumption logic. However, this is a material change beyond the current S6 scope. If the contract instead intends to disallow projection moves, Option A is appropriate and the test should be adjusted — but that’s a language-contract decision, not a pure implementation detail.

**Status:** `NOT CLOSED — PROJECTION CHANNEL MISSING; REQUIRES CONTRACT DECISION (A vs B)`

---

`SCOPE 6 PROJECTION DIAGNOSIS COMPLETE — READ-ONLY — NO IMPLEMENTATION PERFORMED — AWAITING ARCHITECT DECISION`