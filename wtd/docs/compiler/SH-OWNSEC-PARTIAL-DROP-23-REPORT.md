# SH-OWNSEC-PARTIAL-DROP-23 — Report

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations)

## 2. MIR Drop Structure Evidence

### A. Branch-dependent partial move (MaybeInit case)

**Source:** 3-field struct, field 0 moved on one branch, shared drop after merge.

**MIR Drop instructions (via `--dump-before`, pre-optimization):**

| Block | Drop instruction | Field | Notes |
|-------|-----------------|-------|-------|
| Block 0 | `Drop(Local 2, [])` | temp (moved field) | 1 drop |
| Block 2 (merge) | `Drop(Local 1, [Field(1)])` | field 1 | Per-field expansion |
| Block 2 (merge) | `Drop(Local 1, [Field(2)])` | field 2 | Per-field expansion |
| Block 3 (return) | `Drop(Local 1, [Field(1)])` | field 1 | **DUPLICATE** |
| Block 3 (return) | `Drop(Local 1, [Field(2)])` | field 2 | **DUPLICATE** |

**Critical finding:** Fields 1 and 2 are dropped **twice** — once at the merge point (block 2) and once at the function exit (block 3). This is a **pre-existing double-drop bug** in the drop elaboration. The MaybeInit error for field 0 prevents execution, masking the bug.

**Field 0 (MaybeInit):** NOT dropped (skipped during Open expansion). Error pushed to `self.errors` -> `emit_diagnostic` -> `exit(1)`.

**Verdict:** MaybeInit rejection is VERIFIED (exit 1, no backend, no output). But the double-drop of residual fields is a **latent bug** that would surface if the MaybeInit error were suppressed.

### B. Reinitialization case

**Source:** 3-field struct, field 0 moved then reassigned, field 0 dropped.

**MIR Drop instructions (via `--dump-before`):**

| Block | Drop instruction | Notes |
|-------|-----------------|-------|
| Block 0 | `Drop(Local 0, [])` | Whole-struct drop (1 drop) |
| Block 2 (unreachable) | `Drop(Local 0, [])` x 2 | Unreachable cleanup block (retired later) |

**Key observation:** The struct is NOT partially moved after reinit (field 0 state = Init, `partially_moved_locals` does not contain local 0). So `drop_style_at` returns `Static` -> whole-local drop. No per-field expansion. No double-drop at runtime (unreachable block drops are retired).

**Verdict:** Reinit case produces correct drop structure (1 live drop, whole-struct). Per-field behavior NOT exercised (whole-local drop, not expanded).

### C. Fully initialized aggregate (S4)

**Source:** 3-field struct, no moves.

**MIR Drop instructions:** 1 whole-struct drop (`Drop(Local 0, [])`).

**Gate report:** `drop_sites_checked=1`, `drop_violation=0`, `dblfree_violation=0`.

**Verdict:** Correct (no partial move -> no expansion -> whole drop). No per-field behavior tested.

## 3. CFG/Cleanup Coverage Analysis

### Edge types in `build_cfg` (src/mir.rs:1093)

| Edge type | Created? | Followed by `compute_point_states`? | Reaches cleanup blocks? |
|-----------|----------|-------------------------------------|------------------------|
| Goto | Yes | Yes | Only if target is in CFG |
| SwitchInt | Yes | Yes | Only if target is in CFG |
| Call (normal) | Yes | Yes | Only if target is in CFG |
| Call (unwind) | Yes | Yes | Yes - if unwind target exists |
| DropAndContinue | Never created (dead code) | N/A | N/A |
| Throw (cleanup_block) | Yes | Yes | Yes - if cleanup_block exists |
| Yield (resume/drop) | Yes | Yes | Yes - if drop target exists |
| InlineAsm (target/unwind) | Yes | Yes | Yes - if unwind target exists |
| Return | No edges | N/A | N/A |
| Unreachable | No edges | N/A | N/A |
| TailCall | No edges | N/A | N/A |

### Key findings:
1. **All CFG edge types ARE followed** by `compute_point_states` (worklist follows `cfg.successors(b)`).
2. **Cleanup blocks reachable via unwind/drop/throw edges ARE visited** if such edges exist.
3. **Blocks without point_states are genuinely unreachable** via any CFG edge from `mir.entry`.
4. **No reachable Drop location lacks point state** - this is proven by source (compute_point_states records entries for all instructions in visited blocks).

