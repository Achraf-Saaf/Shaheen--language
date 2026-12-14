# SH-OWNSEC-PARTIAL-DROP-01 — Read-Only Investigation

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Open drop style — role and reachability
- `src/drop_elaboration.rs::DropStyle::Open` (line 36): expands a partially-moved aggregate drop into per-field drops, skipping moved fields.
- Produced by `drop_style`/`drop_style_at` when `partially_moved_locals` contains the local.
- Consumed in `elaborate_drop` at line ~816: if the place is already a projection (non-empty), keep as-is (reexpansion fix); otherwise expand field-by-field using struct type from semantic arena.
- Reachable in emitted MIR: yes, for partially-moved locals at scope-exit drops.

## 3. Partial-move representation
- `partially_moved_locals: HashSet<LocalId>` tracks structs with at least one field moved.
- `field_init_states: HashMap<(LocalId, FieldId), InitState>` tracks per-field init.
- `moved_locals: HashSet<LocalId>` tracks fully moved locals.
- Drop style at a point: `drop_style_at(local, location)` returns `Dead` if point state is `Uninit` for a partially-moved local (prevents double-drop at consumed points); otherwise `Open`.

## 4. commit_drop_schedule / drop_records
- `commit_drop_schedule` (in main.rs, after borrow_check) commits drop records 1:1 with emitted drops. OGA-DROP audits record↔emission identity.
- Drop records carry place, ty, location, terminal, fact, retired.

## 5. Per-point soundness gaps (proven by source)
- At **unknown/unreachable** points, `drop_style_at` falls back to `drop_style` → `Open` (never prunes). This can re-expand and re-emit residual destruction → potential double-drop at unknown points.
- The `Open` expansion skips moved fields based on `partially_moved_locals` (global set), not per-point moved state. If a field is moved on one path but not another, the expansion may drop a moved field or skip a live one.
- Per-point partial-move soundness is explicitly NOT claimed in the code comments ("per-point partial-move soundness is NOT claimed").

## 6. Existing test coverage
- `cli_drop_partial_move_multi_field.rs`: tests partial-move verdict cells (Accept/Reject) and drop scheduling.
- `cli_ownership_loop_cells.rs`: DBLFREE-R1/R3 (double-free prevention).
- `cli_drop_loss_injection.rs`: OGA-DROP record-gap detection (intra/whole-block loss).
- Gap: no test exercises per-point partial-move soundness across multiple control-flow paths (if/while). The `Open` fallback at unknown points is untested.

## 7. Smallest bounded fix candidate
- Make `drop_style_at` for partially-moved locals at unknown/unreachable points conservative: instead of expanding `Open`, keep the whole-local drop as `Conditional` (check drop flag) or `Dead` if the local is provably uninit. But this requires per-point init state, which is already computed in `point_states`. The fallback is the gap.
- Alternatively, populate `point_states` for all reachable points (currently only some). The dataflow may not cover all blocks.

## 8. Acceptance criteria (future)
- A partially-moved local dropped at an unknown point must not double-drop or skip a live field.
- `cli_drop_partial_move_multi_field` and `cli_ownership_loop_cells` remain green.
- New test: if/while with partial move on one branch → correct drop count.

## 9. Classification
PARTIALLY VERIFIED

The `Open` style is implemented and works for the common case, but per-point soundness across control flow is explicitly not claimed and untested. The fallback at unknown points is the concrete gap.
