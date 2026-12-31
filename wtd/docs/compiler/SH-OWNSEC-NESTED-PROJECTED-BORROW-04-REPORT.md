# SH-OWNSEC-NESTED-PROJECTED-BORROW-04 — Arena Borrow Enforcement Decision

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 323 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Arena MIR Path: Creation to Acceptance and Codegen

### 2.1 Creation

File: `src/main.rs`, lines 1476-1486.

```rust
let mut arena_to_mir = crate::arena_to_mir::ArenaToMir::new(&sema);
let (arena_mir_functions, arena_mir_errors) = arena_to_mir.generate_mir(&arena, &sema, root);
```

Arena MIR is generated from the Arena AST. It contains `BorrowData` rows with full projection vectors (including nested projections).

### 2.2 Borrow checking on Arena MIR

**None.** `borrow_check::borrow_check` is called only in `src/ast_to_mir.rs` (lines 698, 737), not on arena MIR. `src/main.rs` never calls `borrow_check` on `arena_mir_functions`.

### 2.3 Ownership gate evaluation

File: `src/main.rs`, lines 1892-1935.

```rust
let gate = OwnershipForward::new(input);
let report = gate.evaluate(&mir_functions);
match report.verdict {
    GateVerdict::Accept => {},
    GateVerdict::Reject => { std::process::exit(1); }
    GateVerdict::Unavailable => { std::process::exit(2); }
}
```

The gate evaluates arena MIR. It checks:
- OGA-PROV: canonical provenance (BorrowFact anchoring)
- OGA-UAM: use-after-move
- OGA-MOVE: move semantics
- OGA-BORROW: borrow validity (evidence: facts, identity, provenance)
- OGA-NLL: NLL/liveness
- OGA-DROP: drop correctness
- OGA-DBLFREE: double-free

**None of these perform conflict checking** (writing to a borrowed place). OGA-BORROW checks evidence (facts, provenance, identity), not conflicts.

### 2.4 Codegen

File: `src/main.rs`, lines 1972+.

```rust
let mir_ir = match generate_ir_from_mir(&mir_functions, ...);
```

Arena MIR is used for codegen. No borrow conflict check occurs before codegen. Codegen proceeds after gate Accept.

### 2.5 Post-codegen diagnostics

File: `src/main.rs`, lines 2275+.

```rust
if session.diagnostics.has_errors() {
    // exit(1) unless --force
}
```

ast_to_mir diagnostics (including borrow_check errors) are checked here. But for nested borrows, ast_to_mir produces no borrow row (constant 0), so no borrow_check error is emitted.

## 3. Candidate Borrow Checkers

### 3.1 UnifiedBorrowChecker (borrow_check::borrow_check)

- **Definition:** `src/borrow_check.rs`, line 2515.
- **Call sites:** `src/ast_to_mir.rs:698`, `src/ast_to_mir.rs:737`, tests only.
- **MIR type:** ast_to_mir MIR (not arena MIR).
- **Conflict checking:** Yes (check_place_overwrites, line 1670; uses polonius::borrow_place_conflicts).
- **Affects acceptance:** Yes (errors emitted as diagnostics in ast_to_mir).
- **Called on arena MIR:** No.

### 3.2 Ownership gate (OwnershipForward::evaluate)

- **Definition:** `src/ownership_gate.rs`, line 3593.
- **Call site:** `src/main.rs:1913`.
- **MIR type:** Arena MIR.
- **Conflict checking:** No (checks evidence only).
- **Affects acceptance:** Yes (Reject exits with code 1).
- **Called on arena MIR:** Yes.

### 3.3 No other checker found

Search for `check_place_overwrites`, `borrow_place_conflicts`, `conflict` in src/ found no additional checkers on arena MIR.

## 4. Can a program be accepted without projected-borrow conflict checking?

**Yes.** The evidence:

1. Nested borrow `&a.b.c` produces a BorrowData row in arena MIR with full projection.
2. OGA-BORROW reports `0 authentic borrowed` (evidence gap, not a rejection).
3. The gate verdict is `Accept` (all other obligations pass).
4. Codegen proceeds with the arena MIR.
5. No conflict check occurs at any point on arena MIR.
6. ast_to_mir produces no borrow_check error for nested borrows (constant 0 fallback).
7. Post-codegen diagnostics check passes (no errors).

The `0 authentic borrowed` is a warning/evidence gap, NOT a rejection. The gate does not require borrows to be authentic for Acceptance.

### 4.1 Why the current result is Accept

- OGA-BORROW grades borrow rows against golden BorrowFacts.
- For projected borrows, `fact = None` → evidence gap.
- Evidence gaps do not cause Reject; only false records/promise/identity do.
- All other obligations (UAM, MOVE, NLL, DROP, DBLFREE) pass.
- Verdict: Accept.

### 4.2 Can execution reach codegen after this?

