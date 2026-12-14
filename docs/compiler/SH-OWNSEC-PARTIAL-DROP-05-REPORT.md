# SH-OWNSEC-PARTIAL-DROP-05 — Verification Report

## 1. Git State (read-only)

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 319 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Exact Diff in `elaborate_drops_in_mir`

File: `src/drop_elaboration.rs`, function `elaborate_drops_in_mir`, `DropStyle::Open` expansion path.

```diff
-                                let field_state = self.field_init_states.get(&(local, field_id)).copied().unwrap_or(InitState::Init);
+                                let field_state = if let Some(ps) = self.point_states.get(&drop_loc) {
+                                    ps.fields.get(&(local, field_id)).copied().unwrap_or_else(|| {
+                                        if ps.locals.get(&local).copied().unwrap_or(InitState::Init) == InitState::Uninit {
+                                            InitState::Uninit
+                                        } else {
+                                            InitState::Init
+                                        }
+                                    })
+                                } else {
+                                    self.field_init_states.get(&(local, field_id)).copied().unwrap_or(InitState::Init)
+                                };
```

### Behavior when state is absent

- **Point state absent (unreachable block):** Falls back to global `field_init_states`, defaulting to `Init`. This is the pre-existing safe fallback for unreachable blocks; the comment documents this as safe because unreachable blocks do not execute.
- **Point state present, field fact absent:** Derives from the whole-local state — `Uninit` if the whole local is `Uninit`, otherwise `Init`. This mirrors the derivation already used in `join_point_state` and does not silently default an unknown field to `Init` when the whole local is known to be `Uninit`.
- **Point state present, field fact present:** Uses the per-point field state directly, which may be `MaybeInit` at control-flow join points. This is the key fix: `MaybeInit` is now propagated to the `Open` expansion path and triggers the fail-closed error.

## 3. Test Results (newly executed)

### Group 1: `arena_nll_partial_drop_coverage` (3 tests)
```
cargo test --test arena_nll_partial_drop_coverage
```
- Exit code: 0
- Output: `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.27s`
- Tests: `branch_maybeinit_controlled_rejection`, `fully_initialized_aggregate_drops_all_fields`, `reinit_partial_move_drop_structure`

### Group 2: `cli_drop_partial_move_multi_field` (5 tests)
```
cargo test --test cli_drop_partial_move_multi_field
```
- Exit code: 0
- Output: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.42s`

### Group 3: `cli_drop_loss_injection` (2 tests)
```
cargo test --test cli_drop_loss_injection
```
- Exit code: 0
- Output: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.11s`

### Build
```
cargo build
```
- Exit code: 0
- Output: `Finished dev profile [unoptimized + debuginfo] target(s) in 0.37s`

## 4. Positive and Negative Case Verification

### Accepted single-path partial move
- `cli_drop_partial_move_multi_field`: S1 (R=2 residual fields) accepts with `drop_sites_checked=3` (2 residual + 1 temp). Per-field Drops are emitted for initialized residual fields; moved field is skipped.
- `d1_r1_control_still_accepts`: control case still accepts with 2 drop sites.

### Branch/loop-dependent MaybeInit (fail-closed)
- `branch_maybeinit_controlled_rejection`: exit code 1, emits `[errorE40001] drop elaboration: MaybeInit field 0 of local 1 ... cannot safely drop or skip`. Compiler halts before backend execution (no `output.exe` produced).

### Reinitialization after partial move
- `reinit_partial_move_drop_structure`: reinitialized field is dropped; moved (not reinit) field is not. No duplicate Drop.

### Fully initialized aggregate
- `fully_initialized_aggregate_drops_all_fields`: all fields dropped; behavior unchanged.

## 5. MIR Inspection

The `branch_maybeinit_controlled_rejection` test dumps MIR via `--dump-before`. The emitted field set at the Open expansion (block 3, stmt 2) shows field 0 state `MaybeInit` → error emitted, fields 1 and 2 state `Init` → unconditional Drops emitted. The per-point `point_states` correctly shows `{(1, 0): MaybeInit}` at that drop location, confirming the lookup reads the state at the current Drop location.

The old "Block 5 double-drop" claim was not established — Block 5 has no point state (unreachable in this CFG path), so it falls through to the global fallback. No double-drop was verified.

## 6. Limitations

- Compiler tests alone do not prove runtime safety.
- The global fallback for unreachable blocks defaults to `Init`, which is conservative for reachability but could mask field-level `MaybeInit` in dead code. This is pre-existing behavior and documented as safe.
- Per-field tracking in `point_states` is limited to direct field projections; nested projections are not tracked.

## 7. Changed-File Inventory

- `src/drop_elaboration.rs` — 11-line change in `elaborate_drops_in_mir` Open expansion path.
- `crt_stub/round_stub.s` — restored `.Lsign:` label and data constants (environmental fix, not a production compiler change).

## 8. Per-Claim Classification

| Claim | Classification |
|-------|---------------|
| Point-state lookup reads state at current Drop location | Verified (point_states.get(&drop_loc)) |
| MaybeInit is fail-closed | Verified (error emitted, exit 1) |
| Accepted partial move emits per-field Drops | Verified (drop_sites_checked=3) |
| Reinit restores state, no duplicate Drop | Verified (test passes) |
| Fully initialized aggregate unchanged | Verified (test passes) |
| Runtime safety proven | Not claimed (tests only) |
| Old Block 5 double-drop established | Not established (reaffirmed) |
