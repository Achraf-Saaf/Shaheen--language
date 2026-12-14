# AO-SH-OWNSEC-S6-READONLY-REASSESSMENT-01

**Authority:** Architect  
**Mode:** READ-ONLY ANALYSIS  
**Implementation:** NOT AUTHORIZED  
**Date:** Sat Oct 10 2026  
**Branch:** `milestone/i9.3`  
**HEAD:** `7642a68` (D2 closed/committed; A1 implemented locally as narrow fix only in `arena_to_mir.rs`)  
**Repo:** `A:/wtd`  
**CWD:** `A:/wtd/wtd`  
**State:** OPEN → EVIDENCE REVIEW → STOP FOR ARCHITECT DECISION

---

## 1) Baseline & Working-Tree Inventory (Actual)

- **Branch/HEAD:** `milestone/i9.3` @ `7642a68` (D2 commit: AO-07-R1).
- **Staged:** 0 files (`git diff --name-only --cached` → 0)
- **Unstaged modified:** 54 files (pre-existing milestone state preserved; includes `wtd/src/arena_to_mir.rs` modified locally by A1 narrow fix).
- **Untracked:** 243 files (includes AO-POST-AUDIT artifacts, A1 test, and many S6/evidence artifacts).
- **Key artifacts present:**
  - `wtd/docs/compiler/AO-POST-AUDIT-06-D2-scope-and-evidence.md` — **exists** (read-only)
  - `wtd/docs/compiler/SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` — **exists** (read-only)
  - `wtd/docs/compiler/SH-OWNSEC-S6-CLOSURE-EVIDENCE-03.md` — **exists**
  - `wtd/docs/compiler/SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md` — **exists**
  - `wtd/docs/compiler/SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01.md` — **exists**
  - `wtd/docs/compiler/SH-OWNSEC-S6-PROJECTION-GUARD-01.md` — **exists**
  - `wtd/docs/compiler/SH-OWNSEC-S6-EVIDENCE/` — **exists** (full set: lib failures/fixed, logs, legacy IR pairs)
- **A1 status:** A1 fix (narrow `is_main` spelling `"رئيسيه"`) is local to `arena_to_mir.rs` (unstaged), test `ao_post_audit_07_a1_arena_main_entry.rs` untracked. Architectural closure stated: `A1 CLOSED / VERIFIED / FROZEN` — boundary preserved.
- **S6 artifact `SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` found** (not missing). Path `A:\wtd\wtd\docs\compiler\SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` exists (120+ lines). Earlier read error was a path quoting artifact only.
- **Preservation:** No state-changing Git operations performed. All changes/artifacts preserved.

---

## 2) Artifact Review (Full Scope)

- **AO-POST-AUDIT-06-D2-scope-and-evidence.md** (§3–7, §12): Establishes D2 root cause (semantic `result_type_for_operator` returns `Unknown` for `&|^<<>>`) and minimal fix to return `Number` when numeric operands; excludes emitter changes (S1), A1, EXEC acceptance; documents condition tightening as intended.
- **SH-OWNSEC-S6-CLOSURE-REVIEW-01.md (read-only audit):** Baseline verified (pre-existing state); lib tests: 1658/29/7 (29 == `lib_failures_s6.txt`, union 61 == pre-existing); adversarial: 33/3 (pre-existing names); soundness: 3/0. Proves: move facts only at Bind/Assign/StructField/Return; `consuming_transfer` flips only whole-place when fact exists; 6 transfer hosts identified; drop records from single sweep; terminal re-anchoring; prologue zero-init + null-guarded `shahin_free` + `null_moved_place`; legacy IR byte-identical; bounded runtime fixtures v00a/v00b/v00c/v02/v04/v05 clean (no 0xc0000374). **Critical:** `dblfree_projection_move_then_root_drop_is_r2_no_exemption` remains in 29 failures (not fixed). Concludes: **NOT CLOSED — CLOSURE EVIDENCE INCOMPLETE**.

