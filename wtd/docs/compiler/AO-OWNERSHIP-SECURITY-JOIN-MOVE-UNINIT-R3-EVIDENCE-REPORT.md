# AO-OWNERSHIP-SECURITY — Non-Loop Join Soundness: `Uninitialized → move` at a Branch Join (OGA-DBLFREE-R3)

**Date:** 2026-10-12
**Increment:** AO-OWNERSHIP-SECURITY — one concrete defect, one narrow sound fix, evidence; **STOP after**
**File changed:** `wtd/src/ownership_gate.rs`
**Status:** FIXED — unit-runtime VERIFIED (no LLVM-driven end-to-end run is possible in this environment)

---

## 1. Objective and scope

Close a **fail-open hole in ownership-state propagation across a non-loop control-flow
join** — specifically a `SwitchInt` diamond — where an **invalid** program (a move of
storage that was never initialized on one reaching path) could otherwise be **accepted**
by the ownership obligation responsible for exactly-once-destruction legality
(`OGA-DBLFREE`).

The gate is the **sole verdict authority** over the shipping MIR, independent of the
frontend: `PassContext.ownership_gate_report.verdict` is the only authority, and
unresolved/incomplete evidence must never silently become acceptance. A detector that
reports **`Satisfied`** on a state its own ratified state machine defines as
**illegal** is therefore a soundness defect even before the overall verdict coupling is
considered.

This increment touches **one** detector (`OGA-DBLFREE` move judgment), **one** rule
(the move-source state), and **three** regression tests. No redesign; no broad audit.

---

## 2. The defect (code-level root cause)

`OGA-DBLFREE` is a forward power-set fixpoint over the shipping `MirCfg`. At a merge
(`SwitchInt` join) the abstract state of a place is the **bitwise union** of its state on
every reaching path. The ratification-frozen state machine
(`docs/compiler/decisions/OWNERSHIP_GATE_DBLFREE_CONTRACT_APPROVED_RATIFIED_FROZEN.md`)
defines the consumption transition **only from `Initialized`**:

```
Uninitialized -> initialize -> Initialized -> move -> Consumed -> reinitialize -> Initialized -> drop -> Destroyed
```

Hence `{Uninitialized, Initialized}` at a join is **not a legal move source**. Two of the
three "moved-from" source states were enforced; the third was not:

| source state at the site | `judge_move` (before) | `judge_drop` (reference) |
|---|---|---|
| `Consumed` (whole/partial) | rejected — `OGA_DB_FREE_R2` | rejected — R2 |
| `Destroyed` | rejected — `OGA_DB_FREE_R2` | rejected — R1 |
| **`Uninitialized`** | **accepted (`Ok`) — HOLE** | **rejected — `OGA_DB_FREE_R3`** |

