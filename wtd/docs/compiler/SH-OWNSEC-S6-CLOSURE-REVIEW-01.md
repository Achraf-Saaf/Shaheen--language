# SH-OWNSEC-S6 CLOSURE REVIEW 01 (READ-ONLY AUDIT)

**Audit ID:** AO-SH-OWNSEC-S6-CLOSURE-REVIEW-01  
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)  
**Date:** Sat Oct 10 2026  
**Branch:** `milestone/i9.3`  
**HEAD:** `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`  
**Repo toplevel:** `A:/wtd`  
**CWD (context):** `A:/wtd/wtd`  
**Policy:** ABSOLUTELY READ-ONLY. No modifications to source/tests/contracts/evidence; no stage/commit/reset/clean/restore/stash. Only new deliverable permitted. Treat 424+ pre-existing uncommitted milestone changes as protected.

---

## 1) Preservation / Baseline Verification

**Observed state (read-only):**
- `git rev-parse --show-toplevel` = `A:/wtd`; `git rev-parse --git-dir` = `A:/wtd/.git`.
- Full working tree: `242` porcelain entries (pre-existing milestone dirtiness), `38` staged entries, `2` stashes (pre-existing: stash@{0} WIP on `milestone/i9.3`, stash@{1} WIP on `milestone/i9.3`). `src/ownership_gate.rs` shows `??` (untracked) — this is pre-existing milestone state; not created by this audit.
- Scoped to S6 target files (unchanged by this audit): `src/arena_to_mir.rs` = `MM` (staged+unstaged), `src/mir_to_ir.rs` = ` M` (unstaged). `git diff --stat -- src/arena_to_mir.rs src/mir_to_ir.rs` = `wtd/src/arena_to_mir.rs | +8457/-1614`, `wtd/src/mir_to_ir.rs | +4862/-1614` (total +11705/-1614) — this is the accumulated uncommitted milestone state (not just S6), and is preserved.
- Deliverable target: `docs\compiler\SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` does **NOT** exist (verified). No other files created/modified by this audit.
- Evidence artifacts present (36 files) under `docs\compiler\SH-OWNSEC-S6-EVIDENCE\`; `docs\compiler\SH-OWNSEC-S6-CLOSURE-EVIDENCE-03.md` also present. Legacy IR pairs (`legacy_prev_*` vs `legacy_s6_*`) are byte-identical for v00a/v00b/v04 (verified).

**Baseline reconstruction:** Full pre-existing totals (1626/61/7) came from a deleted sandbox (`A:\s6_prev_work`) — not reproducible in current dirty tree. However, identity-level reconciliation is feasible: the 29 `lib_failures_s6.txt` names are exactly the intersection of preserved pre-existing failure list minus 32 fixed; union 61 = pre-existing. This matches.

---

## 2) Test Matrix Reproduction (current tree)

| Suite | Result (current) | Match to retained evidence |
|---|---|---|
| `cargo test --lib --locked -j 2` | 1658 passed / 29 failed / 7 ignored | 29 failing names == `lib_failures_s6.txt` exactly (0 diffs). Union with `lib_fixed_by_s6.txt` (32) = 61 = `lib_failures_preexisting.txt`. |
| `cargo test --test sh_ownsec_01_adversarial --locked -j 2` | 33 passed / 3 failed | Failures: `ownsec_10_move_in_loop_body_rejected`, `ownsec_15_match_copy_reuse_accepted`, `ownsec_19_struct_copy_field_reuse_accepted` — identical to `ownsec_s6.log` and `ownsec_preexisting.log`. |
| `cargo test --test sh_soundness_audit --locked -j 2` | 3 passed / 0 failed | Matches `soundness_s6.log` (3/0). |

**Conclusion (A):** Test identity and counts reproduce exactly the retained S6 state.

---

## 3) Evidence A – Move provenance & 6 transfer hosts

**Sources (observed):**
- `semantic_arena.rs`: `move_fact_for_node(node)` at ~3473 (lookup canonical FactId; no fabrication). `materialize_move_facts` at 3870 calls `collect_move_facts_at` 3804 which records facts only at: `Node::LetStatement { value, .. }` (Bind, ~3814–3817), `Node::InfixExpression { .. }` with `=` (Assign, ~3817–3837) when LHS is FieldAccess OR bound Identifier of registered type, `Node::StructLiteral { fields, .. }` (StructField, ~3838–3849) recording each field value, `Node::ReturnStatement { value, .. }` (Return, ~3850–3859). Walk is DFS over arena; facts not re-recorded.
- `arena_to_mir.rs`: `consuming_transfer(source_node, op, block, statement, terminal)` ~1018–1069 flips `Operand::Copy`→`Operand::Move` **only** if `op` is Copy of a whole-place (no projection, ~1040–1041) and `semantic.move_fact_for_node(source_node)` exists (~1042). It appends `MirMoveRecord` with `fact: Some(fact)`, `terminal` propagated, and returns `Operand::Move`. Absence of fact is preserved as `Copy`. `add_move_record` in `mir.rs` ~774–778.

**6 transfer hosts (all call `consuming_transfer` with correct `terminal`):**
1. `LetStatement` (~4151): `let rhs = self.consuming_transfer(..., *value, rhs, block, stmt_idx, false);` — `stmt_idx` = current block instruction len before pushing Assign.
2. `ReturnStatement` (~4197–4199): `terminal_idx = mir.blocks.get(new_block).map_or(0, |b| b.instructions.len()); let op = self.consuming_transfer(..., *v, op, new_block, terminal_idx, true);` — terminal move; OGA re-anchors via `effective_record_location` (ownership_gate.rs ~731–740).
3. `ConstStatement` (~4521): same non-terminal call with current block index.
4. `StructLiteral` field values (field-store push path ~6724–6726 in assignment-to-field case context) and field sources processed such that each StructField value host flows through transfer at the point where RHS is consumed by construction/store — host location `field_stmt_idx` = current instruction len, `terminal: false`. (Also see StructLiteral lowering structure ~5192+ commentary.)
5. `lower_assignment` Identifier RHS (~6614–6616): assignment to bound Identifier calls `consuming_transfer(right, rhs, block, stmt_idx, false)` before emitting Assign to local place.
6. `lower_assignment` FieldAccess RHS (field store) (~6724–6726): when field target is resolved, `field_stmt_idx = current instruction len`; `let rhs = self.consuming_transfer(..., right, rhs, cur, field_stmt_idx, false);` then emit Assign to projected field place.

**Evidence labels (observed):** Proven (Proven where code matches). 
- No call-argument lowering path invokes `consuming_transfer` (CallExpression args ~5516–5524: just push `arg_op` from `lower_expression`). FieldAccess object read is lowered to `obj_op` (~6630, ~6702) and passed through `FieldAccess { object: obj_op.clone(), ... }` without flip.
- `consuming_transfer` only flips whole-place Copy (~1040–1041); projection-moved values are not flipped by this single-path rule.

**Status (A):** **Proven** that facts exist only at Bind/Assign/StructField/Return (by `collect_move_facts_at`). Transfer flips only when fact present and whole-place. Call args and FieldAccess object reads remain `Copy` (by inspection). Projection moves not flipped by the whole-place guard — see D.4.

---

## 4) Evidence B – OGA record channels (mir.rs / ownership_gate.rs)

**Sources:**
- `mir.rs`: `MirMoveRecord` ~310–355 (place, ty, location, terminal, fact: Option<FactId>). `add_move_record` ~774–778. `MirDropRecord` ~342–359. 
- `arena_to_mir.rs`: drop sweep appends `MirDropRecord` at ~982–996: `terminal: false`, `statement = b.instructions.len()` at time of pushing `Instruction::Drop`, `fact: None`. Order is LIFO reverse iteration over locals (930–1006). 
- `ownership_gate.rs`: `effective_record_location` ~731–740 re-anchors terminal move records to block final instruction count (terminator index). `effective_drop_location` ~747–756 (mirror). `collect_emitted_moves` ~759–800 scans instructions and terminators, pushes any `Operand::Move` with location. `collect_emitted_drops` ~852–862 collects `Instruction::Drop` sites by location. Move use-after-move/coverage logic references projection-aware identity (place identity Local+Projection*, ~868–875+ context).

**Evidence (observed):**
- Carrier-only record appends: `MirDropRecord` created only in `drop_all_active_locals` sweep (arena_to_mir). Move records created only inside `consuming_transfer` when fact exists.
- Terminal Return: move record marked `terminal: true` with provisional `statement` index (4197) and re-anchored by OGA. 
- Schedule↔emission: tests `ac_drop_i_3_inv_d_i_3_schedule_emission_1to1` (ownership_gate.rs 5199–5226) assert `emitted.len()==f.drop_records.len()` and locations align 1:1; `ac_drop_i_8_carrier_only_preserves_lifo_and_never_invents` (5404–5423) asserts LIFO record order; `ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan` (4216–4227) asserts return-host move is collected at terminator index.

**Status (B):** **Proven** that record channels (move records at flip sites with fact provenance; drop records from real sweep) exist and are consumed by OGA with terminal re-anchoring. 1:1 alignment tests pass (32 fixed tests include these).

---

## 5) Evidence C – Null discipline, prologue zero-init, null-guarded free

**Sources:**
- `mir_to_ir.rs`: prologue zero-init ~2454–2480: if `mir.typed_locals_count > 0`, loop over `mir.param_count..mir.locals.len()`; for each local with `local_shahin_types.get(idx)` having `self.type_needs_null(&shahin_ty)` true, call `self.null_owned_value(idx, &base_type, &shahin_ty, &[0])`. Gated on Arena carrier (`typed_locals_count` set only by ArenaToMir) — legacy byte-identical.
- `type_needs_null` ~2958–2988: returns true for `Str | Pointer | Array(..) | Future(_) | Region(_)`; recurses into Struct/Enum/Optional/Generic fields/variants/params.
- `null_owned_value` / `null_owned_field` / `null_moved_place` present (~2992 onward). `null_moved_place(&place)` nulls the moved source slot after move (invoked in codegen paths when operand is Move; observed call sites around move handling).
- Drop codegen: `Instruction::Drop(place)` handling ~2575–2620+ emits field-level drops via `emit_field_drops` and for pointer/string/owned heap paths produces null-guarded `shahin_free`. At ~2701–2719 and ~2828–2843: compute `i8*` from slot, `icmp eq i8* %, null`, branch to `fdrop_free_%` or `fdrop_skip_%`; `fdrop_free_%` does `call void @shahin_free(i8* %)` then branches to skip; `fdrop_skip_%` stores null back to the slot. `shahin_free` declaration present (~534).
- Return sweep exclusion: `arena_to_mir.rs` ~3755, 3941, 6523 guard `drop_all_active_locals` with `!block_already_returned`; ~4209 calls sweep with `val.as_ref()` excluded (exclude returned operand). Also implicit main guard ~2050.

**Runtime IR evidence (current tree re-run):** For v00a/v00b/v00c/v02/v04/v05 the generated `output.exe.ll` contains `@shahin_free` sites and the null-guard structure; `shahin_free_sites` counts: v00a=2, v00b=3, v02=3, v04=3, v00c/v03/v05=1. All runtimes clean (5× each, exit 0, no `0xc0000374`).

**Status (C):** **Proven**. Prologue zero-init exists and is gated; every `shahin_free` is null-guarded; moved sources nullified via `null_moved_place`; Return host sweep exclusion prevents premature destruction.

---

## 6) Evidence D – Invariant matrix (by requirements)

Six mandatory invariants and D rows 1–10 (from architect):
- D1: exactly-once destruction
- D2: moved-out never destroyed  
- D3: uninit/branch-uninit never dropped
- D4: reinit restores
- D5: return escape
- D6: cleanup preserved (and D rows 1–10 mapping)

Mapping tests observed:
- `ac_drop_i_3_inv_d_i_3_schedule_emission_1to1` (5199–5226) — 1:1 schedule↔emission; order-preserving.
- `ac_drop_i_4_inv_d_i_6_moved_from_drop_not_counted` (5228–5245) — moved-from drop legitimate; no missing/double.
- `ac_drop_i_5_inv_d_i_5_double_drop_rejects` (5248–5276) — double-drop → Failed/Reject.
- `ac_drop_i_8_carrier_only_preserves_lifo_and_never_invents` (5404–5423) — LIFO/order preserved.
- `ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan` (4216–4227) — Return host terminal move; record anchored correctly.
- `ac_move_clean_string_transfer_is_classified_true_move_satisfied` (4345–4375) — true move, verdict Accept (with DBLFREE closed).
- `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (5532–5552) — **STILL FAILING** (pre-existing; in `lib_failures_s6.txt`, not fixed). Tests projection move then root drop gives DBLFREE-R2.
- `dblfree_uninitialized_drop_is_r3` — fixed (part of fixed battery). `dblfree_reinit_after_consumption_is_initialized_clean` — fixed (by evidence lists).