Evidence anchors cited: `arena_to_mir.rs` (~930, ~982, ~1018, ~1075, ~2025/3755/3941/6523, ~4151, ~4199, ~4521, ~6616, ~6726, ~4209), `mir_to_ir.rs` (~2454–2480, ~2575+, ~2701–2719, ~2828–2843), `ownership_gate.rs` (~731/747, ~759/852), `semantic_arena.rs` (~3473, ~3804, ~3870), `mir.rs` (~310, ~774), `drop_elaboration.rs` (call sites only, not in arena path).

---

## 3) Scope 6 Invariant/Evidence Matrix

| Finding ID | Invariant | Status | Exact source reference | Existing fixture/test | Expected vs Observed (evidence) | Provenance | Violation/Type |
|---|---|---|---|---|---|---|---|
| S6-I01 | Move facts provenance only at Bind/Assign/StructField/Return | **CONFIRMED** | `semantic_arena.rs:3473 (move_fact_for_node)`, `3804 (collect_move_facts_at)`, `3814–3859` | Inspection + S6 audit | Facts collected only at Let(Bind), Assign (Id/Field), StructField, Return. No fabrication. Observed matches code. | Current source + S6-CLOSURE-REVIEW-01 | Safe (contractual) |
| S6-I02 | `consuming_transfer` flips only whole-place with fact | **CONFIRMED** | `arena_to_mir.rs:1018–1069` (whole-place guard ~1040–1041; fact check ~1042) | Inspection | Projection moves do **not** flip via this path. Whole-local moves flip when fact present. | Current source | Conservative (gap is coverage, not false flip) |
| S6-I03 | Transfer hosts cover 6 locations (Let/Return/Const/StructField/AssignId/AssignField) | **CONFIRMED** | `arena_to_mir.rs:4151 (Let)`, `4199 (Return terminal)`, `4521 (Const)`, field-store context (~6724–6726), `6614–6616 (AssignId)`, `6724–6726 (AssignField)` | Inspection | 6 hosts call `consuming_transfer` with correct terminal flag. | Current source | OK |
| S6-I04 | Call args never consume (no transfer flip) | **CONFIRMED** | `arena_to_mir.rs:5516–5524` (call lowering) | Inspection | Args lowered as `arg_op` from `lower_expression`; no `consuming_transfer`. | Current source | Conservative; gate diagnostics expected for invalid ownership into calls |
| S6-I05 | FieldAccess object reads remain Copy/Move without flip | **CONFIRMED** | `arena_to_mir.rs:6630`, `~6702` | Inspection | Object passed as `obj_op.clone()` to `FieldAccess`; no flip. Result is fresh local (deep-copy semantics in IR paths). | Current source | Conservative |
| S6-I06 | Single drop sweep (LIFO) with carrier-only records | **CONFIRMED** | `arena_to_mir.rs:930–1006 (drop_all_active_locals)`, `982–996 (MirDropRecord)` | `ac_drop_i_3_*`, `ac_drop_i_8_*`, v00a/v00b/v02/v04 runtime clean | 1:1 schedule↔emission (D1), LIFO preserved (D8), carrier-only never invents drops. | Source + ownership_gate tests + runtime logs | **Proven** |
| S6-I07 | Terminal move re-anchoring (Return) | **CONFIRMED** | `ownership_gate.rs:731–740 (effective_record_location)`, `arena_to_mir.rs:4197–4199` | `ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan` | Terminal moves anchored to terminator index; return-host sweep suppressed. | Source + tests | **Proven** |
| S6-I08 | Prologue zero-init for types needing null | **CONFIRMED** | `mir_to_ir.rs:2454–2480`, `2958–2988 (type_needs_null)` | IR inspection; v00a/v00b/v00c/v02/v04/v05 clean | Locals in `typed_locals_count` range zeroed for Str/Ptr/Array/Future/Region/recursive cases. | Source + runtime IR evidence | **Proven** |
| S6-I09 | Null-guarded `shahin_free` + `null_moved_place` | **CONFIRMED** | `mir_to_ir.rs:2575+`, `2701–2719`, `2828–2843`, `null_moved_place` call sites | IR: `shahin_free` sites counts present; runtime 0xc0000374 eliminated for bounded cases | Every `shahin_free` guarded by `icmp eq %ptr, null` → skip/free+null; moved sources nulled. | Source + runtime logs/IR | **Proven** |
| S6-I10 | Drop_elaboration not integrated in arena path | **CONFIRMED** | `drop_elaboration.rs` call sites only in `ast_to_mir.rs` (587/619) and `borrow_check.rs` (890/1683); no arena path call | Inspection (arena uses `arena_to_mir::generate_mir` + PassManager) | Arena pipeline has no `drop_elaboration`; invariants established by null discipline + guards + sweep + OGA. | Current source | **Proven** (deliberate boundary) |
| S6-GAP01 | Projection/partial moves → root drop coverage (DBLFREE-R2) | **UNVERIFIED/VIOLATED by evidence** | Projection handling via whole-place guard only (S6-I02) | `dblfree_projection_move_then_root_drop_is_r2_no_exemption` — **still failing** (in 29 `lib_failures_s6.txt`) | Expected: DBLFREE-R2 (no exemption) or specified diagnostic per contract. Observed: test remains failing in current retained S6 state. Exact root cause not re-established by rerun here (read-only) but **identity confirmed**. | Retained evidence + source inspection | **Actual safety/coverage gap** (projection case unproven) |

