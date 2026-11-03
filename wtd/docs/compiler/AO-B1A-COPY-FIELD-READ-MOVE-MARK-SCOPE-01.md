# AO-B1A-COPY-FIELD-READ-MOVE-MARK-SCOPE-01 -- bounded scope (APPROVED)

**Status:** APPROVED by the owner (2026-10-20, "ابدا" -> start). Implementation
begins under this scope only.
**Date:** 2026-10-20.
**Finding source:** `AO-CORPUS-REJECT-25-REMEDIATION-CONTRACT-01.md` section 4
(RC-2), section 8 rows 5 / 19 / 23 plus the DROP columns of rows 1 / 2.
**Target file (only):** `src/drop_elaboration.rs`.
**Explicitly NOT touched:** `ownership_gate.rs`, `mir_to_ir.rs`, `ast_to_mir.rs`,
`mir.rs`, `mir_optimize.rs`, `nll.rs`, `semantic_arena.rs`, `semantic/*`,
`main.rs`, `error_reporter.rs`, `diagnostic.rs`, `arena_to_mir.rs`.

---

## 1. Defect

`src/drop_elaboration.rs:641-665`, inside `collect_init_states`:

```rust
if let Rvalue::FieldAccess { result_ty: _, object, field, struct_type } = rvalue {
    if let Operand::Copy(_, base_place) = object {          // :644
        ... self.mark_field_moved(base_local, field_idx);    // :648 -> :748
```

A field **read** (`operand Copy`) is recorded as a field **move**:
`mark_field_moved` sets `field_init_states[(local, field)] = Uninit` and
inserts the local into `partially_moved_locals`.

The codegen contradicts the premise (`src/mir_to_ir.rs:5139-5171`): a `Str`
field read lowers to `%dup = call i8* @shahin_strdup(...)` ("the source struct
stays readable for later uses"), and `:5173-5199` deep-copies struct payloads
"so both can be dropped independently". The source field stays live and keeps
owning its payload.

Observed chain: every read field becomes `Uninit` -> the local is a
`partially_moved_locals` member -> `drop_style_at` returns `Open` -> the `Open`
expansion skips every `Uninit` field -> **zero field drops**; the duplicate
scope-exit whole-local drop then evaluates `Dead` and is pruned -> no
destruction at all -> `OGA-DROP-MISSING-DROP`. The payload really leaks; the
gate is right and the lowering is wrong.

## 2. Change (minimal)

Drive the field-moved mark from the **real consume channel** only:

* `Operand::Copy(..)` on the `FieldAccess` object = a *read* (deep copy on the
  current codegen) -> **do not mark**;
* `Operand::Move(..)` on the object = a real consume -> mark, exactly as today.

That is a one-token predicate change (`Copy` -> `Move` at `:644`) plus a
comment correction. The `MoveData`-driven detection at `:667-683` (real MIR
move records) is untouched and remains the independent consume witness.

No gate change, no type-classification change (`nll::needs_drop` untouched), no
diagnostic/verdict-format change.

## 3. Expected movement (pinned manifest)

* Row 5 `tests/basics/test_minimal_kaf.sha`: `Reject -> Accept`
  (`OGA-DROP-MISSING-DROP` cleared; `drop_sites_checked >= 2`,
  `dblfree_violation = 0`).
* Row 19 `tests/features/test_struct_ownership_full.wtd`: `Reject -> Accept`.
* Row 23 `tests/fixtures/ownership_valid_struct_move.wtd`: `Reject -> Accept`;
  `tests/test_ownership_regression.rs::valid_struct_move_and_field_string_move_pass_mir_nll`
  stays green.
* Rows 1 `compiler/combined.sha` and 2 `compiler/lexer_state.sha`: the DROP
  column clears; both stay `Reject` on their other obligations (PROV / BORROW /
  NLL / DBLFREE).
* **Every other row of section 8 must not move.**

## 4. Risk (the one to measure)

The branch exists to prevent a double free (`:641-642`). If any lowering path
aliases a field instead of deep-copying it, removing the mark for reads would
drop both the source field and the aliasing copy -> a real `DBLFREE-R2`.

Mitigation and acceptance:

1. full-corpus delta of `dblfree_violation` / `drop_violation` /
   `dblfree_sites_checked` before vs after (must be 0 -> 0 where it was 0, and
   no new `OGA-DBLFREE` diagnostic anywhere);
2. byte-level `[GATE-*]` A/B over `.sha` + `.wtd` (665 fixtures): only the
   expected rows may differ;
3. `cargo test --lib` green (baseline 1818 / 0 / 7) plus the ownership
   regression suite;
4. if any unexpected row moves, or a new double-free appears, **stop and
   re-scope** -- do not widen the change.

## 5. Verification plan

| id | check |
|---|---|
| V1 | unit: `copy_field_read_does_not_mark_field_moved` (read -> field stays `Init`, style `Static`, no partial move) + positive control (`Move` -> `Open` + `Uninit`); update the existing `test_partial_reinit_from_collect_init_states` step 2 to the `Move` host (it currently encodes the defect) |
| V2 | CLI: rows 5 / 19 / 23 `--dump-gate-report` -> `Accept`, `drop_sites_checked >= 2`, `dblfree_violation = 0`; rows 1 / 2 DROP clears but verdict unchanged |
| V3 | corpus A/B (665 `.sha` + `.wtd`), byte-level `[GATE-*]`; verdict/obligation/stats delta |
| V4 | `cargo test --lib` + `tests/test_ownership_regression.rs` |
| V5 | differential `dblfree_*` / `drop_*` counters over the whole corpus |

## 6. Out of scope

B1b (drop flags / `Conditional` + `Open` -> real guards, RC-4), B1c (scope-exit
drops for `need_drop == Drop` locals, RC-1 candidate B), B3 (`ast_to_mir`
call-result binding, RC-3), B4 (`Reject -> Unavailable`, RC-5 G3), G3, NLL,
C1-4, identity retirement, the `--arena` carrier.
