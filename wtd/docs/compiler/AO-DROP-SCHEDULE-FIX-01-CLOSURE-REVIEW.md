# AO-DROP-SCHEDULE-FIX-01 — Architectural Closure Review (Team 2)

**Status: ORIGINAL DEFECT — FIXED IN TESTED CASE · FULL OWNERSHIP SAFETY — NOT APPROVED · STOP.**

This document answers the closure review requested at
`AO-DROP-SCHEDULE-FIX-01`. It is **evidence-bound**: it verifies the closure
report against the actual source and the recorded results, documents `Drop`
semantics on success and unwind paths, and classifies every result
(`Verified` / `Unresolved` / `Excluded`). It does **not** modify source or
tests, does **not** run LLVM, and does **not** start a new workstream.

---

## 0. Scope, method, and evidence

- **Read-only.** No edits were made anywhere under `src/` (production or
  `#[cfg(test)]`), and no LLVM end-to-end run was attempted.
- **Ground truth.**
  - `docs/compiler/AO-DROP-SCHEDULE-FIX-01-CLOSURE-REPORT.md`
  - `docs/compiler/AO-DROP-SCHEDULE-FIX-CONTRACT-01.md`
  - `docs/compiler/AO-DROP-SCHEDULE-AUDIT-01-EVIDENCE-REPORT.md`
  - Source at `milestone/i9.3`, reviewed directly.
  - A **read-only** re-run of the declared non-LLVM focused suites (to match
    the report's own numbers). Re-running is confirmation, not new
    implementation.
- **Labels.** `Verified` (observed on code/evidence and not contradictable),
  `Unresolved` (neither proven nor refuted by the available evidence),
  `Excluded` (out of this increment's scope). Known exceptions are **not**
  promoted to success.

### Read-only re-confirmation of the declared results

Identical to the closure report (`SHAHIN_NO_MIR_OPT` **unset**, i.e. shipping
optimization ON):

```
move_tracking::tests        ok. 10 passed; 0 failed
drop_elaboration::tests     ok. 25 passed; 0 failed
ownership_gate::tests::path_b  ok. 6 passed; 0 failed
ast_to_mir::tests           ok.  2 passed; 0 failed
ownership_gate::tests       FAILED. 82 passed; 25 failed   (baseline: identical)
cargo check --bin shahin    exit 0
```

---

## 1. Item 1 — Does the closure report match the actual results?

| # | Report claim | Evidence checked | Verdict |
|---|---|---|---|
| S1-a | `move_tracking` `StorageDead` no longer sets `is_moved` | `src/move_tracking.rs:171-184` (arm now only `get_or_create_path`) | **Verified** |
| S1-b | `collect_init_states` `StorageDead` is a no-op | `src/drop_elaboration.rs:653-660` | **Verified** |
| S2 | self-contained per-point dataflow exists | `PointState` (`:74`), `join_*` (`:87/:97`), `entry_state` (`:227`), `transfer_instr` (`:241`), `apply_rvalue_moves` (`:263`), `transfer_block` (`:314`), `compute_point_states` (`:324`), `drop_style_at` (`:197`), `state_at` (`:215`) | **Verified** |
| S2 | `elaborate_function` runs collect → point → elaborate → flag-inits | `:569-584` | **Verified** |
| S2 | `elaborate_drops_in_mir` uses the *point* style | `:728-743` calls `drop_style_at(local, Location{block, statement})` | **Verified** |
| S3 | `Drop` consumes its place | `:253-258` sets `Uninit` after the drop | **Verified** |
| tests | FIX-1/FIX-2/FIX-2-control/FIX-3/FIX-5/5b/5c + Open-disposition exist | `drop_elaboration::tests` has exactly 25 `#[test]`; fixtures at `:1402, :1434, :1477, :1506, :1562, :1605, :1646` | **Verified** |
| tests | two defect-pinning tests flipped | move-tracking tests; `ownership_gate.rs:7365` renamed to `…_materializes_and_drop_schedule_repaired` | **Verified** |
| tests | focused suite numbers | re-run above | **Verified** |
| tests | full gate `82/25` == baseline | re-run above | **Verified** |
| drop | before `drop_records == []`; after exactly one record | report §4a; gate test `:7399-7407` asserts a fact-anchored record count ≥ 1 | **Verified** (as recorded) |
| gate | audit subject: `OGA-DROP Satisfied`, `OGA-DBLFREE Satisfied`, verdict `Accept` | `path_b_struct_bind_transfer_…` asserts `OGA-DROP`/`OGA-UAM`/`OGA-MOVE` Satisfied and `Accept` | **Verified** |

### Findings (not all are success)

- **F1 — documentation inconsistency about the audit subject's shape.**
  Report §3 labels FIX-2 as *"(audit subject)"* with shape *"body
  `StorageDead` + cleanup `Drop`"*, and `ownership_gate.rs:7374-7377` states the
  actual `Drop(ش2)` *"lands on the dedicated cleanup block"*. But the report's
  **own** §4 measured MIR shows the surviving drop **inside the body block**,
  immediately before `StorageDead(1)`:
  `… [3] Assign(local1, Move(local0)), [4] Drop(local1), [5] StorageDead(1),
  [6] StorageDead(0); Goto(1)` and `block 1: [StorageDead(1), StorageDead(0)]
  Return`. §4's shape is **FIX-1/FIX-3** (body-block `Drop` preceding
  `StorageDead`), **not** FIX-2 (body `StorageDead`, cleanup `Drop`). These
  cannot both describe the same measured function. This is a **documentation**
  inconsistency; the logic (S1+S2) and the gate outcome are unaffected. It is
  reported here rather than fixed (review only).
- **F2 — "post-elaboration == post-optimization" is an observation, not an
  invariant.** For the audit subject the report shows the optimizer changing
  nothing, so record/MIR consistency is trivial for *that* function. The
  report is careful to say so. The general `optimize_mir` record-location
  desync remains **Unresolved** and is explicitly out of scope.
- **F3 — `Conditional` "still has no runtime guard" is correct at the MIR
  level**, but §7 understates the surrounding reality. Codegen *does* emit a
  null check for owned values (`src/mir_to_ir.rs:2864-2942`, and the field
  branch `:2703-2717`), and stores `null` after freeing (`:2948`, `:2723`). The
  real caveat is that entry **zero-initialization is gated on
  `MirFunction.typed_locals_count > 0`** (`:2461-2479`), which is set only by
  the Arena carrier (`arena_to_mir.rs:916`). The carrier used for the
  drop-schedule evidence (`generate_mir_from_program`) leaves
  `typed_locals_count == 0`. This is developed in §3.

---

## 2. Item 2 — `Drop` semantics on success and on unwind

### 2.1 What `build_cfg` includes

`MirFunction::build_cfg` (`src/mir.rs:781-859`) adds **both** successors for:
`Goto`, `SwitchInt`, `Call { target, unwind }` (`:796-799`), `Throw`
(`:809-817`), `Yield { resume, drop }` (`:821-825`), `InlineAsm { target,
unwind }`, `CoroutineDrop`, `DropAndContinue`, `Break`, `Continue`. So the CFG
the dataflow walks **does** contain unwind/cleanup edges; `Throw`'s cleanup
block, and not a direct catch edge, is used deliberately (`:813-816`).

### 2.2 How the transfer treats them

`transfer_block` (`:314-320`) only iterates `block.instructions`;
**terminators have no state effect.** Both normal and unwind successors of a
terminator receive the *same* out-state. Consequences:

- On an **unwind edge**, the state is modeled as *identical to the normal
  return path*. The standard hazard (a call that moved/initialized some of its
  arguments before panicking) is **not** modeled.
- Terminator operand moves are **not tracked at all** (e.g. `Call { func, args
  }`/`TailCall` args / `Yield.value` / `InlineAsm` `In/InOut` operands with
  `Operand::Move`). This is pre-existing (the old `collect_init_states` walked
  instructions only, same gap), not a regression.

### 2.3 Success path (whole local)

For a straight-line body→cleanup path, S3 is correct and desired: the first
surviving `Drop` turns the local `Uninit`, so an identical later scheduled
`Drop` is `Dead` and pruned, yielding exactly once. This matches FIX-1,
FIX-2-control, FIX-3, and the audit subject.

### 2.3 Classification (item 2)

- Whole-local **success** path: **Verified** (construction + FIX-1/FIX-3 + audit
  subject).
- **Unwind/cleanup semantics: Unresolved.** `drop_elaboration::tests` uses only
  `Goto`/`SwitchInt`/`Return` — there is **no** `Call`/`Throw`/`Yield`/unwind
  test, and terminator effects are unmodeled. The report does not claim unwind
  soundness.
- Note on direction: where the point is *unknown*, `drop_style_at` falls back to
  `drop_style`, and `None` → `Static` (`:181-186`): the failure mode is
  "possibly keep an unneeded drop", **never** "prune a needed one". That is
  fail-safe against **leaks**, but not by itself a proof against **double-free**
  (see §3).

---

## 3. Item 3 — Can `Conditional` drop an uninitialized value?

This is the blocking question. It splits into three verifiable pieces.

### 3.1 Mechanism — is there a guard? (Verified: NO)

- `get_or_create_drop_flag` (`:410`) and `get_or_create_field_drop_flag`
  (`:427`) populate `drop_flags` / `field_drop_flags`, and they have **zero
  callers** anywhere in `src/` (confirmed by grep: only the definitions match).
- Therefore `drop_flags` / `field_drop_flags` stay empty; `insert_drop_flag_inits`
  (`:849-872`) iterates them and emits nothing.
- The `Conditional` arm of `elaborate_drops_in_mir` (`:753-769`) takes the
  `else` and pushes the `Drop` **unchanged**. So `DropStyle::Conditional`
  **is** an unconditional `Instruction::Drop` at the MIR level.

This is **pre-existing**, not introduced by the repair: `drop_style` (`:170-188`)
already maps `Some(MaybeInit) → Conditional`, and `None → Static` (keep). The
repair only changed *which* state is consulted (the point rather than a global
snapshot); it did not add or remove a guard.

### 2/3 — Is the unguarded case *reachable* in produced MIR?

The MIR shape needed is a join where a whole local is `Init` on one edge and
`Uninit` on another, with a scheduled `Drop` after the join (`Conditional`).
The gate already witnesses this shape by hand —
`build_branch_init_join_fn` (`ownership_gate.rs:5942`) and
`dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3` (`:6047`) — and
proves the gate classifies it as **`DBLFREE-R3`**. That is:

> **Verified (gate):** *if* such a `Drop` exists, the gate flags it.

But what is **not** established by any artifact in the corpus is that the
**producer** (`ast_to_mir` via `generate_mir_from_program`) actually emits such
a point. Reading the producer, the ingredients are all present:

- The parser accepts an **annotated declaration without initializer**,
  `متغير ش: نص` (`parser.rs:665-717`): `value = None` when `var_type.is_some()`
  (`:712-713`).
- `ast_to_mir` emits `StorageLive` for the local and an `Assign` **only** if
  `var.value` is present (`ast_to_mir.rs:2037-2046`).
- One branch assigning and the other not yields `MaybeInit` at the join
  (`elaborate`-level fixture FIX-5 pins exactly this).
- Scope exit / `drop_all_active_locals` emits a `Drop` for needs-drop locals
  (`ast_to_mir.rs:1861-1890`, `:6623-6656`).
- Codegen drop = null check (`mir_to_ir.rs:2910-2942`, `:2703-2717`), then
  `store null` so a duplicate is a no-op (`:2948`, `:2723`).
- **However**, for that carrier the entry zero-init loop does **not** run:
  it is gated on `mir.typed_locals_count > 0` (`:2461-2479`), set only by
  `ArenaToMir` (`arena_to_mir.rs:916`). The AST carrier leaves it at 0, so a
  never-written owned alloca holds **indeterminate stack contents**, and the
  null check is against garbage.

So the exact blocking question resolves to three behavioral unknowns, all
presently **Unresolved**:

1. **Reachability.** Does the shipping pipeline ever schedule a `Drop` at a
   `MaybeInit` whole-local point? No test/artifact demonstrates it; no test
   refutes it. (Requires a probe or end-to-end — both out of this review's
   scope.)
2. **Carrier.** Which carrier feeds shipping codegen is not resolved here
   (`main.rs` contains both an Arena MIR path at `:1431-1473` and
   `generate_mir_from_program` at `:2115`). If the AST carrier is used, entry
   zero-init is absent; if the Arena carrier is used, it is present.
3. **Guard sufficiency.** The report's `drop_style` comment (`:182-184`,
   *"dropping an already-dropped value with our null check is a no-op"*) is
   only sound when the slot is null/valid. It is **not** proven for a treated
   alloca on the AST carrier.

