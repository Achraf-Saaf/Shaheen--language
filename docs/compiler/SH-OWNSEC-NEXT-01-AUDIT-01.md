# SH-OWNSEC-NEXT-01 — Post-D2 Ownership/Security Integration Audit (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`
- HEAD: `df1efa2` (plus extensive pre-existing tracked/untracked modifications; not cleaned).
- Working tree is dirty with many modified/deleted files; no Git operations performed.

## 2. MIR / gate / backend paths (proven by source)

### Default path
`src/main.rs` (~2496): builds `OwnershipInput` from `sema_arena` (canonical borrow/move tables), runs `nll::validate_nll` earlier, constructs `OwnershipForward`, calls `gate.evaluate(&mir_functions)`. `Reject` → prints diagnostics, `process::exit(1)`. `Accept` → proceeds to MIR→IR (`generate_ir_from_mir`), now returns `Result`; on `Err` prints backend error and exits 1. `--dump-gate-report` emits the report after the real decision.

### Arena path
`src/main.rs` (~1873): builds `OwnershipInput` with `arena: None`, runs gate `evaluate`. `Reject` → exit 1. Does NOT call `nll::validate_nll` (so E40001-style NLL drop-while-borrowed checks are skipped). Arena lowering (`arena_to_mir`) rejects projected moves before the gate (B-2). Gate report mirroring added (SH-AO-B6).

## 3. Security obligation table

| Obligation | Location | Witness | Test | Gap |
|---|---|---|---|---|
| NLL drop-while-borrowed (default) | `src/nll.rs::validate_borrows` | E40001 emission | e2_references_nll (26/27) | D1 partial (unused borrow fixed; live-borrow not verified) |
| Ownership gate verdict | `src/ownership_gate.rs::evaluate` | Accept/Reject/Unavailable | cli_partial_move_verdict_cells | none known |
| Canonical move provenance | `src/ast_to_mir.rs::lower_consuming_expression` | MirMoveRecord + fact | cli_partial_move_verdict_cells | none |
| Partial-move drop scheduling | `commit_drop_schedule` / drop_elaboration | Open expansion | cli_drop_partial_move_multi_field | partial moves remain per-point unsound (deferred) |
| Projected-move backend codegen | `src/mir_to_ir.rs::operand_to_string` | getelementptr+load | d2_projected_operand_backend | only pure Field on struct bases |
| Arena projected-move boundary | `src/arena_to_mir.rs::consuming_transfer` | lowering error | d2 (arena rejects) | intentional boundary |
| Backend controlled errors | `generate_ir_from_mir` → Result | exit 1 on Err | d2 tests | none |

## 4. Identified gaps (ordered by impact)
1. **Arena skips NLL validation** — projected borrows are not checked for drop-while-borrowed conflicts; gate verdict alone is the only signal. (UNVERIFIED safety claim for arena.)
2. **D1 live-borrow not verified** — unused-borrow fix is by construction only; no automated test. (PARTIALLY VERIFIED, per closure record.)
3. **Partial-move per-point soundness deferred** — `Open` drop style not yet per-point correct; documented as deferred.
4. **D-2 backend supports only pure Field projections** — nested/other projections panic→now controlled error, but not supported.
5. **Runtime safety unverified** — no runtime evidence; compilation success is not safety.

## 5. Facts vs inferences vs unverified
- **PROVEN BY SOURCE**: gate Reject exits before backend; arena rejects projected moves at lowering; default path runs NLL; backend errors now propagate as Result.
- **TESTED**: partial-move verdict cells, b6 arena gate report, d1 unused borrow, d2 projected operand.
- **INFERRED**: live-borrow rejection preserved by construction (D1).
- **UNVERIFIED**: arena ownership safety, runtime safety, partial-move per-point soundness, production readiness.

## 6. Single recommended next step
Implement a narrowly scoped **NLL validation parity for the arena path** (run `nll::validate_nll` on arena MIR before the gate, or document why it is intentionally skipped), with acceptance criteria: arena no longer silently skips drop-while-borrowed checks; existing arena tests remain green; no change to gate semantics. Scope: `src/main.rs` (arena block) + `src/nll.rs` only if needed. Do not expand arena projected-move support.

Then STOP for architectural review.
