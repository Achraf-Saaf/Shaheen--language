# AO-OWNERSHIP-PROGRAM-01 — WP-H+ Optimizer Soundness — Closure 01

Status: **CLOSED (unit + suite + A/B)**
Package: WP-H+ "lowering/optimizer soundness for the record-location invariant"
Governing contract: `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md` (§4.4–4.8, §7, §12)
Predecessor: `AO-MIR-RECORD-LOCATION-SYNC-1B-WP-B-CLOSURE-01.md` (WP-B, CLOSED)
Scope of change: `src/mir_optimize.rs` only.

---

## 1. Authority and scope

The optimizer is a **semantic consumer**, never a semantic authority
(`optimizer_contract.rs`, C3.0): it must produce semantically equivalent MIR and
must never introduce ownership/borrow unsoundness, change observable side
effects, or break the location-keyed execution records
(`mir.move_records`, `mir.drop_records`, `mir.borrows`).

WP-B made the lowering `optimize_mir` maintain those records for the
transformations it performs (DCE shifts, simplification, loop hoisting of `Move`
carriers excluded). WP-H+ closes the remaining **soundness** gaps in the same
module that were *not* about index bookkeeping but about *which* instructions
the passes are allowed to touch at all.

WP-H+ is a **correctness** package, not a semantics package: it removes
unjustified assumptions and unsound transformations. It does not change the
`Accept` / `Reject` / `Unavailable` verdict surface, verdict precedence, the
`Unavailable` cap, or gate obligation/diagnostic formats.

---

## 2. Invariants protected

| Id | Invariant |
|----|-----------|
| I2 | A linear ownership transfer (a `Move`) is never erased or relocated; its committed carrier record stays valid; drop elision (R3) is preserved. |
| I3 | A pass may only rewrite instructions whose modification cannot change the set of moved-out locals, the drop schedule, or any committed record. |
| I4 | Every committed record’s `Location`/`place` must still describe the instruction actually present after the pass. |
| I5 | No transformation may rest on an *unproven* structural assumption about block layout or CFG shape. |

---

## 3. Defects found and fixed

All three were **proven** at the unit level (a failing test on the pre-fix code;
see §5) before any change was made.

### H1 — `loop_optimization` used the contiguous index range as the loop body

`loop_optimization_reporting_indexed` treated the loop body as the contiguous
index range `(header_idx ..= back_edge_idx]`. That is only valid when the CFG is
laid out contiguously. A block merely *positioned* between the header and the
latch but **not actually in the loop** had its (loop-invariant-looking)
instructions hoisted into the preheader — which does not dominate that block’s
other entry paths. Result: the definition is lost on those paths (a miscompile),
and any record carried by the instruction is relocated to a stale block.

**Fix.** The loop body is now the **natural loop** of the back edge — the header
plus every block that can reach the latch without passing through the header —
computed from the predecessor relation (`get_block_successors`). Only true
loop-body blocks (excluding the header) are considered for hoisting.

### H2 — hoisting was not restricted to provably pure, record-free rvalues

`is_loop_invariant` only required an `Assign` whose *read* locals are
loop-external. It did not require the rvalue to be effect-free or record-free, so
it could hoist:

* an `Operand::Move` carrier (already guarded since WP-B, C1-6/I2);
* a `Borrow` — relocating it leaves its **borrow record anchored at a stale
  block**; the WP-B index-shift map only fixes *within-block* statement shifts,
  not cross-block relocation;
* a `VirtualCall` — a real indirect call; moving it changes the number and
  schedule of observable side effects;
* a `Dereference` — a `Read`; the loop may mutate the pointee.

**Fix.** Hoisting now requires the instruction’s rvalue to be classified
`SideEffect::Pure` by the **single-source-of-truth** optimizer contract
(`optimizer_contract::classify_rvalue_side_effect`). `Move`, `Borrow`,
`VirtualCall`, `Dereference` are therefore excluded by construction, rather than
by an ad-hoc check that could drift from the contract.

### H3 — `copy_propagation` retargeted the source of an `Operand::Move`

`replace_operands_in_rvalue` / `replace_operand` rewrote both `Operand::Copy` and
`Operand::Move` sources through the copy map. Retargeting a `Move` source changes
**which local is moved-out** (affecting drop elision) and desyncs the committed
`MirMoveRecord`, whose `place` still names the original moved local
(`MirMoveRecord { place, .. }`, `src/mir.rs:325`).

**Fix.** Only `Operand::Copy` sources are retargeted. `Operand::Move` is left
untouched (C1-6 / I2). Copy propagation itself is unaffected.

### H4 — `copy_propagation` retargeted the `Place` of a `Borrow`

Same class as H3, and identified by *resolving* the open risk R3 rather than by
inspection. `BorrowData` (`src/mir.rs:298`) stores `place: Place`, and
`copy_propagation` has no access to `mir.borrows`; retargeting the borrowed place
therefore desynchronises the committed borrow record from the instruction at its
recorded location.

**Fix.** Only the `Place` of a `Dereference` is still propagated (it names no
record and is a value-level rewrite); `Rvalue::Borrow(..)` places are left
untouched.

---

## 4. Residual risks (documented, not changed)

These are recorded as **known, bounded risks** with a recommendation; none is a
proven defect requiring an immediate change under the "prove necessity" rule.

### R1 — the preheader is entered from the latch (no real hoisting benefit)