> **Blocking answer:** `Conditional` *can* mean "execute `Drop` on a path where
> the local was never assigned." The mechanism is Verified (no flag guard). The
> **reachability and guard sufficiency are Unresolved**. This is a
> cross-cutting, pre-existing representation/codegen gap, **not** created by
> the S1/S2/S3 repair (pre-fix `drop_style` also kept the value: `MaybeInit →
> Conditional`, `None → Static`).

**Positive (fail-closed) note.** Independently of the schedule, the unchanged
gate's `OGA-DBLFREE` is an accepted authority and flags this shape (R3 ⇒
`Failed` ⇒ not `Accept`). So the **acceptance policy remains fail-closed**. This
is *not* a proof of schedule soundness, and it depends on the gate seeing the
truthful `drop_records`/`move_records` (the desync follow-up).

---

## 3b. `Drop → Uninit` transition: correct on which paths?

| Situation | Fix result | Assessment |
|---|---|---|
| Straight-line body→cleanup, whole local | first `Drop` ⇒ `Uninit`; duplicate ⇒ `Dead` (pruned) | **Verified** (FIX-1/FIX-3) |
| Join, `Init` on all preds | `Static` (kept once for the body) | **Verified** (FIX-2-control/FIX-5b) |
| Join, `Uninit` on all preds | `Dead` (pruned) | **Verified** (FIX-3) |
| Join, mixed ⇒ `MaybeInit` | `Conditional` = unguarded `Drop` | **Unresolved** (§3) |
| Unwind / cleanup via `Call`/`Throw`/`Yield` | not exercised; terminator has no effect | **Unresolved** |
| Moves inside terminators (`Call` args, etc.) | not tracked | **Unresolved** (pre-existing) |