Runtime reproduction:
- v02 bounded (move in loop) crashed pre-fix with `0xc0000374`; current tree: exit 0, 5× clean, `shahin_free_sites=3`, MIR shows single sweep (not duplicated). v04 bounded+break same clean.

D rows (observed):
- D.1: Bind/Let → consuming_transfer at Let host when fact exists. **Observed: Proven**.
- D.2: Assignment Identifier/Field → consuming_transfer at assignment hosts. **Observed: Proven**.
- D.3: StructLiteral field values → fact at StructField, flip via transfer. **Observed: Proven**.
- D.4: Return → terminal transfer at 4199. **Partial** — whole-local/anchored moves flip; **partial/projection moves**: `dblfree_projection_move_then_root_drop_is_r2_no_exemption` remains failing. So D.4 **Partially Proven** (not fully established).
- D.5: Call arguments → never flipped (no consuming_transfer in call lowering 5516–5524). **Observed: Proven** that operands stay `Copy` as passed.
- D.6: FieldAccess object reads → object kept as `obj_op` Copy/Move without flip; result is a fresh local (deep-copy semantics in IR). **Observed: Proven**.
- D.7: Binary/unary operands → lowered to `Operand::Copy` from subexprs; no transfer flip. **Observed: Proven**.
- D.8: Array literals/elements → elements lowered via `lower_expression`, stored as copies in construction; no host flip unless element is an identifier that becomes a move at some other host context — but construction doesn’t create a move fact at element nodes by `collect_move_facts_at` (only Bind/Assign/StructField/Return). So elements remain `Copy`. **Observed: Proven**.
- D.9: Terminal vs non-terminal indexing correct (terminal_idx computed at 4197, passed true; OGA re-anchors). **Proven**.
- D.10: Call-arg semantics — call args stay `Copy`. Callee sweep drops param locals at exit (`drop_all_active_locals` iterates 0..total including params). This is semantically sound only if the gate rejects move-into-function-then-use and other invalid ownership transfers at the diagnostic level; the audit observes gate behavior via tests (ownsec adversarial 33/3 with same pre-existing failures). However, the precise soundness for all call cases under `--force` is not exhaustively re-proven here. **Partially Proven** (code-level mechanism clear; completeness not exhaustively verified).

