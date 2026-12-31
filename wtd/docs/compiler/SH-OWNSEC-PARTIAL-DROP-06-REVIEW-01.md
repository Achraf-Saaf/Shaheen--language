# SH-OWNSEC-PARTIAL-DROP-06 — Read-Only Implementation Soundness Review

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests run in this review).

## 2. Transfer correctness (proven by source)

### Whole move (`Operand::Move` of a simple place)
- `apply_rvalue_moves`: `mark` sets `st.locals[local] = Uninit` and removes all field entries for that local. (src/drop_elaboration.rs, transfer_instr/apply_rvalue_moves.) Correct: moved aggregate → all fields dead.

### Field move (projected `Move`)
- `apply_rvalue_moves`: `mark` sees non-simple place with single `Field` projection → sets `st.fields[(local, field)] = Uninit`. Whole local unchanged (residual present). Correct.

### Whole reinit (`Assign` to simple place)
- transfer_instr: `st.locals[local] = Init`, clears field entries. Correct.

### Field reinit (`Assign` to projected place)
- transfer_instr: sets `st.fields[(local, field)] = Init`; promotes local from `Uninit` to `MaybeInit` if it was moved, else keeps Init. Correct (partial reinit).

### Drop (whole)
- Sets local to `Uninit`, clears field entries. Correct.

### Drop (projected)
- Sets field to `Uninit`. Correct.

### Stale field entries
- Whole move/reinit clear field entries for that local. No stale survival. (PROVEN BY SOURCE.)

## 3. Merge correctness (proven by source)

`join_point_state`:
- Locals: join per local (differing → MaybeInit; missing → Init).
- Fields: for each field key in either side, join; missing on a side derives from that side's whole-local state (Uninit if local Uninit, else Init). Differing → MaybeInit.
- Result: field moved on one path but live on another → MaybeInit at merge. Correct lattice behavior.

## 4. MaybeInit path — critical

In `drop_style_at` (partially-moved local):
- point state present + local Uninit → `Dead` (skip all).
- otherwise → `Open`.

In Open expansion field selection:
- `field_state == Uninit` → skip.
- `field_state == MaybeInit` → skip (fail-closed, leak).
- `field_state == Init` → unconditional field drop.

**Consequence:** A `MaybeInit` field is skipped (leaked) rather than dropped. This avoids double-free on the moved path but leaks on the live path. Per the task's requirement ("every still-owned field requiring destruction must be dropped exactly"), this is a correctness gap (leak), not a safety violation (no double-free). No runtime guard or rejection is emitted.

Classification: UNRESOLVED CORRECTNESS DEFECT for MaybeInit fields (leak).

## 5. Missing point state path — critical

In `drop_style_at` (partially-moved local):
- point state missing → returns `Dead` (skip all fields).

Consequence: at an unknown/unreachable point, all fields of a partially-moved local are skipped (leak). For unreachable points this is harmless. For reachable points with missing state (should not occur in a sound dataflow), it leaks rather than double-frees. Fail-closed for safety (no double-free) but not for completeness.

Classification: FAIL-CLOSED FOR SAFETY (leak at missing points), but missing state is conflated with "unreachable" — the code does not distinguish.

## 6. Test coverage

- `cli_drop_partial_move_multi_field.rs` (5 tests): covers single-path partial moves, field reads after move, re-init. Does NOT cover branch-dependent field init or loop-dependent partial moves.
- `cli_ownership_loop_cells.rs` (5 tests): covers loop drop scheduling (DBLFREE), not partial-move field drops.
- `cli_drop_loss_injection.rs` (2 tests): OGA-DROP record-gap detection only.

No test exercises:
- field moved on one branch, live on another, at a shared drop.
- loop where a field is moved on one iteration.
- MaybeInit field handling.
- missing point state behavior.

## 7. Classification
PARTIALLY VERIFIED

Transfer and merge logic are correct for the tracked state. MaybeInit fields are skipped (leak) without rejection or runtime guard — this is an unresolved correctness defect relative to "every still-owned field must be dropped." Missing state is fail-closed to leak (safe but not complete). No executable test covers branch/loop partial-move field drops or MaybeInit handling.

## 8. Narrowly scoped repair proposal
- Wire per-field drop flags (`get_or_create_field_drop_flag`) into the Open expansion: for `MaybeInit` fields, emit a `Conditional` per-field drop using the flag, and ensure flags are updated on field move/reinit during elaboration. This requires adding flag-assignment instructions in the elaborated MIR on move points.
- Alternatively, reject (emit diagnostic) when a partially-moved local reaches a drop point with a MaybeInit field, treating it as an unsupported case. This is simpler and fail-closed but may over-reject.
- Either way, add tests for branch/loop partial-move scenarios.

No implementation performed.
