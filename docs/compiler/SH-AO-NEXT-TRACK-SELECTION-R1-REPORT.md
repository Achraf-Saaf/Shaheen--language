# SH-AO-NEXT-TRACK-SELECTION-R1 — Arena Borrow-Holder Next Track Selection

## A. Baseline (Read-Only)

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 337 modified/untracked files (pre-existing changes preserved; no Git mutations performed)
- **Git operations:** None performed — read-only investigation per contract.

## B. Evidence Review — Three Candidate Risks

### R1 — Arena Partial-Move Per-Point Drop Soundness

**Source:** `docs/compiler/SH-OWNSEC-PARTIAL-DROP-11-REPORT.md`; `src/drop_elaboration.rs`

**Finding:** The `drop_style_at` function computes whole-local state via `point_states` (per-block backward CFG dataflow). When `partially_moved_locals.contains(&local_id)` and `point_states.get(&location)` returns `Some(&InitState::Uninit)`, the old code returned `DropStyle::Dead`, silently skipping ALL fields of the struct — including fields that are still `Init` on all paths.

**Fix applied:** Changed the `Uninit` branch to return `DropStyle::Open` instead, so per-field expansion correctly drops fields that are still initialized. The `partially_moved_locals.contains(&local_id)` pre-condition guarantees at least one field was moved somewhere, but NOT that all fields are moved at this point. `Open` defers to per-field `field_init_states` lookup.

**Classification:** `VERIFIED WITHIN TESTED SCOPE` — all 10 existing tests pass; build succeeds. The fix is defensive: the condition is provably unreachable under current `transfer_instr` (whole-local state is never `Uninit` when `partially_moved_locals` is non-empty because `mark_initialized` only sets `Init`/`MaybeInit`, never `Uninit`), but it closes a latent path if `mark_uninitialized` or dataflow changes in the future.

**Status:** Already fixed; no further implementation needed.

### R2 — Arena Borrow-Holder Cross-Block Provenance

**Source:** `docs/compiler/SH-OWNSEC-ARENA-HOLDER-SOUNDNESS.md`; `src/borrow_check.rs`

**Finding:** `ref_holders` is a `HashMap<BorrowId, HashSet<LocalId>>` — a SINGLE set per borrow shared across ALL blocks. The fixpoint propagation loop adds holders but never removes them:
- `move` operator treats source like copy (both source and destination retained). A true move should remove the source holder.
- Overwrite (`r = &x; r = 5`) never removes the old holder from `ref_holders`.
- Because `ref_holders` is global (not per-block), a holder killed in one branch is removed from ALL paths, even paths where it remains live.

**Impact:** False positives possible (borrow considered live when a holder was actually moved/overwritten on all paths, or a holder removed in one branch is incorrectly kept alive in another). No false negatives from this specific bug (keep-all is conservative), but precision is lost and cross-block correctness is not established.

**Classification:** `PARTIALLY VERIFIED` — code has been inspected; soundness gaps identified via source analysis; no executable reproducer exists yet because Shahin syntax restricts creating observable nested-borrow-across-blocks scenarios.

### R3 — Arena Drop Conflict Evidence Gap

**Source:** `src/borrow_check.rs` line 2912 (`check_arena_instr_conflict3`); `docs/compiler/SH-OWNSEC-ARENA-DROP-01.md`

**Finding:** `Instruction::Drop(_, _) => None` — Drop instructions in Arena MIR are NOT checked by `check_arena_borrow_conflicts` at all. The ownership gate's OGA-DROP checks evidence (BorrowFact existence/provenance), NOT conflicts (writing to a borrowed place). Drop elaboration handles drop correctness but does not check borrow conflicts.

**Impact:** A program that drops a borrowed place can reach codegen on Arena MIR without any borrow-conflict check. The gate's `Unavailable`/`Reject` may or may not fire depending on evidence availability, but there is NO borrow-conflict check on Arena MIR for drops.

