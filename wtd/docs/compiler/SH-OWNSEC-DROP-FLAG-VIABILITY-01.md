# SH-OWNSEC-DROP-FLAG-VIABILITY-01 — Read-Only Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Field drop flag lifecycle

| Stage | Status | Evidence |
|---|---|---|
| Declaration | Exists | `field_drop_flags: HashMap<(LocalId, FieldId), LocalId>` (drop_elaboration.rs:121) |
| Allocation | Exists (lazy) | `get_or_create_field_drop_flag` (line 456) |
| Initialization | **Never called** | `get_or_create_field_drop_flag` has zero callers outside its definition (grep across src/) |
| Update on field move | **None** | `mark_moved` only sets whole-local state; no per-field flag update |
| Update on reinit | **None** | `mark_initialized` only whole-local |
| Consumption in Open expansion | Code exists (line 870) | `if let Some(&flag_id) = self.field_drop_flags.get(...)` — branch is dead because the map is always empty |
| Fallback (no flag) | Unconditional field drop | `new_instructions.push(Instruction::Drop(field_place, ...))` (line 880) |
| MIR/backend lowering | N/A | flags never allocated, so no backend representation |
| OGA-DROP audit | record↔emission identity only | does not check per-field flag correctness |

## 3. Conclusion on wiring
Field drop flags are **declared but not wired**. The `Conditional`-style per-field guard in the Open expansion is dead code. `Open` expansion always takes the unconditional path, relying on compile-time `field_init_states` (global) to skip moved fields.

## 4. Runtime correctness of the dead branch
Not applicable — the branch never executes. The actual Open expansion is unconditional per-field (no runtime guard).

## 5. Architecture comparison

- **Option A (per-point per-field dataflow):** Required. `PointState` needs per-field init; transfer_instr needs to track field moves; join needs per-field merge. Addresses all control-flow cases. Larger change.
- **Option B (per-field runtime flags):** NOT viable as-is because flags are never created/updated. Wiring them requires: (a) calling `get_or_create_field_drop_flag` during lowering when a field is moved; (b) emitting flag initialization at function entry; (c) emitting flag updates (false) on move; (d) emitting flag checks in Open expansion (already coded). This is a substantial change comparable to Option A, and it shifts correctness to runtime flags that must be maintained across all paths.
- **Option C (hybrid):** Static per-field state for definite cases + runtime flags for MaybeInit. Most robust but largest. Requires both Option A's dataflow and Option B's flag wiring.

## 6. Recommendation
**Option A (per-point per-field dataflow)** is the smallest architecture that can be justified as sound, because Option B's flag infrastructure is unwired and would require comparable effort to make functional, and it would still need static state to avoid over-dropping. Option C is the ideal but largest.

Recommendation: implement Option A in a separate authorized scope, with Option B's runtime flags as a future enhancement for `MaybeInit` cases if Option A proves insufficient.

## 7. Classification
PARTIALLY VERIFIED

The `field_drop_flags` map and its consumption code exist, but the flags are never created or updated, making the per-field `Conditional` branch dead. `Open` expansion is unconditional per-field with compile-time field skipping based on global state. Runtime per-field guards are not available.