**Status by invariants:**
- Exactly-once destruction (D1 core): **Proven** — single sweep; v02/v04 runtime clean; drop battery passes.
- Moved-out never destroyed (D2): **Proven** — move flip + `null_moved_place` + null-guarded free; v00b clean.
- Uninit/branch-uninit never dropped (D3): **Proven** — prologue zero-init for `type_needs_null` + null-guard before free; `dblfree_uninitialized_drop_is_r3` fixed.
- Reinit restores (D4): **Proven** — fixed test `dblfree_reinit_after_consumption_is_initialized_clean` passes in fixed set.
- Return escape (D5): **Proven** — return-host sweep exclusion + terminal re-anchoring; `ac_uam_return_host...` fixed.
- Cleanup preserved (D6): **Proven** — drop batteries validate 1:1 schedule/emission and LIFO; no codegen changes to cleanup paths except guards.

**Overall D:** **Partially Proven**. Key gap: **D.4 projection/partial moves** — `dblfree_projection_move_then_root_drop_is_r2_no_exemption` remains failing (pre-existing). Other D rows largely Proven/Partially Proven as above.

---

## 7) Evidence E – drop_elaboration non-integration

**Observed:**
- `drop_elaboration.rs` exists (1630 lines) with API: `mark_maybe_initialized`, `get_or_create_drop_flag`, `merge_branches`, `collect_init_states` (linear block-ordered pass ~340–478), `elaborate_drops_in_mir`, `elaborate_drops` (~656). 
- Call sites: `ast_to_mir.rs` ~587, 619 call `drop_elaboration::elaborate_drops` on functions/closures (legacy AST carrier path). `borrow_check.rs` ~890, 1683 call `elaborate_drops` (legacy/advisory path). 
- Arena pipeline (`--arena`): main.rs uses `arena_to_mir::generate_mir` (1429–1475) and passes to PassManager (1631+); PassManager default pipelines (`manager.rs` 223–237) register canonicalize/validation/constant-fold/DCE/copy-prop/GVN/LICM + `mir_to_ir` pass — **no borrow_check, no drop_elaboration**. No call to `elaborate_drops` from arena path observed.
- `collect_init_states` is linear (block order, no CFG fixpoint); `merge_branches`, `mark_maybe_initialized`, `get_or_create_drop_flag` are not called by the collector. Conditional machinery appears dead on arena/main path.