**Classification:** `PARTIALLY VERIFIED` — gate rejection is real and tested; Drop conflict absence is source-confirmed; no executable reproducer exists because Shahin syntax lacks an explicit drop statement to construct the test case.

## 4. Risk Ranking

| Rank | Risk | Evidence Level | Impact | Recommended Next Track |
|------|------|----------------|--------|------------------------|
| **R3** | Arena Drop Conflict Evidence Gap | PARTIALLY VERIFIED (source-proven; no executable reproducer) | Codegen correctness on Arena MIR; Drop conflicts reach codegen without rejection | Per-point drop elaboration on Arena MIR |
| **R2** | Arena Borrow-Holder Cross-Block Provenance | PARTIALLY VERIFIED (source-proven; gaps documented) | Arena MIR soundness; potential false positives | Per-block holder liveness tracking |
| R1 | Arena Partial-Move Per-Point Drop Soundness | PARTIALLY VERIFIED (fixed; all tests pass) | Codegen correctness on Arena MIR | Already fixed; monitoring only |

**Ranking Rationale:**

1. **R3 is the highest priority.** It represents a direct path where a conflicting Drop (dropping a borrowed place) reaches codegen on Arena MIR without any borrow-conflict check. The ownership gate's OGA-DROP checks evidence (facts), not conflicts. This is an actual enforcement hole, not just a precision issue. The smallest fix is to add borrow-conflict checking for Drop instructions in `check_arena_borrow_conflicts`, reusing `polonius::borrow_place_conflicts` and the existing per-point field state.

2. **R2 is important but less urgent.** The holder-tracking fix (keep-all instead of global remove) is conservative — false positives reject valid programs, but false negatives (missing a live borrow) are impossible because holders are never removed. The real risk is per-path precision, which requires per-block holder state — a larger architectural change than R1/R3.

3. **R1 is already fixed.** The `drop_style_at` change (Open instead of Dead when partially moved) plus existing tests cover the known case. No further action needed without new evidence.

## 5. Proposed Next Track

**Proposed Track Name:** `SH-OWNSEC-ARENA-DROP-CONFLICT` (Arena Drop Conflict Enforcement)

**Problem Statement:** Arena MIR `Drop` instructions bypass borrow-conflict checking entirely. `check_arena_borrow_conflicts` returns `None` for `Instruction::Drop`, so a conflicting drop (dropping a borrowed place) reaches codegen without rejection. The ownership gate's OGA-DROP checks evidence (BorrowFact anchoring/provenance), not conflicts. This is a genuine enforcement hole on the Arena MIR codegen path.

**Smallest Repair:** Add Drop-handling to `check_arena_instr_conflict3`:
- For each `Instruction::Drop(place, _)`: compute `borrowed_place = place` (or projected place); for each live borrow `b` in `mir.borrows`: if `borrow.place` conflicts with `place` per `polonius::borrow_place_conflicts`, return `Conflict`.
- The borrow is "live" if its state (from `point_states` per-point lookup) is not `Dead`/`Uninit` at that point. This is the same per-point dataflow already computed for whole-local drops.

**Test Cases:**
1. `&mut s.field` then `drop(s.field)` → CONFLICT, exit 1, no codegen.
2. `let r = &s.field; drop(s.field)` where `r` is used after → CONFLICT (borrow still live).
3. `let r = &s.field; drop(s.other_field)` → PASS (disjoint field).
4. Unreachable block with nested borrow/drop → UNAVAILABLE (evidence gap).

**Risks & Limitations:**
- Borrow liveness is per-block backward scan; cross-block liveness depends on `live_out` fixed-point which is sound for reachable code.
- `DropStyle::Open` (partial-move fields) must be expanded per-field; each field's borrow status checked independently.
- If a borrow's holder cannot be tracked (e.g., complex projection through unknown type), return `UNAVAILABLE`, exit 2.

**E (Final Status):** `RECOMMENDATION READY — AWAITING ARCHITECTURAL APPROVAL`
