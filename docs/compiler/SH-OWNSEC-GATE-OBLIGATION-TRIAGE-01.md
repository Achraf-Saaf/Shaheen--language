# SH-OWNSEC-GATE-OBLIGATION-TRIAGE-01 — Read-Only Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Obligation evidence matrix

| Obligation | Input evidence | Satisfied/Failed/Unavailable cause | Source-tested? | Gap |
|---|---|---|---|---|
| OGA-PROV (OGA-07) | canonical borrow/move tables (sema) | Satisfied if all borrows/moves have facts; Failed on false provenance | TESTED (ownership_gate_e2e_halt) | none known |
| OGA-UAM | move records + type props | Failed on use-after-move; Unavailable on missing facts | TESTED (cli_partial_move_verdict_cells) | none |
| OGA-MOVE | move facts + carrier | Failed on bad move; Unavailable on missing fact | TESTED (cli_partial_move_verdict_cells) | none |
| OGA-BORROW | BorrowData.fact (canonical BorrowFact) | Satisfied if fact resolves; Unavailable if None | TESTED (arena_projected_borrow_provenance, SH-OWNSEC-BORROW-PROVENANCE-02) | nested/unknown-type untested (fail-closed by construction) |
| OGA-NLL | storage-lifetime analysis over shipping MIR | Failed on violation; Unavailable on missing data | TESTED (arena_nll_borrow_conflict: double mutable borrow) | live-borrow-through-drop untested (structurally enforced) |
| OGA-DROP | MirDropRecord 1:1 record↔emission audit + need_drop | Failed on gap/violation; Unavailable on missing | TESTED (cli_drop_loss_injection: intra/whole-block loss) | partial-move per-point soundness deferred |
| OGA-DBLFREE | exactly-once destruction state machine | Failed on R1/R2/R3; Unavailable on ambiguous | TESTED (cli_ownership_loop_cells: DBLFREE-R1/R3) | partial-move per-point soundness deferred |

## 3. MIR identity/coordinate alignment
- Drop records carry `DropId` (minted at commit_drop_schedule) and `Location` (block, statement). The gate audits 1:1 record↔emission by identity. Insertion of automatic drops on the adapter clone does NOT affect the original's drop_records (proven by SH-OWNSEC-NLL-ARENA-02 test).
- Move records carry `fact: Option<FactId>` (canonical). Arena_to_mir never fabricates; absence → Unavailable.

## 4. Highest-priority proven gap
Partial-move per-point drop soundness (the deferred `Open` drop style). This is the only remaining known soundness gap in drop scheduling: per-point correctness of partial drops is not yet implemented, and the `Open` style is a placeholder. It is documented as deferred but not yet scoped for implementation.

## 5. Recommendation
READ-ONLY INVESTIGATION REQUIRED

Scope: investigate the partial-move per-point drop soundness gap (commit_drop_schedule / drop_elaboration / Open style) to define the smallest correct fix. Files: src/drop_elaboration.rs, src/arena_to_mir.rs (drop records), src/ownership_gate.rs (OGA-DROP). No implementation now.

Conditions of acceptance (future): per-point correctness proven by tests; no regression in cli_drop_partial_move_multi_field or cli_ownership_loop_cells.

## 6. Stop
Read-only triage complete; no implementation performed.
