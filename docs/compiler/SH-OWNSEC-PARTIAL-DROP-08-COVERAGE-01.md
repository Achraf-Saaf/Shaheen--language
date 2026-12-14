# SH-OWNSEC-PARTIAL-DROP-08 — Read-Only Coverage Root-Cause Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Block-2 reachability analysis

### CFG construction (src/mir.rs:1093, build_cfg)
- Adds edges for: Goto, SwitchInt, Call (normal + unwind), DropAndContinue, Throw, Yield, InlineAsm, etc.
- Return/Unreachable/TailCall have no outgoing edges.

### compute_point_states (src/drop_elaboration.rs:396)
- Seeds only `mir.entry`. Follows `cfg.successors(b)`. Records `point_states` for every instruction in blocks where `block_in[b]` is `Some`.
- A block receives `block_in = Some` only if a predecessor's edge propagates state to it (or it is the entry).
- Cleanup/scope-exit blocks that are not on any normal successor path from entry (or are only reachable via unwind edges from blocks that themselves are unreachable in the normal dataflow) never get `block_in = Some`, so no `point_states` are recorded.

### Conclusion for block 2
The reported missing state at block 2 statements 3-4 is caused by **a reachable (at runtime) cleanup block being omitted from the normal-path dataflow**. The dataflow only follows normal CFG edges from entry; cleanup blocks containing scope-exit drops are not seeded. This is a **coverage gap**, not a location-identity mismatch or a legitimately unreachable point. (PROVEN BY SOURCE: build_cfg includes cleanup edges, but compute_point_states only seeds mir.entry and follows successors; a block with no incoming normal edge gets no state.)

## 3. Local 0 partially-moved classification

### Why local 0 is marked partially moved
- `partially_moved_locals` is populated in `collect_init_states` (src/drop_elaboration.rs ~line 650) via `mark_field_moved`, called when:
  1. `Rvalue::FieldAccess { object: Operand::Move(_, base), .. }` is encountered (line 709).
  2. `detected_field_moves` from `MoveData` (line 743).
  3. Recomputed at the end of collect_init_states from `field_init_states` (any local with a field state != Init).
- For the `cli_drop_partial_move_multi_field` fixture (a simple struct with no source-level partial move), the classification likely arises from `detected_field_moves` (MoveData tracking explicit MIR moves of fields during struct construction/drop), or from `mark_field_reinitialized` being called during field assignment.
- The exact trigger cannot be determined without running the MIR pipeline (prohibited). The classification is INFERRED, not proven.

### Separate from point-state coverage
- Even if local 0 were not partially moved, the missing point state at block 2 would still be a coverage gap for any local that IS partially moved and dropped there. The two issues are independent.

## 4. Correction options (analysis only)

1. **Correct CFG/worklist propagation**: Would require adding cleanup edges to the normal CFG, changing liveness semantics and potentially introducing false reachability. Risk: high. Not recommended.
2. **Correct statement-location recording/identity**: Not the cause; recording is correct for visited blocks.
3. **Derive on demand** (recommended): Store `block_in` states as a field (`block_entry_states`). In `drop_style_at`, if `point_states` lacks the location, derive state by transferring from `block_entry_states[block]` up to `statement` (if available). If `block_entry_states[block]` is `None`, treat as unreachable (fail-closed leak). This is the smallest sound fix: it preserves existing dataflow for normal blocks and adds a fallback for cleanup blocks.
4. **Internal-analysis error**: Only valid if the point should have a state. Since cleanup blocks are legitimately outside the normal dataflow, treating their absence as an error is incorrect. Not recommended as a standalone fix.

## 5. MaybeInit separate disposition
- `MaybeInit` arises when a field is moved on one path but live on another, at a merge point. The current code skips `MaybeInit` fields (leak) in the Open expansion (original behavior) or fails closed (attempted in SH-OWNSEC-PARTIAL-DROP-07, blocked).
- Resolving `MaybeInit` requires per-field runtime flags (wiring `field_drop_flags`) or rejection. This is a separate, larger change.
- The coverage fix (Option 3) does NOT resolve `MaybeInit`. Both issues must be addressed independently.

## 6. Classification
PARTIALLY VERIFIED

Root cause of missing state identified (cleanup blocks outside normal dataflow). Local 0's partially-moved classification is INFERRED (cannot confirm without runtime MIR). Recommended fix: Option 3 (derive on demand). MaybeInit handling remains separate and unresolved.
