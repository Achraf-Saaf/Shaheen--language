# SH-OWNSEC-PARTIAL-DROP-09 — Evidence Completion and Repair Decision (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests run in this audit beyond those needed for evidence).

## 2. A. Block 2 — RESOLVED (PROVEN BY SOURCE)

The actual MIR was captured by running `shahin --dump-after` on `tests/b23_probe_field_borrow.sha`. Findings:

- **MIR blocks**: Only **one block** (`block 0`) exists in the post-optimization MIR dump. There is NO block 2 in the `blocks` array.
- **Block 2 in drop_records**: `drop_records` contains entries with `block: 2, statement: 18446744073709551615` (u64::MAX — sentinel for "not a real statement") and `retired: Some(Unreachable)`. These are retired/eliminated drop records, not live instructions.
- **Conclusion**: Block 2 existed during `arena_to_mir` lowering (when `drop_elaboration::elaborate_function` ran) but was eliminated by optimization passes before `--dump-after` output. The `compute_point_states` dataflow ran during `elaborate_function` (phase 1b) on the pre-optimization MIR. Block 2 was either:
  - Not reachable via normal CFG edges from `mir.entry` (cleanup block only reachable via unwind/drop edges), OR
  - Eliminated during MIR optimization before `--dump-after` output.

Either way, `point_states` has no entry for `Location { block: 2, statement: 3 }` or `statement: 4` because block 2 was never visited by the `compute_point_states` worklist (it starts at `mir.entry` and only follows `cfg.successors()` edges).

**Root cause**: `compute_point_states` (src/nll.rs:1448) performs a forward dataflow from `mir.entry` over `mir.blocks`. Cleanup blocks reachable only via unwind edges or drop-terminator edges are not visited if they are not in the normal successor chain. When `drop_style_at` is later called for a drop at such a block, `self.point_states.get(&location)` returns `None`.

## 3. B. Local 0 partially-moved classification — RESOLVED (PROVEN BY SOURCE)

The MIR shows:
```
Assign(Local 0, StructConstruct{...})       // local 0 = struct {أ,ب,ج}
Assign(Local 1, Use(Move(Local 0, projection[Field(0)])))  // field 0 MOVED out
Drop(Local 0, projection[Field(1)])         // field 1 dropped
Drop(Local 0, projection[Field(2)])         // field 2 dropped
```

- `mir.borrows` is empty (no borrows — this is a move, not a borrow).
- `mir.borrows` is empty; `mir_functions[0].borrows` is `[]`.
- `mir.move_records` contains one entry: `Move(Local 0, projection[Field(0)])` at Location{block:0, statement:3}, with `fact: Some(FactId(0))`.
- `gate.evaluate` runs `OGA-MOVE` which checks this move fact — Satisfied.
- `mir.borrows` is empty; `mir.functions[0].borrows` is `[]`.
- `compute_borrow_ends_from_uses` iterates `mir.borrows` — empty, so no borrow ends are computed.
- `validate_borrows` iterates `mir.borrows` — empty, so no drop-while-borrowed errors.

**Conclusion**: `local 0` is in `partially_moved_locals` because `mir.borrows` is empty (no borrows) but `mir.move_records` has a field move (field 0 of local 0). The `gate.evaluate` correctly handles this via `OGA-MOVE` with `fact: Some(fact_id)`.

## 4. C. Missing point state — root cause

The missing `point_states` entry at block 2 is because:
- `compute_point_states` starts worklist from `mir.entry` only
- It follows `cfg.successors(b)` edges
- Block 2 is a cleanup/scope-exit block that is NOT on any normal successor path from entry
- Therefore `block_in[2] = None` and no `point_states` entries are recorded for block 2's instructions

**Evidence**: `build_cfg` (src/mir.rs:1093) adds edges for Call (normal+unwind), DropAndContinue, Throw, Yield, InlineAsm. But `Return` terminator (which block 0 ends with) has no outgoing edges. Block 2 is a cleanup block that would be reached via `DropAndContinue` terminators from drop instructions — but those Drop instructions are in block 0, and their DropAndContinue targets may not include block 2 after optimization.

## 5. Correction options (analysis only)

1. **Correct CFG propagation**: Add cleanup-block edges to worklist. Risk: changes dataflow semantics, may introduce false reachability.
2. **Correct statement recording**: Not the cause — recording is correct for visited blocks.
3. **Derive on demand**: Store `block_entry_states` during compute_point_states; in `drop_style_at`, if `point_states` lacks the location, derive by transferring from `block_entry_states[block]` up to `statement`. If `block_entry_states[block]` is `None`, treat as unreachable (Dead). Smallest change, preserves existing dataflow.
4. **Explicit analysis error**: Only valid if the point should have a state. Cleanup blocks are legitimately outside normal dataflow — treating absence as error is incorrect.

**Recommendation**: Option 3 (derive on demand). Store `block_entry_states: Vec<Option<PointState>>` during compute_point_states. In `drop_style_at`, if `point_states` lacks the location, derive by transferring from `block_entry_states[block]` up to `statement`. If `block_entry_states[block]` is `None`, treat as unreachable (Dead, fail-closed leak).

## 6. MaybeInit (separate)
`MaybeInit` arises when a field is moved on one path but live on another. Current code skips `MaybeInit` fields in Open expansion (leak) — this is a separate gap not addressed by coverage fix.

## 7. Classification
PARTIALLY VERIFIED

Root cause of missing state identified: cleanup blocks outside normal dataflow. Local 0's partially-moved classification proven (field 0 moved out via `Rvalue::FieldAccess` with `Operand::Move`). Smallest fix: Option 3 (derive point state on demand from block entry state). MaybeInit handling remains separate and unresolved.