The omission was visible in the doc comment ("`Ok(())` = the value is live") versus the
implementation: a possibly-`Uninitialized` place is not live, yet `judge_move` returned
`Ok`. (Compare `judge_drop`'s R3 at the identical join state, which returns `Err`.)

**Not backstopped by the sibling obligations:**
* `OGA-UAM` scans for **reads** after a move — it does not judge a move's *source* state.
* `OGA-MOVE` judges move **provenance / consumption**, not source-initialization.
* `OGA-DROP` is the **drop scheduling** channel (OGA-DROP-I), independent of moves.

So `OGA-DBLFREE` was the **only** obligation able to catch `Uninitialized -> move`, and it
did not.

---

## 3. Reproduction (evidence BEFORE the fix)

A hand-built shipping function (real `MirFunction` / `BasicBlock` / `Terminator::SwitchInt`
/ `Instruction::Assign` / `MirMoveRecord` structures) shaped as a `SwitchInt` diamond over
two locals whose type is registered `Move` (`need_drop`), so `DblfreeState::for_function`
seeds local 0 `Uninitialized`:

* `b0` — `SwitchInt` → `b1`, `b2`
* `b1` — initialize local 0
* `b2` — **does not** initialize local 0 → the join state is `{UNINIT, INIT}`
* `b3` — **consuming instruction at the join** + the move record:
  * DROP mirror: `Drop(local 0)` → `OGA_DB_FREE_R3`, **Failed**
  * MOVE case: `local 1 = move local 0` → **accepted** (the bug)

Result with the tests added **before** the fix:

```
test ...::dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3 ... ok      (already correct)
test ...::dblfree_move_of_possibly_uninitialized_place_at_join_is_r3 ... FAILED  (DBLFREE was Satisfied)
test result: FAILED. 1 passed; 1 failed; ...
```

The **same join, same state** was rejected as destruction (R3) but accepted as a move —
the asymmetry is the defect.

---

## 4. The fix (narrow, sound)

In `OwnershipGate ... DblfreeState::judge_move` (`wtd/src/ownership_gate.rs`), after the
existing consumed/destroyed (R2) scan, enforce the move **source** state, mirroring
`judge_drop`'s R3:

```rust
// The move SOURCE state must be `Initialized`. A power-set join that
// still carries `DBL_ST_UNINIT` ... is not a legal move source; without this
// the branch-dependent join silently admits a move of uninitialized storage.
// This mirrors the R3 rule of `judge_drop` for the identical join state.
if self.state_of(p).contains(DBL_ST_UNINIT) {
    return Err((
        OGA_DB_FREE_R3,
        format!(
            "move of place {:?} executes on storage the CFG proves was never initialized on this path (never-initialized move, R3)",
            p
        ),
    ));
}
```

* Uses the existing `state_of(p)` derivation (a projection with a tracked state reports
  that state; an untouched projection derives from its root) — no new authority, no new
  datastructure.
* Placed **after** R2 (site precedence R1 > R2 > R3 is preserved).
* **No exemption applies to moves** (unchanged): the whole-local sweep no-op remains a
  drop-only rule.
* The doc comment is corrected to state that `Ok` now means *Initialized on every
  reaching path*.

---

## 5. Verification (evidence AFTER the fix)

All commands run with the environment-only recipe (no repo change):
`SHAHIN_LLVM_PREFIX=<llvmstub>`, `LIB=<dummy_libs>`,
`RUSTFLAGS="-C linker=rust-lld -C link-arg=/INCLUDE:_tls_used -C link-arg=<crt_stub obj files>"`,
toolchain `stable-x86_64-pc-windows-msvc`, `cargo test --lib <filter> -- --nocapture`.

| check | result |
|---|---|
| `dblfree_move_of_possibly_uninitialized_place_at_join_is_r3` | **ok** (was FAILED) |
| `dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3` (mirror control) | **ok** |
| `dblfree_move_after_both_arms_init_is_clean` (no false positive) | **ok** |
| **full** `ownership_gate::tests` | **74 passed; 25 failed** — *identical to the pre-fix baseline* |
| DBLFREE battery (`--lib dblfree`) | 12/12 existing DBLFREE tests **ok** + 3 new **ok** |

The **25** failures are the **pre-existing** borrow/NLL/provenance/canonical-identity set
(e.g. `ac_borrow_*`, `ac_nll_*`, `b1_borrow_*`, `b23_oga07_*`, `contract_12_*`,
`e5_borrow_*`, `e8_oga_07_*`, `invalid_fact_id_*`, `pristine_fixture_*`,
`run_pass_accept_maps_to_success_after_dblfree_closure`). The fix introduced **zero**
regressions:

* The one DBLFREE-named failure (`run_pass_accept_maps_to_success_after_dblfree_closure`)
  was examined by replicating the exact pass path: with the fix applied the report shows
  `OGA-PROV = Failed`, `OGA-BORROW = Failed`, **`OGA-DBLFREE = Satisfied`,
  `dblfree_viol = 0`, `dblfree_gap = 0`**. Since the fix only *adds* DBLFREE-R3
  rejections, it cannot change a fixture whose DBLFREE is `Satisfied` — the failure is the
  same pre-existing borrow/identity defect.
* The full module count is unchanged at 25, so the fix produced **no false positives** on
  any existing real (golden) fixture.

### 5.1 New regression tests (real compiler structures)

In `mod tests` (using the pre-existing `hand_fn` / `hand_input` / `one_move_event`
fixtures and real `MirFunction`/`MirCfg` structures):
* `dblfree_move_of_possibly_uninitialized_place_at_join_is_r3` — **negative** (Reject).
* `dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3` — mirror control (already R3).
* `dblfree_move_after_both_arms_init_is_clean` — **valid control** (both arms initialize).

No safety test was weakened or removed; no unrelated borrow/NLL/canonical-identity test
was modified.

---

## 6. Change scope and file integrity

Normalized diff of `wtd/src/ownership_gate.rs` vs the recovery snapshot resolves to
**exactly the expected hunks**:

| hunk | content |
|---|---|
| 1, 2, 7 | preserved **loop re-entry fix** (`scan_use_after_move_p` visited key `(block, next_stmt, reinit)` + comment + its two tests) |
| 3, 4 | **this increment's fix** (`judge_move` doc + R3 source-state check) |
| 6 | **this increment's 3 regression tests** (+ builder helpers) |
| 5 | pre-existing `new_empty` removal (recovery artifact, unrelated) |
| 8, 9 | trailing blank line only |

Integrity re-verified after all edits:

* valid **UTF-8**, single **BOM**, **CRLF** (repo convention), 343,276 bytes, 6,923 lines;
* **79** lines containing Arabic — all preserved (no mojibake; the earlier cp1252
  corruption stays recovered);
* loop-fix markers present; all temporary probe scaffolding **removed**
  (`zzz_probe*`, `dbg_*`, `TEMPORARY exploratory probe` — 507 lines deleted);
* `--force` is still **not** consulted by either production gate block.

No Git operation was performed (no stage/commit/push/merge/rebase/clean/stash). All work
is uncommitted on `milestone/i9.3`.

---

## 7. Honesty and residual limitations

* **Verification level.** This is **unit-runtime** verification (`cargo test --lib` with
  the stub link recipe). No LLVM 18.1 toolchain is present, so **no** end-to-end
  (compile → gate → codegen) run was performed. Nothing here is claimed as an executed
  end-to-end test.
* **Reachability nuance.** In this hand-built fixture the *overall* verdict is also
  `Reject` via `OGA-DROP` (the fixture's need-drop locals carry no scheduled sweep drops),
  so the fixture **isolates** the DBLFREE verdict rather than demonstrating a full
  end-to-end bypass. The defect itself is exact: the `OGA-DBLFREE` obligation — the only
  detector able to judge a move's source-initialization — reported **`Satisfied`** for a
  state the ratified state machine defines as illegal. With a properly scheduled drop
  channel (so `OGA-DROP` is `Satisfied`) the hole would be the sole and decisive catch.
* **Projection corollary (not fixed here).** The DBLFREE state is intentionally sparse
  (`roots + touched projections`); at a join a projection tracked on one arm but absent on
  another keeps the tracked bits and loses the other arm's root-derived state. That is a
  separate, projection-specific join question and is deliberately **out of scope**
  (the contract leaves projection semantics open — OAD-B-3(d)/B-4). Only the **whole-place**
  ratified state machine is addressed here.

---

## 8. Not done / open (unchanged by this increment)

* **B2** (Path B cross-path `StableMoveId` identity) and **B3** (explicit end-to-end gate
  consumption) remain open.
* The **25 pre-existing** `ownership_gate` failures (borrow / NLL / provenance /
  canonical-identity) remain — **not** accepted as permanent; untouched by this increment
  and identical with/without the fix.
* Integration crates `tests/ownership_provable_move_arena_test.rs` and
  `tests/e10_collection_contracts.rs` still have pre-existing compile errors
  (`shahin::ast::LetStatement`, `ArenaTypeKind::List/Map`) unrelated to the gate; `--lib`
  is unaffected.