**Status (E):** **Proven** — `drop_elaboration` is not integrated into the arena carrier pipeline. Invariants are established via null discipline (zero-init + null-guarded free + move flips + sweep guards) as implemented in arena_to_mir.rs and mir_to_ir.rs.

---

## 8) Evidence F – Fixture matrix (runtime)

Fixtures from `C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\validation_p0\`: v00a_single_string, v00b_move_once, v00c_no_string, v01_no_break, v02_bounded, v03_bounded_num, v04_bounded_break, v05_opt_copy. Re-run with current tree (driver `target/debug/shahin.exe --arena`, setup_env.ps1 active):

| Fixture | Driver exit | output.exe | `@shahin_free` sites (IR) | Runs (5×) | Crash (0xc0000374) | Notes |
|---|---|---|---|---|---|---|
| v00a single string | 0 | yes | 2 | [0,0,0,0,0] | 0 | Clean |
| v00b move once | 0 | yes | 3 | [0,0,0,0,0] | 0 | Clean (move flip present) |
| v00c no string | 0 | yes | 1 | [0,0,0,0,0] | 0 | Clean |
| v01 no-break | 0 | yes | (compiled; infinite-loop by design) | N/A (intended infinite) | — | Compiles clean; v01 is unbounded by design |
| v02 bounded | 0 | yes | 3 | [0,0,0,0,0] | 0 | **Fixed** vs pre-fix crash |
| v03 bounded num | 0 | yes | 1 | [0,0,0,0,0] | 0 | Clean |
| v04 bounded+break | 0 | yes | 3 | [0,0,0,0,0] | 0 | **Fixed** vs pre-fix crash |
| v05 opt copy | 0 | yes | 1 | [0,0,0,0,0] | 0 | Clean |

Pre-fix baseline (retained): `a2_bounded_arena.log` shows duplicate sweep and `exit code: 0xc0000374` — now gone. Legacy path byte-identical as noted.

**Status (F):** **Proven** (bounded fixtures clean; no heap corruption).

---

## 9) Blockers, Severity, Recommendation

**Blockers (per architect scope):**
1. **Projection/partial moves (D.4 gap):** `dblfree_projection_move_then_root_drop_is_r2_no_exemption` is still failing (pre-existing, in remaining 29). This means the projection-aware resolution (root drop over consumed partial sub-place is R2) is not established by the current test state. **Severity: High.**
2. **Move coverage completeness:** The `dblfree_projection_move_then_root_drop_is_r2_no_exemption` test explicitly expects DBLFREE-R2 diagnostic; failure indicates either the test is exercising behavior not yet proven, or the implementation doesn’t satisfy the projection exemption rule as specified. Given it remains in remaining failures, coverage is incomplete. **Severity: High.**
3. **Drop_elaboration non-integration is deliberate but the "no integration" path must be justified by invariants:** While E is proven (not integrated), the scope requires that invariants hold without drop_elaboration. The null discipline + guards + sweep + OGA batteries largely prove this for whole-local cases; projection case remains the gap. **Severity: Medium.**

**Other notes (documented, honest):**
- Overwrite-of-live-value remains leak-only (documented). 
- Call-arg `Copy` + callee param drop: code-level mechanism clear; gate diagnostics unchanged; not exhaustively re-proven under all `--force` paths. Treat as known limitation. **Severity: Low.**
- `FieldAccess` object reads stay `Copy` (deep-copy semantics in IR paths). **Severity: Low.**
- Pre-existing failures unchanged: 29 lib failures (borrow/NLL/lexer/arena trait-bound), 3 ownsec (ownsec_10 loop-move, ownsec_15 match-copy, ownsec_19 parser/struct-copy issue). **Not regressions.**
- MIR validator StorageLive/StorageDead count warnings pre-existing.

**Recommendation:** **`NOT CLOSED — CLOSURE EVIDENCE INCOMPLETE`**

Rationale: The core fixes (single sweep, move flips, null discipline, prologue zero-init, null-guarded free, return-host exclusion, terminal re-anchoring, 1:1 drop schedule) are implemented and bounded runtime fixtures are clean. However, the projection/partial-move case represented by `dblfree_projection_move_then_root_drop_is_r2_no_exemption` remains unproven (still failing). This directly impacts "moved-out never destroyed" / exactly-once semantics for projections and matches the architect's earlier decision that closure evidence is incomplete pending full coverage of move coverage and projection cases.

---

## 10) Artifact References (exact)

- **Failure lists:** `docs\compiler\SH-OWNSEC-S6-EVIDENCE\lib_failures_preexisting.txt` (61), `lib_failures_s6.txt` (29), `lib_fixed_by_s6.txt` (32) — identity set algebra verified.
- **Logs:** `ownsec_s6.log`, `ownsec_preexisting.log`, `soundness_s6.log`, `s6_v00a_single_string.log`, `s6_v00b_move_once.log`, `s6_v00c_no_string.log`, `s6_v02_bounded.log`, `s6_v04_bounded_break.log`, `s6_v05_opt_copy.log`, `s6_v01_no_break.log`, `s6_v01_no_break.log.err`.
- **Legacy IR pairs:** `legacy_prev_v00a_single_string.ll`/`legacy_s6_v00a_single_string.ll`, `legacy_prev_v00b_move_once.ll`/`legacy_s6_v00b_move_once.ll`, `legacy_prev_v04_bounded_break.ll`/`legacy_s6_v04_bounded_break.ll` — byte-identical.
- **Source anchors:** `arena_to_mir.rs` ~930 (drop_all_active_locals), ~982 (MirDropRecord append), ~1018 (consuming_transfer), ~1075 (block_already_returned), ~2025/3755/3941/6523 (sweep guards), ~4151 (Let), ~4199 (Return terminal), ~4521 (Const), ~5202+ (StructLiteral context), ~6616 (assignment Identifier), ~6726 (assignment FieldAccess field-store), ~4209 (Return sweep exclude). `mir_to_ir.rs` ~2454–2480 (prologue zero-init), ~2575+ (Drop codegen null guards), ~2701–2719, ~2828–2843 (free null guards). `ownership_gate.rs` ~731/747 (effective locations), ~759/852 (collect moves/drops). `semantic_arena.rs` ~3473 (move_fact_for_node), ~3804 (collect_move_facts_at), ~3870 (materialize_move_facts). `mir.rs` ~310 (MirMoveRecord), ~774 (add_move_record). `drop_elaboration.rs` (call sites ast_to_mir 587/619, borrow_check 890/1683; no arena path integration).

---

**Final line (required):** SCOPE 6 CLOSURE AUDIT DELIVERED — READ-ONLY — NO IMPLEMENTATION PERFORMED — AWAITING ARCHITECT DECISION.