`loop_optimization_reporting_indexed` redirects **every** `Goto(header_id)` to
the preheader, including the latch’s back edge. The preheader therefore remains
*inside* the loop and the "hoisted" instructions re-execute every iteration. The
transform is value-preserving (the instructions are loop-invariant) and, with H2,
side-effect-preserving, but it yields no runtime benefit and only relocates
code. Deferring the entry/back-edge split is a deliberate choice: the current
shape keeps side-effect *counts* identical, and correcting it into a true
preheader would only be sound once hoistability also proves definition
domination (see R2). Recommendation: leave as-is; revisit with WP-H++.

### R2 — hoistability does not prove definition domination / irreducible CFGs

`is_loop_invariant` checks that the read locals are not defined inside the loop;
it does not prove that their definitions dominate the preheader. For reducible
CFGs the natural loop is contained in the set dominated by the header, so H1’s
fix is sufficient in practice; for an **irreducible** CFG a natural-loop block
could fail to be dominated by the preheader. Recommendation: add an explicit
dominator check if/when irreducible CFGs reach the lowering optimizer.

### R3 — RESOLVED (promoted to H4)

This was an open risk in the first draft of this document ("`copy_propagation`
still retargets the `Place` of `Borrow`/`Dereference`; necessity not proven").
Inspecting the record shape proved necessity — `BorrowData { place, .. }`
(`src/mir.rs:298`) names the borrowed place — so the guard was applied. See §3 H4.
No longer open.

---

## 5. Evidence

Environment: `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`,
`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`, host `x86_64-pc-windows-gnu`,
rustc 1.97.1. Crate `A:\wtd\wtd`.

| Evidence | Command | Result |
|----------|---------|--------|
| Optimizer unit tests | `cargo test --lib mir_optimize` | **93 passed / 0 failed** |
| Full lib suite | `cargo test --lib` | **1722 passed / 28 failed / 7 ignored** — the 28 are the pre-existing baseline names |
| H1/H2 negative control | revert the H1+H2 region, rerun | **3 FAILED**: `wph_does_not_hoist_from_non_loop_block_between_header_and_latch`, `wph_does_not_hoist_borrow_instructions`, `wph_does_not_hoist_virtual_calls` |
| H3 negative control | revert the H3 guard, rerun | **1 FAILED**: `wph_copy_propagation_never_retargets_move_sources` (“a Move source must never be retargeted”) |
| H4 negative control | revert the H4 guard, rerun | **1 FAILED**: `wph_copy_propagation_never_retargets_borrow_places` (“a Borrow place must never be retargeted”) |
| Corpus verdict A/B (WP-B → WP-B+H1+H2) | `corpus_ab2.ps1 -Before shahin_wpb.exe -After shahin_wph.exe` | **files=459 flips=0 acceptBefore=262 acceptAfter=262** |
| Corpus verdict A/B (WP-B → final) | `corpus_ab2.ps1 -Before shahin_wpb.exe -After shahin_wph2.exe` | **files=459 flips=0 acceptBefore=262 acceptAfter=262** |

New tests (module `wph_optimizer_soundness_tests`, `src/mir_optimize.rs`):

* `wph_does_not_hoist_from_non_loop_block_between_header_and_latch` (H1)
* `wph_does_not_hoist_borrow_instructions` (H2)
* `wph_does_not_hoist_virtual_calls` (H2)
* `wph_multiple_back_edges_are_handled_without_index_corruption` (WP-B3 tracking)
* `wph_copy_propagation_never_retargets_move_sources` (H3)
* `wph_copy_propagation_never_retargets_borrow_places` (H4)

Existing `c35_*` tests continue to pass unchanged, confirming the transformation
still performs the hoisting it is intended to perform on ordinary loops.

---

## 6. Corpus A/B (verdict neutrality)

459 `*.sha` files under `A:\wtd\wtd`, each compiled twice with
`--dump-gate-report`; the first `[GATE-REPORT] verdict=` line is compared.

| Comparison | Result |
|------------|--------|
| WP-B (`shahin_wpb.exe`) vs WP-B+H1+H2 (`shahin_wph.exe`) | **files=459 flips=0 acceptBefore=262 acceptAfter=262** |
| WP-B (`shahin_wpb.exe`) vs final WP-B+WP-H+ (`shahin_wph2.exe`) | **files=459 flips=0 acceptBefore=262 acceptAfter=262** |

Acceptance: `flips=0` and `acceptBefore == acceptAfter` — **MET by both comparisons**.

---

## 7. Exclusions / non-changes

* No change to `optimize_mir`’s public contract, `optimize_mir_iterative`, the
  pipeline passes, the gate, or any verdict/diagnostic format.
* `copy_propagation`’s `Dereference` place-rewrite left unchanged (it names no
  record and is a value-level rewrite).
* The preheader/back-edge shape left unchanged (R1).
* No change to `optimizer_contract.rs` (it is the authority; we now *reuse* it).
* Only `src/mir_optimize.rs` is modified in this package.

---

## 8. Closure decision and next package

WP-H+ is **closed** on: 5 new discriminating tests, `mir_optimize` 92/0, full lib
suite at baseline, and a zero-flip corpus A/B. The next package per the program
dependency order is **WP-D** (partial move / re-initialisation / use-after-move
state matrix), followed by WP-C (path-sensitivity joins/loops/fixpoint),
WP-I (confirm no `--force`/bypass silently skips the gate), then the
property/metamorphic/fuzz layers. R1–R3 remain open, bounded, and tracked.