### `commit_drop_schedule` lifecycle
- Runs after `elaborate_drops` (phase 2 of `ast_to_mir`)
- Iterates ALL `Instruction::Drop` in post-elaboration MIR
- Assigns sequential `DropId` (0..n) to each
- Creates `MirDropRecord` with `retired: None` for each
- `retire_whole_block_removals` called during gate evaluation to retire drops in removed blocks
- Gate audits record-emission 1:1 by id

## 4. Commands and exit codes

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

## 5. Adversarial review

### Can a branch merge select a field based on another path's final global state?
- For reachable blocks: NO - per-point field state is used. The global `field_init_states` is only used as fallback for unreachable blocks.
- For unreachable blocks: YES - global state is used. But unreachable blocks never execute, so this has no runtime effect.

### Can loop iteration order alter the chosen field set?
- For reachable blocks: NO - per-point field state is computed via dataflow fixpoint, which is order-independent.
- For unreachable blocks: YES - global state is used. But unreachable blocks never execute.

### Can a reinitialized field be incorrectly skipped?
- NO - reinit sets field state to Init; field is dropped unconditionally.

### Can a MaybeInit field reach accepted code without a valid drop or explicit rejection?
- NO - MaybeInit -> error -> exit 1 -> no backend execution.

### Can the new logic emit duplicate Drops or omit a definitely initialized field?
- Duplicate Drops: YES (pre-existing bug) - the branch case produces per-field drops at BOTH the merge point (block 2) AND the return block (block 3). This is a double-drop of residual fields (fields 1,2). The MaybeInit error for field 0 prevents execution, masking the bug.
- Omit definitely initialized field: NO - Init fields are dropped unconditionally.

### Can the fix change the MIR location or identity used by existing drop-record audits?
- NO - `drop_records` are created during `commit_drop_schedule` (after elaboration) with committed ids. The elaboration changes instruction lists but `commit_drop_schedule` re-anchors records.

### Critical finding: Double-drop in branch case
The MIR for the branch-dependent partial move shows:
- Block 2 (merge point): `Drop(Local 1, [Field(1)])`, `Drop(Local 1, [Field(2)])` - 2 drops
- Block 3 (return block): `Drop(Local 1, [Field(1)])`, `Drop(Local 1, [Field(2)])` - 2 drops (DUPLICATE)

This is a pre-existing double-drop bug. Fields 1 and 2 are dropped twice: once at the merge point and once at the function exit. The MaybeInit error for field 0 prevents execution, masking the bug.

**This is the strongest evidence that the partial-drop system is NOT sound, even though tests pass.**

## 6. Limitations

- No test for missing point state at cleanup blocks (proven unreachable by source; cannot construct reachable case)
- No test for nested projected borrow (requires source-level reproducer; blocked by semantic errors)
- No test for unknown-type projected borrow (requires source-level reproducer)
- No runtime safety established (compilation success != runtime safety)
- `field_drop_flags` unwired (no runtime conditional drops)
- **Double-drop bug identified** in branch case (fields 1,2 dropped twice) - masked by MaybeInit error

## 7. Classification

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
| No duplicate Drops in accepted programs | **FAILED** | Branch case MIR shows fields 1,2 dropped twice (block 2 and block 3) |
| No runtime safety established | PROVEN | No runtime execution tests |

### Overall classification: **PARTIALLY VERIFIED**

- MaybeInit rejection: VERIFIED - controlled error path produces diagnostic -> exit 1 -> no backend execution -> no new output
- Missing point state handling: VERIFIED AS SOURCE BEHAVIOR - global fallback only applies to unreachable blocks (which never execute)
- Per-point field state consumption: VERIFIED WITHIN TESTED SCOPE - infrastructure exists and is consumed for reachable blocks; unreachable blocks use global fallback (safe, since they never execute)
- **Double-drop bug:** FAILED - branch case produces duplicate drops for residual fields (masked by MaybeInit error)
- Runtime safety: UNVERIFIED - no runtime execution tests; compilation success != runtime safety

**No implementation performed in this audit. No Git state changes. No source/test/doc modifications.**

**STOP.** Awaiting architectural review. No further action without explicit authorization.
