# SH-OWNSEC-PARTIAL-DROP-03 — Read-Only Per-Field State and Merge Semantics

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Type definitions (exact)

### `PointState` (src/drop_elaboration.rs, line ~76)
```rust
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PointState {
    locals: HashMap<LocalId, InitState>,  // whole-local only
}
```
- Contains ONLY whole-local `InitState` (Init/Uninit/MaybeInit). NO per-field state.

### `field_init_states`
```rust
field_init_states: HashMap<(LocalId, FieldId), InitState>  // (line ~95)
```
- Indexed by `(LocalId, FieldId)` only — GLOBAL, not per-location. Never updated by the dataflow; populated elsewhere (ast_to_mir lowering). Not consulted by `drop_style_at` (which uses `partially_moved_locals` + `point_states`).

### `partially_moved_locals`
```rust
partially_moved_locals: HashSet<LocalId>  // (line ~93)
```
- Function-wide set. Set during lowering; not per-point.

### `moved_locals`
```rust
moved_locals: HashSet<LocalId>  // (line ~98)
```
- Function-wide set of fully moved locals.

## 3. Transfer and merge semantics

### transfer_instr (line ~256)
- `StorageLive`/`StorageDead`: no change.
- `Assign(place, rvalue)`: `apply_rvalue_moves` marks whole-local sources as `Uninit` (only if `place.is_simple()`). For projected moves (field moves), the source place is non-simple, so `mark` does nothing (the `if place.is_simple()` guard skips). Then if `place.is_simple()`, destination set to `Init`.
- `Drop(place, _)`: if `place.is_simple()`, set local to `Uninit`.

### apply_rvalue_moves (line ~273)
- Marks whole-local sources as `Uninit` only when the moved place is simple. Projected moves do NOT update whole-local state. So `point_states` never reflects field-level moves.

### join_point_state (line ~63)
- Joins two `PointState`s by local key. Differing states → `MaybeInit`. Missing key treated as `Init` (conservative).

### Result: point_states tracks only whole-local moves. Partial (field) moves are invisible to the dataflow.

## 4. Open field selection (line ~816)
When `drop_style_at` returns `Open`, the elaboration expands to per-field drops:
- Looks up struct fields from `self.semantic` (type info).
- For each field, checks `field_init_states` / `moved_locals` / `partially_moved_locals` (GLOBAL sets) to decide whether to skip.
- Does NOT consult `point_states` for per-field state (point_states has no per-field data).

So field selection uses function-wide moved state, not per-point state.

## 5. Is complete point coverage sufficient?

**No.** Even if every reachable location has a `point_states` entry, `Open` can still emit the wrong field set:

- `point_states` contains only whole-local `InitState`, not per-field state. A partially-moved local whose residual is still present on one path but consumed on another has whole-local state `MaybeInit` at the merge. `drop_style_at` treats `MaybeInit` → `Open` (not `Dead`), so Open expands at the merge point, skipping globally-moved fields. On the path where the field is still live, skipping it leaks; on the path where it's moved, skipping is correct. The global `partially_moved_locals` set cannot distinguish these paths.
- Additionally, field selection consults global `moved_locals`/`field_init_states`, which are not path-sensitive. A field moved on one path but live on another is either always skipped or always dropped, regardless of the actual path.

Therefore, complete point coverage alone is insufficient. Per-point per-field state (or runtime per-field drop flags) is required.

## 6. Minimal repair architecture comparison

1. **Improve point coverage only** — addresses missing-state fallback but NOT the per-field path-sensitivity gap. Insufficient alone.
2. **Per-point, per-field initialization states** — addresses both the unknown-point fallback and branch/loop field selection. Requires extending `PointState` with `HashMap<(LocalId, FieldId), InitState>`, updating `transfer_instr` to track field moves, and making join per-field. Larger change but semantically correct.
3. **Runtime per-field drop flags** — addresses correctness where static state is `MaybeInit` by guarding each field drop with a runtime flag. Requires adding per-field drop flags for partially-moved locals (the `field_drop_flags` map exists but is not wired into Open expansion). Moderate change; reuses existing `Conditional` mechanism.

Recommendation: Option 2 (per-point per-field state) is the only architecture that makes `Open` sound across control flow. Option 3 is a viable fallback if Option 2 proves too invasive, but it requires wiring `field_drop_flags` into the Open expansion. Option 1 alone is insufficient.

## 7. Classification
PARTIALLY VERIFIED

The `Open` style is implemented and works for the common single-path case. Per-point per-field soundness is not implemented: `PointState` tracks only whole locals, `field_init_states` is global, and field selection uses function-wide moved sets. Complete point coverage alone cannot fix this.
