# SH-OWNSEC-DROP-DUPLICATE-02 — Evidence Report

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations)
- No source/test/document modifications performed

## 2. MIR CFG Analysis (via `--dump-before`, pre-optimization)

### Block structure and reachability

| Block | Terminator | Incoming edges | Reachable? | Drops |
|-------|-----------|----------------|------------|-------|
| 0 | SwitchInt (discr: local 0) | entry | Yes | 0 |
| 1 | Goto(3) | Block 0 (then branch) | Yes | 1 (Local 2, []) |
| 2 | Goto(3) | Block 0 (otherwise branch) | Yes | 0 |
| 3 | Return | Block 1, Block 2 | Yes | 2 (Local 1, [F1]), (Local 1, [F2]) |
| 4 | Goto(5) | None | **No** | 0 |
| 5 | Return | Block 4 (unreachable) | **No** | 4 (Local 1, [F1],[F2],[F1],[F2]) |

### CFG edges
- Block 0 → Block 1 (SwitchInt target: discr == 1)
- Block 0 → Block 2 (SwitchInt otherwise)
- Block 1 → Block 3 (Goto)
- Block 2 → Block 3 (Goto)
- Block 4 → Block 5 (Goto) — Block 4 has NO incoming edges → unreachable
- Block 5 → (Return, no successors) — unreachable transitively

### Reachable execution paths
- **Then path:** Block 0 → Block 1 → Block 3. Drops: Local 2 (temp) + F1, F2 at block 3.
- **Else path:** Block 0 → Block 2 → Block 3. Drops: F1, F2 at block 3.

### Unreachable blocks
- Block 4: no incoming edges → unreachable
- Block 5: only reachable via Block 4 → unreachable. Its 4 drops (F1, F2, F1, F2) **never execute**.

## 3. Drop Analysis

### Reachable drops (execute on all paths)
- Block 3: `Drop(Local 1, [Field(1)])`, `Drop(Local 1, [Field(2)])` — 2 drops, one per residual field

### Unreachable drops (never execute)
- Block 5: 4 drops (F1, F2, F1, F2) — dead code from optimization

### Double-drop assessment
**NO double-drop on any reachable path.** Fields 1 and 2 are dropped exactly once (at block 3) on both execution paths. The 4 drops in block 5 are in an unreachable block and never execute.

### Field 0 (MaybeInit) assessment
Field 0 is NOT dropped on any path:
- Then path: field 0 moved (not dropped, ownership transferred)
- Else path: field 0 is live but skipped (MaybeInit → error + skip) → **leak on else path**

The MaybeInit error prevents execution, masking the leak.

## 4. Correction of SH-OWNSEC-PARTIAL-DROP-23 Report

The SH-OWNSEC-PARTIAL-DROP-23-REPORT incorrectly claimed a **double-drop bug** based on misreading block 5's drops as reachable. The corrected analysis shows:

- Block 5 is **unreachable** (no incoming edges from any reachable block)
- Block 5's 4 drops are **dead code** that never executes
- The only reachable drops are at block 3 (2 drops: F1, F2) — no double-drop
- The real latent issue is a **leak of field 0 on the else path**, masked by the MaybeInit error

### What was wrong in the previous report
The previous report claimed "Fields 1 and 2 are dropped twice: once at the merge point (block 2) and once at the function exit (block 3)." This was incorrect because:
1. Block 2 has 0 drops (not 2) in the pre-optimization MIR
2. Block 5 (which has 4 drops) is unreachable, not the function exit
3. Block 3 (the actual function exit) has 2 drops (F1, F2) — single drop per field

## 5. Obligation Evidence

| Obligation | Evidence source | Result |
|------------|-----------------|--------|
| OGA-PROV | Canonical provenance table | Failed (fact `None` for projected borrow, pre-B-1 fix) |
| OGA-BORROW | `mir.borrows` — empty | Unavailable (no borrow fact registered) |
| OGA-MOVE | `mir.move_records` — `Move(Local 0, projection[Field(0)])` | Not triggered (not a move gate) |
| OGA-NLL | `validate_nll` on cloned MIR (arena path) | Passes (borrow_end = borrow location) |
| OGA-DROP | `drop_records` audit (record-emission 1:1) | Satisfied |
| OGA-DBLFREE | `commit_drop_schedule` check | Satisfied |

## 6. Commands and exit codes

