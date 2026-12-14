# SH-OWNSEC-PARTIAL-DROP-02 — Read-Only Dataflow and Fallback Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. point_states producer-to-consumer
- Producer: `DropElaboration::analyze` (src/drop_elaboration.rs ~line 390-410): forward CFG worklist; `block_in`/`block_out` per block; joins at merge points via `join_point_state` (differing → `MaybeInit`). Records `point_states[Location{block,statement}] = cur` for every instruction in blocks with a computed in-state.
- Consumer: `drop_style_at(local, location)` (line ~194) looks up `point_states.get(&location)`. Missing → falls back to `drop_style` (global init state).
- Missing state = block not reached by the dataflow (unreachable or not computed). The code does NOT distinguish "unreachable" from "not computed"; both are `None`.

## 3. Open fallback
- `drop_style_at`: if partially_moved_locals contains local:
  - if point state present and `Uninit` → `Dead` (prevents double-drop at consumed points).
  - if point state present and `Init`/`MaybeInit` → `Open` (expand per-field).
  - if point state MISSING → falls through to `drop_style` → `Open` (global, never prunes).
- The fallback selects fields from `self.partially_moved_locals` (function-wide set), not per-point moved state. So at an unknown point, all partially-moved locals are treated as "still partially moved" → Open expansion. This can double-drop if the residual was already consumed on the path reaching that point.

## 4. Branch/loop soundness
1. Field moved in one branch, initialized in other: join → `MaybeInit` for that local → point state `MaybeInit` → `Open` (expands). Safe-ish (conditional would be better, but Open skips moved fields globally; if the field is moved on one path, it's skipped everywhere → could omit a live field on the other path). POTENTIALLY UNSOUND.
2. Partially moved aggregate at shared scope-exit drop: `Open` expands field-by-field, skipping globally-moved fields. If a field was moved on only one path, it may be skipped on the other (omission). POTENTIALLY UNSOUND.
3. Loop moves a field on one iteration, reaches later drop: point state at loop exit is join of iterations → `MaybeInit` → `Open`. Same as case 1. POTENTIALLY UNSOUND.
4. Drop point with no point_states entry: fallback → `Open` (global). POTENTIALLY UNSOUND (same as above, plus no pruning).

## 5. Conditional semantics
- `Conditional` emits a drop-flag check before the drop (real runtime guard, via `needs_flag`/`drop_flags`). It IS a real runtime guard (code at ~790-810 emits `if flag { drop }`).
- `Open` expansion does NOT use per-field conditional flags; it skips moved fields based on the global `partially_moved_locals` set (compile-time), not runtime flags. So `Open` is a compile-time decision, not a runtime guard.

## 6. Existing safeguards
- `drop_style_at` Uninit → Dead (prevents double-drop at consumed points).
- `Conditional` (runtime flag) for maybe-initialized locals.
- OGA-DROP audits record↔emission identity (not semantic correctness of projected place).
- No mechanism prevents dropping a moved field when the point state is unknown or MaybeInit and the field was moved on a different path.

## 7. Smallest bounded repair candidate
Option 2 (extend/correct point-state propagation) as primary:
- Ensure `point_states` covers all reachable drop points (including loop exits and merge points) by making the dataflow conservative: a missing entry should be treated as "compute it" rather than "fall back to global".
- Concretely: initialize `point_states` for every reachable point during the worklist fixpoint, and for any point still missing at elaboration time, compute its state on demand from `block_in` + instruction offset.
- If full coverage is infeasible, Option 1 (fail closed): at unknown points for partially-moved locals, do NOT expand `Open`; instead keep the whole-local drop as `Conditional` (runtime flag) — but per-field flags may not exist, so this requires adding per-field drop flags for partially-moved locals (larger change).

Recommendation: Option 2 (extend coverage) first; fall back to Option 1 only if coverage cannot be made complete. Do NOT implement without authorization.

## 8. Classification
PARTIALLY VERIFIED

The `Open` style is implemented and works for the common case, but per-point soundness across control flow is explicitly not claimed and is potentially unsound at unknown points and in branches/loops where a field is moved on only one path. The concrete gap is the fallback in `drop_style_at` for missing point states and the use of a function-wide moved set for field selection.