**Yes.** `GateVerdict::Accept` → no exit → codegen proceeds (line 1972).

### 4.3 Are there compensating checks?

**No.** No other checker examines borrow conflicts on arena MIR. The gate checks evidence, not conflicts. The only conflict checker (UnifiedBorrowChecker) runs on ast_to_mir MIR, where nested borrows fall through to constant 0.

## 5. AST-to-MIR Fallback Impact

### 5.1 Consumers of generate_mir_from_program output

The ast_to_mir MIR is assigned to `mir_functions` in a local scope (line 2242+). The outer `mir_functions` (from arena) is used for codegen (line 1972). The ast_to_mir output does NOT replace the arena MIR used for codegen.

However, ast_to_mir diagnostics are added to `session.diagnostics` and checked at line 2275+. If there are errors, the program exits with code 1 (unless `--force`).

### 5.2 Does the constant-zero fallback affect diagnostics?

For nested borrows, ast_to_mir returns constant 0, which is used as an operand. No borrow row is registered. No borrow_check error is emitted. So the fallback does not produce a diagnostic for nested borrows.

For other uses of the fallback (non-borrow contexts), the constant 0 could produce incorrect diagnostics, but this is outside the scope of this investigation.

### 5.3 Does the fallback affect gates or codegen?

**No.** Gates and codegen use arena MIR, not ast_to_mir MIR. The fallback's output does not reach either.

## 6. Test Results

### Nested borrow reproducer

```
shahin --dump-gate-report nested_borrow.sha
```
- Exit code: 0 (compiler)
- OGA-BORROW: 0 authentic borrowed
- Verdict: Accept
- Codegen: proceeds (no exit)

### Single-level borrow (control)

```
shahin --dump-gate-report single_borrow.sha
```
- Exit code: 0 (compiler)
- OGA-BORROW: 1 authentic borrowed
- Verdict: Accept

### Existing tests

```
cargo test --test arena_projected_borrow_boundary
```
- Exit code: 0
- Output: all tests passed

## 7. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| No real borrow-conflict checker on arena MIR | VERIFIED WITHIN TESTED SCOPE (source: no borrow_check call on arena MIR) |
| Ownership gate evaluates evidence only, not conflicts | VERIFIED WITHIN TESTED SCOPE (source: evaluate_borrow checks facts, not conflicts) |
| Program can be accepted without projected-borrow conflict checking | VERIFIED WITHIN TESTED SCOPE (reproducer: Accept with 0 authentic borrows) |
| Codegen proceeds after gate Accept | VERIFIED WITHIN TESTED SCOPE (source: no exit on Accept) |
| No compensating checks exist | VERIFIED WITHIN TESTED SCOPE (source search: no other checker) |
| 0 authentic borrowed is a warning, not a rejection | VERIFIED WITHIN TESTED SCOPE (source: evidence gaps don't cause Reject) |
| ast_to_mir fallback does not affect gates/codegen | VERIFIED WITHIN TESTED SCOPE (source: arena MIR used for both) |
| ast_to_mir fallback produces no diagnostic for nested borrows | VERIFIED WITHIN TESTED SCOPE (source: constant 0, no borrow row) |

## 8. Architectural Decision Required

### OWNERSHIP ENFORCEMENT GAP — NEEDS ARCHITECTURAL APPROVAL

**Gap:** Arena MIR (used for codegen and gate evaluation) has NO real borrow-conflict checker. The only conflict checker (UnifiedBorrowChecker) runs on ast_to_mir MIR, where nested projected borrows fall through to a constant-zero fallback and are never registered as borrows.

**Impact:** A program containing `&a.b.c` followed by a conflicting write to `a.b.c` can be accepted and compiled without any conflict detection. The ownership gate reports an evidence gap (0 authentic borrows) but still Accepts.

**Minimum fix scope (for review, not implementation):**
1. Either run UnifiedBorrowChecker on arena MIR, or
2. Add conflict checking to the ownership gate's borrow evaluation, or
3. Register nested borrows in ast_to_mir (fix the constant-zero fallback) so borrow_check runs on them.

**Risks:** Option 1 requires merging two MIR pipelines. Option 2 requires extending the gate with conflict logic. Option 3 is the smallest change but may not cover all cases.

**Test criteria for any fix:**
- A program with `&a.b.c` followed by `a.b.c = x` must be rejected.
- A program with `&a.b.c` followed by `a.b.d = x` (disjoint sibling) must be accepted.
- Existing tests must continue to pass.

## 9. Limitations and Exclusions

- No production source changes made.
- No Git state mutations.
- Unknown-type projected borrows are a separate track.
- Block 5 double-drop claim not reopened.
- No runtime safety claims made.

## 10. Conclusion

**There is NO reliable borrow-conflict checker on the MIR used for code generation.** The system can accept a program without checking projected-borrow conflicts. This is an ownership enforcement gap requiring architectural approval before any fix.

Investigation closed per contract.