---

## 4. Item 4 — Master classification

### Verified
- S1 (`StorageDead` no longer a move) in both `move_tracking.rs` and
  `drop_elaboration.rs`.
- S2 (per-point, CFG-driven, whole-local) present and authoritative for
  pruning; `drop_style_at` uses the drop point; unknown point falls back
  conservatively.
- S3 (`Drop` consumes; body/cleanup duplicate collapses to one).
- Regression fixtures FIX-1…FIX-5c + Open-disposition; the two flipped pins.
- Focused suites and `cargo check --bin shahin` exactly as reported.
- Before: 0 drops / `[]` records → after: 1 drop at `(0,4)` and one record (as
  recorded, corroborated by the gate test asserting a fact-anchored move
  record and `OGA-DROP Satisfied`).
- Audit subject verdict `Accept` (was `Reject`), with `OGA-DROP Satisfied.
- Fact: `Conditional` retains an unguarded `Drop` in MIR (pre-existing).

### Unresolved (blocking for "full ownership safety")
- **B1 — `Conditional` with no MIR guard, plus unproven reachability and
  carrier-dependent null-check sufficiency** (§3). This is the safety question
  that must be resolved before ownership safety is approved.
- **B2 — partial move (`Open`) is not per-point**; the fix explicitly does not
  claim partial-move soundness (§6 of the report is accurate). Whole-local is
  the only per-point claim.
- **B3 — unwind/cleanup semantics not tested and not modeled** by the transfer
  beyond the CFG join (§2).
- **B4 — terminator operand moves not tracked** (pre-existing).
- **B5 — 25 pre-existing `ownership_gate::tests` failures** (unchanged;
  unrelated). Reported for completeness, not counted as success.
- **F1** — the §3/§4 / `ownership_gate.rs:7374` inconsistency about the audit
  subject's shape.

### Excluded (not this increment)
- Specification/acceptance changes; gate weakening or acceptance-policy change.
- Borrow table, closure capture, loops.
- `optimize_mir` move-record/stale-location desync (standalone follow-up).
- LLVM end-to-end binary run (impossible here, not attempted).
- Any source/test change by this review.

---

## 5. Axis verdicts

| Axis | Verdict |
|---|---|
| Original defect (`StorageDead` mis-treated as a move; needed `Drop` pruned) | **Fixed in the tested case — Verified** |
| Whole-local per-point correctness on straight-line / `Init`-all / `Uninit`-all joins | **Verified by the declared tests** |
| `Conditional` (= unguarded drop may execute on an uninitialized path) | **Unresolved — blocks ownership-safety approval** |
| Partial move (`Open`) per-point soundness | **Unresolved — explicitly deferred, matches the report** |
| Unwind / terminator semantics | **Unresolved — untested, unmodeled** |
| Gate acceptance outcome on the audit subject | **Verified (`Accept`)** |
| Full ownership safety | **NOT APPROVED** |

**Minimal evidence that would move B1 to `Verified`** (for the architecture
owner to decide; this review does **not** authorize it):
(i) a test/probe proving no `Drop` is produced at a `MaybeInit` point, **or**
(ii) an actual MIR drop-flag guard for `Conditional`, **or**
(iii) proof that the shipping carrier zero-initializes owned slots so the
null check suffices — noting the AST carrier does **not**.
Similarly for unwind: a `Call`/`Throw` fixture with a cleanup `Drop`.

---

## 5. Compliance statement

- This review modified **no** source and **no** tests.
- No LLVM / end-to-end binary run; no `git` staging, commit, push, merge,
  rebase, reset, clean, or stash.
- No new implementation track was opened. The existing SUCCESS boundaries are
  otherwise unaffected except `Drop Schedule`, which is **repaired in the
  tested case** and pending this closure review's `B1` resolution.

## 6. Next step

**STOP.** Await the architecture owner's decision on B1/B2/B3/B4. Do not begin
any next track without explicit authorization.