| Command | Exit code | Result |
|---------|-----------|--------|
| `cargo test --test arena_nll_partial_drop_coverage` | 0 | 4 passed |
| `cargo test --test cli_drop_partial_move_multi_field` | 0 | 5 passed |
| `cargo test --test cli_ownership_loop_cells` | 0 | 5 passed |
| `cargo test --test cli_drop_loss_injection` | 0 | 2 passed |
| `cargo test --test b6_arena_gate_report` | 0 | 3 passed |
| `cargo test --test d1_unused_borrow_lifetime` | 0 | 2 passed |
| `cargo test --test arena_nll_borrow_conflict` | 0 | 2 passed |
| `cargo test --test arena_projected_borrow_provenance` | 0 | 1 passed |
| `cargo test --test arena_projected_borrow_boundary` | 0 | 2 passed |
| `cargo test --test d2_projected_operand_backend` | 0 | 2 passed |
| `cargo test --test arena_nll_original_mir_immutability` | 0 | 2 passed |
| `cargo build` | 0 | success |

## 7. Adversarial review

### Can a branch merge select a field based on another path's final global state?
- For reachable blocks: NO — per-point field state is used. The global `field_init_states` is only used as fallback for unreachable blocks.
- For unreachable blocks: YES — global state is used. But unreachable blocks never execute, so this has no runtime effect.

### Can loop iteration order alter the chosen field set?
- For reachable blocks: NO — per-point field state is computed via dataflow fixpoint, which is order-independent.
- For unreachable blocks: YES — global state is used. But unreachable blocks never execute.

### Can a reinitialized field be incorrectly skipped?
- NO — reinit sets field state to Init; field is dropped unconditionally.

### Can a MaybeInit field reach accepted code without a valid drop or explicit rejection?
- NO — MaybeInit -> error -> exit 1 -> no backend execution.

### Can the new logic emit duplicate Drops or omit a definitely initialized field?
- Duplicate Drops: NO on reachable paths. Block 5 (4 drops) is unreachable; block 3 (2 drops) is the only reachable drop site for residual fields.
- Omit definitely initialized field: NO — Init fields are dropped unconditionally.

### Can the fix change the MIR location or identity used by existing drop-record audits?
- NO — `drop_records` are created during `commit_drop_schedule` (after elaboration) with committed ids. The elaboration changes instruction lists but `commit_drop_schedule` re-anchors records.

### Critical finding: Latent leak on else path
Field 0 (MaybeInit) is never dropped on the else path (where it's live). The MaybeInit error prevents execution, masking the leak. If the MaybeInit error were suppressed, field 0 would leak on the else path. This is a correctness gap, not a safety violation (no double-free).

## 8. Classification

### Per-claim classification:

| Claim | Classification | Evidence |
|-------|---------------|----------|
| MaybeInit -> controlled rejection (exit 1) | VERIFIED WITHIN TESTED SCOPE | Real CLI test: exit code 1, diagnostic printed, no new output |
| MaybeInit field skipped (leak) in rejected output | PROVEN BY SOURCE | Open expansion: `continue` on MaybeInit |
| Missing point state -> global fallback | PROVEN BY SOURCE | `drop_style_at` returns Open when point_states missing; Open expansion uses `field_init_states` |
| Cleanup blocks outside normal dataflow | PROVEN BY SOURCE | `compute_point_states` only follows normal CFG edges from entry |
| Per-point field state tracked | PROVEN BY SOURCE | `PointState.fields` populated during transfer; `join_point_state` merges per-field |
| Per-point field state consumed in Open expansion | VERIFIED WITHIN TESTED SCOPE | Used for reachable blocks; falls back to global for unreachable blocks |
| `field_drop_flags` unwired | PROVEN BY SOURCE | `get_or_create_field_drop_flag` has zero callers |
| No duplicate Drops on reachable paths | **VERIFIED BY SOURCE** | Block 5 (4 drops) is unreachable; block 3 (2 drops) is the only reachable drop site for residual fields |
| Latent leak on else path (field 0) | **PROVEN BY SOURCE** | MaybeInit -> skip -> field 0 never dropped on else path; masked by error |
| No runtime safety established | PROVEN | No runtime execution tests |

### Overall classification: **PARTIALLY VERIFIED**

- MaybeInit rejection: VERIFIED — controlled error path produces diagnostic -> exit 1 -> no backend execution -> no new output
- Missing point state handling: VERIFIED AS SOURCE BEHAVIOR — global fallback only applies to unreachable blocks (which never execute)
- Per-point field state consumption: VERIFIED WITHIN TESTED SCOPE — infrastructure exists and is consumed for reachable blocks; unreachable blocks use global fallback (safe, since they never execute)
- **No double-drop on reachable paths:** VERIFIED — block 5 (4 drops) is unreachable; block 3 (2 drops) is the only reachable drop site
- **Latent leak on else path:** PROVEN — field 0 (MaybeInit) is never dropped on the else path; masked by MaybeInit error
- Runtime safety: UNVERIFIED — no runtime execution tests; compilation success != runtime safety

**No implementation performed. No Git state changes. No source/test/doc modifications.**

**STOP.** Awaiting architectural review. No further action without explicit authorization.
