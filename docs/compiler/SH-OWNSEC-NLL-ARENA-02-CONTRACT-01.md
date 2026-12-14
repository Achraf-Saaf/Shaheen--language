# SH-OWNSEC-NLL-ARENA-02 — Canonical Adapter Contract and Implementation Plan

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations).

## 2. Default automatic-drop mechanism (proven by source)
- `src/nll.rs::insert_automatic_drops(mir, semantic)` (line 1448):
  - Analyzes liveness (`NllAnalyzer`).
  - For each local needing drop, inserts `Instruction::Drop` after its last use (or at end of returning block if unused).
  - Uses `pos` re-anchoring for instruction indices.
  - Depends on `mir.locals` types and `semantic` (needs_drop, type info).
  - Mutates instruction lists and indices.
- `elaborate_drops` (src/drop_elaboration.rs) runs after, expanding Open/partial drops.
- `commit_drop_schedule` (src/main.rs, after borrow_check) commits drop records for the gate audit.

## 3. Arena drop model (proven by source)
- `src/arena_to_mir.rs` inserts `Instruction::Drop` only for explicit source `drop` statements (line ~997). No automatic scope-exit drops. No `insert_automatic_drops` call. No `commit_drop_schedule` parity for automatic drops (drop_records are produced for explicit drops only).
- Therefore arena MIR lacks the scope-exit drops that NLL's drop-while-borrowed check requires.

## 4. Adapter contract (proposed, not implemented)

### Inputs
- `arena_mir: &MirFunction` (original, untouched).
- `semantic: &SemanticArena`.

### Output
- `adapted_mir: MirFunction` (independent clone) suitable for NLL validation only.
- `Vec<String>` diagnostics from `nll::validate_nll(&adapted_mir, semantic)`.

### Transformations (on the clone only)
1. Clone `arena_mir`.
2. Call `nll::insert_automatic_drops(&mut adapted, semantic)` on the clone to insert scope-exit drops.
3. Do NOT call `elaborate_drops` or `commit_drop_schedule` on the clone (those mutate drop records/provenance; the clone is validation-only).
4. Run `nll::validate_nll(&adapted, semantic)`.

### Invariants preserved
- Original arena MIR is not mutated: move_records, drop_records, borrow tables, provenance, and locations remain unchanged for the gate and backend.
- The adapter's drops are used solely for NLL validation; they are never emitted or audited.
- No canonical provenance or move facts are altered.

### Failure semantics
- If `insert_automatic_drops` cannot be applied safely (e.g., missing type info), the adapter returns an error diagnostic; the pipeline treats it as a fatal NLL failure (no Accept, no backend access).
- Any NLL error → fatal diagnostic → no gate Accept → no backend.

### Ordering (target)
`Arena MIR construction → (adapter clone + insert_automatic_drops) → nll::validate_nll → fatal diagnostic on violation → Ownership Gate → backend`.

## 5. Files/functions expected to change (future implementation)
- `src/main.rs` (arena block): add adapter call before gate; propagate NLL errors as fatal.
- `src/nll.rs`: possibly expose `insert_automatic_drops` (already pub) — no change expected.
- New module `src/arena_nll_adapter.rs` (optional) or inline in main.rs.
- Tests: new arena NLL regression tests (see acceptance criteria).

## 6. Risks (proven vs inferred)
- PROVEN: insert_automatic_drops mutates instruction indices and depends on last_use/liveness; running it on a clone avoids mutating original.
- INFERRED: the clone's automatic drops will make NLL detect drop-while-borrowed conflicts equivalent to default. Needs testing.
- UNVERIFIED: whether arena's existing drop_records interact with the inserted drops (they don't, because clone is separate).

## 7. Acceptance criteria (future)
- Arena rejects a documented borrow-during-drop case (E40001).
- A valid borrow is not falsely rejected.
- Missing drop info → fatal, not Accept.
- Default path behavior unchanged (regression tests).
- Move/drop records and provenance unchanged (audit by comparison).
- Backend not reached on NLL failure.

## 8. Smallest implementation plan
1. Add adapter function (clone + insert_automatic_drops + validate_nll).
2. Call it in arena block of main.rs before gate; emit diagnostics; exit on error.
3. Add arena NLL regression tests.
4. Run full relevant test suite.

## 9. Stop
Contract only; no implementation performed.