**Notes on reconciliation:** R1–R8 regression matrix matches retained state (29 failures = `lib_failures_s6.txt`, 32 fixed = `lib_fixed_by_s6.txt`, union 61 = pre-existing). Adversarial 33/3 same names. Soundness 3/0. Legacy IR byte-identical.

---

## 4) Causal Explanation of Outstanding Failure (Confidence + Limitations)

**Failing case:** `dblfree_projection_move_then_root_drop_is_r2_no_exemption`

**Hypothesis (grounded in code):**
- `collect_move_facts_at` records facts only at Bind/Assign/StructField/Return (whole-place contexts in those hosts) — it does **not** record a move fact for a projected sub-place move in the general case where the move is of a field/element projection. 
- `consuming_transfer` requires: (a) whole-place (`!op.is_projection()`) and (b) `semantic.move_fact_for_node(source_node)` exists. Therefore **projected moves never flip to `Operand::Move` via the consuming-transfer path**; they remain `Operand::Copy` (or passed through) unless some other host creates a fact at that projection node. 
- Consequently, the moved-from state of the projection is not marked by the move-record channel in the same way as whole-local moves; the root/local cleanup sweep still treats the container/local as live in the relevant states per the current discipline. The OGA/DBLFREE classification for “projection move then root drop” yields R2 (no exemption) in the failing expectation, but the implementation’s projection-aware resolution is **not established** by current evidence/state (test still fails). 
- `drop_elaboration` is not integrated in arena path (S6-I10), so branch/projection initialization-state tracking is not provided by that layer.

**Confidence:** **Medium–High** (hypothesis matches code guards: whole-place-only + fact-only-at-host-nodes).  
**Limitations (read-only):**
- Did **not** rerun tests (forbidden). Identity of failure is taken from retained evidence (`lib_failures_s6.txt`, `SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` logs). Exact diagnostic text/reasoning inside DBLFREE gate for this case not re-printed here.
- Cannot infer “confirmed cause” solely from test name; the above is causal mechanism consistent with observed code. 
- Projection identity/model details (how projections map to places/flags in `ownership_gate.rs`) were not exhaustively re-read line-by-line in this pass (referenced by S6 audit). 

