# SH-OWNSEC-NLL-ARENA-05 — NLL Detection Boundary and Validation Strategy (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. NLL rejection mechanisms in validate_nll (src/nll.rs)

`validate_nll(mir, semantic)` → builds `FactDatabase::build_from_mir(mir)` → `validate_nll_with_db(mir, db, semantic)`:
1. **Polonius** (`PoloniusEngine::new(db).analyze(mir)`) — dataflow borrow analysis; produces errors from facts.
2. **Basic NLL analyzer checks** (mutable borrow conflicts).
3. `validate_borrows(mir)` — drop-while-borrowed check (E40001): fires when a `Drop(local)` occurs while a borrow of that local is still alive per `borrow_end`.
4. `validate_nll_for_ownership(mir)` — mutation-while-borrowed check (uses NLL borrow_end).
5. `validate_moves(mir)` — move validity.
6. `validate_dangling_references(mir, semantic)`.

## 3. Challenge to the liveness inference (classification: INFERRED, bounded)

Claim: "keeping the base live until the borrow's last use makes validate_borrows unable to detect any drop-during-borrow conflict."

- For a **used** borrow: the borrow instruction uses the base, so the base is in the live set at the borrow point. Liveness propagates the base's liveness through the borrow's lifetime (because the borrow is a use of the base). Consequently `insert_automatic_drops` places the base's `Drop` after the borrow's last use, so `Drop` location > `borrow_end` → `validate_borrows` does not fire. (INFERRED from liveness + insert_automatic_drops logic; not proven by a dedicated test.)
- For an **unused** borrow: D1 fixed the self-conflict by setting `borrow_end = borrow.location`. So no fire.
- Therefore `validate_borrows` (E40001) is effectively non-firing for both used and unused borrows after D1. The claim is INFERRED and likely holds for the current liveness model, but its boundary is: it assumes the borrow instruction is counted as a use of the base in liveness (true in `collect_rvalue_uses` for `Rvalue::Borrow`), and that no explicit `Drop` precedes the borrow. Explicit drops or control-flow branches could differ (not verified).
- `validate_nll_for_ownership` (mutation-while-borrowed) and Polonius are separate mechanisms that may still fire for mutation conflicts; they were not shown to be dead by this analysis.

## 4. Default vs Arena data flow comparison

| Aspect | Default | Arena |
|---|---|---|
| MIR type | `MirFunction` | `MirFunction` (same) |
| Automatic drops | inserted (`insert_automatic_drops`) | NOT inserted (only explicit drops) |
| `nll::validate_nll` | called in ast_to_mir (per func) | now called on clone with adapter |
| borrow facts | canonical tables in sema | sema (SemanticArena) |
| Polonius inputs | FactDatabase::build_from_mir | same builder |
| Drop placement | scope-exit drops at last use | explicit drops only |

First divergence point: automatic-drop insertion (default has it; arena doesn't). The adapter now inserts drops on a clone for NLL validation only.

## 5. Recommendation

**FIX NLL/LIVENESS CONTRACT** is not warranted: the liveness model is internally consistent (borrow keeps base live), and `validate_borrows` firing for used borrows would be unsound (it would reject valid code where the base is dropped after the borrow ends).

The real gap is that `validate_borrows` (E40001) only ever fired for the unused-borrow self-conflict, which D1 fixed. Thus this check is now largely vestigial for borrow-conflict detection; meaningful borrow-conflict detection relies on `validate_nll_for_ownership` and Polonius.

**Recommended next step: DEFINE AN EXPLICIT UNSUPPORTED/UNAVAILABLE BOUNDARY** — document that arena NLL validation (via the adapter) runs Polonius + `validate_nll_for_ownership` + `validate_moves` + dangling checks, and that `validate_borrows` (E40001) is not a reliable borrow-conflict oracle for live borrows. Acceptance should be based on Polonius/mutation checks, not on E40001. No implementation in this phase.

## 6. Unverified claims remaining
- Whether Polonius catches a real borrow conflict on arena MIR (no source-level reproducer found).
- Whether `insert_automatic_drops` on the clone is semantically valid for all arena MIR shapes (inferred, not tested).
- Whether the adapter's inserted drops match default's placement closely enough for equivalent diagnostics (unverified).
