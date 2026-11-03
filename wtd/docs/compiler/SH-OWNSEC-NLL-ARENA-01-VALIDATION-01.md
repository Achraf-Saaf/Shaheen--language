# SH-OWNSEC-NLL-ARENA-01 — Read-Only Validation Report

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (plus pre-existing modifications; no Git operations performed).
- No builds/tests run.

## 2. Call maps

### Default path
`src/ast_to_mir.rs::generate_mir_from_program` → per function:
  - MIR construction (locals, blocks, instructions)
  - `mir_type_check::type_check_mir`
  - `nll::validate_nll(func, self.semantic)`  (src/ast_to_mir.rs:683)
  - `region_inference::validate_region_constraints`
  - `borrow_check::borrow_check`
  - `insert_automatic_drops` / `elaborate_drops` (before validate_nll, so drops exist)
  - `commit_drop_schedule` (in main.rs, after borrow_check)
  - Gate `evaluate` in main.rs (~2496) on `mir_functions`.

### Arena path
`src/arena_to_mir.rs::generate_mir` → per function:
  - MIR construction; drops inserted only for explicit source `drop` statements (line ~997), NOT automatic scope-exit drops.
  - No `nll::validate_nll` call.
  - No `insert_automatic_drops`.
  - Gate `evaluate` in main.rs (~1873) on `mir_functions`.

### Ordering difference
Default: `MIR construction → insert_automatic_drops → NLL validation → borrow_check → (main) commit_drop_schedule → gate → backend`.
Arena: `MIR construction → (gate) → backend`. NLL and automatic drops are absent.

## 3. Answers

### A. MIR compatibility
1. `nll::validate_nll` signature: `fn validate_nll(mir: &MirFunction, semantic: &SemanticArena) -> Vec<String>` (src/nll.rs:1533). It operates on `MirFunction` and `SemanticArena`.
2. Arena produces `MirFunction` (same type, `Vec<MirFunction>` from `generate_mir`). Structurally compatible at the type level.
3. However, arena MIR lacks automatic scope-exit `Drop` instructions. `validate_borrows`'s drop-while-borrowed check only fires on `Instruction::Drop`. With no such drops, it would report no conflicts, so calling it directly would NOT catch the D1-style self-conflict on arena. Type compatibility alone is insufficient.
4. `validate_nll` uses `FactDatabase::build_from_mir(mir)` (from MIR, not canonical tables) plus `semantic` for dangling references/type info. It does NOT depend on canonical borrow/move tables or `MirMoveRecord`. So the canonical tables are not a blocker.

### B. Validation ordering
See section 2. The absence of automatic drops and NLL in arena is the key divergence.

### C. Diagnostic/failure semantics
1. NLL errors are emitted as diagnostics during MIR construction (ast_to_mir calls `emit_diagnostic` per error). main.rs treats MIR/semantic diagnostics as fatal before the gate.
2. On arena, there is no NLL call, so no such diagnostics; a `Unavailable`/internal error cannot "bypass" because it never arises. But conversely, a borrow conflict that should reject is silently absent.
3. NLL failure (default) prevents reaching the gate/backend because diagnostics are fatal.
4. Running NLL on arena MIR as-is would produce diagnostics based on incomplete drop information (no scope-exit drops) → misleading results, not equivalent parity.

### D. Existing test evidence
- `tests/e2_references_nll.rs`: 26/27 pass (one pre-existing projected-move failure, D-2). Covers default-path NLL behavior.
- No arena-specific NLL test exists.
- No test covers arena accepting an invalid borrow.
- D1 closure record: `FIX PARTIALLY VERIFIED` (unused borrow fixed; live-borrow not verified).

## 4. Classification of claims
- MIR type compatibility: PROVEN BY SOURCE.
- Arena lacks automatic drops: PROVEN BY SOURCE (grep: no insert_automatic_drops in arena_to_mir).
- NLL would not catch drop conflicts on arena MIR: INFERRED (from validate_borrows requiring Instruction::Drop).
- No arena NLL tests: PROVEN BY SOURCE (grep tests).

## 5. Proposed technical decision
NEEDS A CANONICAL MIR ADAPTER.

The adapter contract (not implemented here) must, before NLL validation on arena MIR:
1. Insert automatic scope-exit drops equivalent to `insert_automatic_drops` (default path), without changing arena's existing drop_records or provenance.
2. Preserve borrow/move canonical facts and local type information.
3. Not alter drop scheduling, move facts, or gate semantics.
4. Run `nll::validate_nll` on the adapted MIR; propagate errors as fatal diagnostics before the gate.

Without the adapter, a direct call would be a formal-only check that cannot detect drop-while-borrowed conflicts, violating the stated goal of not leaving a shallow call.

## 6. Stop
Diagnostic phase only; no implementation performed.