**Verdict:** Causal gap is **projection coverage**: the current move-fact + whole-place guard does not create move records for projected moves; DBLFREE/R2 classification for projection-then-root-drop remains unresolved by evidence (test failing). This is the single outstanding item blocking “closure evidence complete”.

---

## 5) Remediation Analysis — Proposal Only (Do Not Implement)

**Conservative policy discussed:** reject unsupported projected moves before executable code generation (diagnostic path), preventing unsafe root-drop case without silently discarding move facts.

### Feasibility against current diagnostic path

- **Can existing diagnostic path reject before executable generation?** Possibly, but only if the arena/semantic/MIR validation layer has a place to emit diagnostics for “move of projection not supported by move-record channel” **before** `arena_to_mir` produces drops or before MIR→IR. 
- **Key point:** `consuming_transfer` currently preserves `Operand::Copy` when not flipped (no diagnostic). To “reject unsupported projected moves”, the host sites (Let/Assign/Return/StructField/Const where RHS is a projection consumed as move) must detect: RHS is projection AND there is an intended move (fact exists at that host context?) OR simply “projection consumed in move context is unsupported”. Need to distinguish: (a) projection read (field access value) — should remain Copy in many cases; (b) projection move — unsupported by current channel.
- **Blocker if no existing diagnostic path:** The S6 audit shows move-record creation is tied to `consuming_transfer` + whole-place guard. No existing “projection move rejected” diagnostic is evident from cited anchors. Adding rejection requires introducing a diagnostic at host lowering when consuming a projection in a context that would otherwise require move semantics — must not fabricate move facts.

### Does rejection prevent unsafe root-drop without discarding move facts?

- If rejection is emitted before drop sweep generation (diagnostic → compilation fails), then the unsafe execution path (root drop after projection move) is not produced. Move facts remain intact (we only reject consumption). That’s conservative and safe.
- **Risk:** rejecting programs that are actually valid under a different model (nested projections, partial moves with correct reinit). Must be evidence-backed.

### Impact on valid cases

- **Whole-local moves:** unaffected (whole-place guard passes).
- **Remaining-field-use / move+reinitialize:** depends on model. If projection move is rejected, code that moves a field then reuses container/other fields is rejected unless supported. Need contract clarity.
- **Nested projections:** `op.is_projection()` is a place-projection flag (Operand/Place projection chain). Current guard is “not projection” (whole-place). Nested projections also non-whole-place → rejected under “unsupported projected moves”. Contract support unknown.

### Bounded change vs broader work

- **Potentially bounded** if rejection is added only at the 6 host sites: when calling `consuming_transfer` for RHS that is a projection AND the host context represents a consuming-move (fact exists or is being consumed), emit a diagnostic like “projection move not supported by current drop discipline” and **do not flip** (or short-circuit). 
- **Dependencies:** 
  - Need to confirm `Operand::is_projection()`/place projection identity (referenced in ownership_gate.rs ~868–875)
  - Must not change move-fact collection (preserve facts)
  - Must not wire drop_elaboration (explicit exclusion)
  - Must not touch legacy ast_to_mir/NLL paths
- **Uncertain:** Whether “unsupported projected moves” is the intended contract vs “support via projection-aware move records”. The failing test name `dblfree_projection_move_then_root_drop_is_r2_no_exemption` suggests the expected classification is DBLFREE-R2 (a diagnostic/classification outcome) rather than silent acceptance. Need to confirm expected behavior vs implementation gap.

**Conclusion on remediation:** A **narrow diagnostic rejection** is plausible as a conservative stopgap, but it is **not established** from current evidence that (a) this matches the contract’s expected diagnostic, (b) valid cases remain unaffected per spec, or (c) the existing diagnostic path is the correct injection point. Also depends on projection identity details not fully re-read here.

---

## 6) Explicit Acceptance Criteria for Any Future Implementation

Any future S6 remediation (if authorized separately) must satisfy:

1. **Evidence-based:** Address only `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (or the precise projection gap) with minimal change; no broad refactor.
2. **Diagnostic correctness:** If rejecting unsupported projection moves, emit a clear diagnostic at host lowering (before executable generation). Do **not** silently flip to Move.
3. **Preserve facts:** Do not discard or fabricate `move_fact_for_node` results. Existing move facts for whole-local cases unchanged.
4. **Non-regression:** Whole-local moves (D.1–D.3, Return whole-local) remain accepted; existing fixed S6 tests still pass (32 fixed set). No regression in bounded fixtures (v00a/v00b/v00c/v02/v04/v05).
5. **Invariant preservation:** Exactly-once (D1), moved-out never destroyed (D2 for whole-local), uninit never dropped (D3), reinit restores (D4), return escape (D5), cleanup preserved (D6) — all unchanged for supported cases.
6. **No integration creep:** Do **not** wire `drop_elaboration` into arena path. Do not touch `ast_to_mir`/borrow_check/NLL/drop_elaboration call sites.
7. **No policy expansion:** Keep emitter/conversion policy (S1) separate. Keep A1 frozen. Do not expand to Scope 2 loop fixpoint/general provenance/production-gate work.
8. **Measurable proof:** Demonstrate the failing projection test moves to expected state (passes with correct diagnostic/classification) **and** all four D1/D2 regression targets remain green: `ao_post_audit_07_r1_d2_arena_bitwise_typing` (10/10), `ao_post_audit_02_slice2_bitwise_lowering` (5/5), `ao_post_audit_02_slice3_shift_semantics` (10 passed, 2 ignored), `ao_post_audit_05_d1_type_propagation` (8/8).
9. **Minimal scope:** Change only `arena_to_mir.rs` (host sites + possibly helper) unless evidence proves necessity. Do not edit `semantic_arena.rs` (D2 closed), `mir_to_ir.rs` (except maybe no-op), specs/contracts unnecessarily.

---

## 7) Exact Unresolved Architectural Questions (Answer YES/NO)

Each phrased for binary architect decision:

1. **Q1:** Is the expected behavior for `dblfree_projection_move_then_root_drop_is_r2_no_exemption` a **diagnostic rejection** (unsupported projection move) rather than silent acceptance? **(YES / NO)**
2. **Q2:** Does the contract permit rejecting unsupported projected moves at host lowering (before MIR→IR/executable) as a conservative policy? **(YES / NO)**
3. **Q3:** Are nested projections in move contexts intended to be **supported** by the current S6 ownership model, or **not supported** (reject)? **(YES / NO)**
4. **Q4:** Is “move+reinitialize of other fields after projection move” a required supported case under current contract? **(YES / NO)**
5. **Q5:** Should projection coverage be addressed by (a) adding projection-aware move records (broader model change) or (b) narrow diagnostic rejection (conservative)? **(a) / (b)** — but architect must pick one; treat as decision.
6. **Q6:** Does addressing this projection gap require changing `move_fact_for_node`/fact collection in `semantic_arena.rs`? **(YES / NO)**
7. **Q7:** Is Scope 6 closure contingent on this single projection test passing with **correct** classification/diagnostic (not a behavior change outside contract)? **(YES / NO)**
8. **Q8:** Can this remediation proceed under the same “narrow scope, no drop_elaboration integration, preserve A1 frozen” constraints? **(YES / NO)**

---

## 8) Confirmation of No Modifications

**Confirmed:** No source, test, spec, or contract files were edited. No Cargo/test/build execution performed in this phase. No staging/commit/stash/reset/clean/restore/checkout/rebase/deletion or other state-changing Git operations. Repository state fully preserved (A1 local change remains as-is; D2 committed at 7642a68). No legacy paths wired. A1 closure not treated as Scope 6 closure.

---

**STATUS: SCOPE 6 READ-ONLY REASSESSMENT COMPLETE — AWAITING ARCHITECT DECISION**