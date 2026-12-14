# OGA-P1-B — IMPLEMENTATION + LIVE EVIDENCE REPORT (R2)

**Authority precedent:** OGA-P1-B AMENDED CONTRACT (APPROVED WITH AMENDMENTS).
**WP state:** P1-B Infrastructure / R2 — STARTED → COMPLETE → **CLOSED / VERIFIED 🔒**.
**Closure ruling:** lead, 2026-09-23 — Closure Review PASS against the amended
contract; R2.1 (CFG/worklist/fixpoint + transfer_terminator per program point),
R2.2 (projection-aware PlaceState, `{s=Init, a=Moved, b=Init}`), R2.3
(per-Place BorrowNode, no field collapse), finite monotone lattices + termination
evidence, detector-neutral `dataflow.rs`, bounded `mir.rs` delta, no
NLL/DROP/DBLFREE leaks, live batteries consistent. Historical commit-gap noted as
an evidence-type limitation only, NOT a defect; no Correction WP basis.
**Next action per contract §3/§6:** STOP → Team 1 Closure Review. **NO automatic
transition to P1-C, NO detector `evaluate_borrow`, NO AST lowering, NO
ownership_gate changes.**

---

## 1. Scope discipline (frozen items — untouched)

| Frozen item (contract §4) | Status |
|---|---|
| `ast_to_mir.rs` | untouched |
| `arena_to_mir.rs` | untouched |
| baseline ownership tests (`ownership_type_safety.rs`, `ownership_edge_cases.rs`) | untouched (32/32 green) |
| `ownership_gate.rs` | untouched (49 lib gate tests green) — no verdict logic added |
| no NLL / DROP / DBLFREE decisions | represented as states only, never decided |
| no second authority / oracle | none introduced |
| no `--force` / pipeline / commit | none performed |

Files changed: `src/dataflow.rs` (rebuilt) and `src/mir.rs` (generic
`DataflowAnalysis::transfer_terminator` hook + solver wiring). Nothing else.

## 2. Closure gate (contract §3) — verified live on this host

| Gate item | Status | Evidence |
|---|---|---|
| R2.1 Generic CFG Dataflow | ✅ | diamond join fixpoint + stability test |
| R2.2 Projection-aware PlaceState | ✅ | per-Place tree, deep per-projection join, whole-vs-projection move |
| R2.3 Projection-aware BorrowState | ✅ | per-Place tree, no per-root collapse, 4 transition tests |
| Fixpoint termination | ✅ | bounded lattice height + back-edge loop test reaches stable fixpoint |
| No detector semantics | ✅ | no verdict/rejection type exists in `dataflow.rs` (AMEND-D) |
| No Gate verdict changes | ✅ | `ownership_gate` untouched; 49 lib gate tests pass |
| 32 Ownership tests = 32/32 | ✅ | `--test ownership_type_safety` 32/32, `--test ownership_edge_cases` 32/32 |
| Baseline untouched | ✅ | frozen files byte-identical (see §1) |

Environment anchors (live this host):
```
cargo check --offline                          = EXIT 0  (legal verification tool)
cargo test --lib                       dataflow  = 10/10  pass
cargo test --lib                       ownership_gate = 49/49  pass
cargo test --test ownership_type_safety          = 32/32  pass
cargo test --test ownership_edge_cases           = 32/32  pass
```

## 3. R2.1 — Generic CFG forward dataflow (`mir.rs` + driving example)

`DataflowAnalysis` (trait) + `DataflowSolver` (worklist) in `src/mir.rs` are
fully generic: `State: Clone + PartialEq`, `init`, `transfer`, and now a
`transfer_terminator` hook (default no-op) so block terminators are also
program points. The engine itself contains **no Ownership knowledge**.

Architecture (AMEND-D):
```
SemanticArena → ArenaToMir → MIR → Generic Dataflow Infrastructure → (future detectors)
                                                                ↳ NO verdicts here
```

Evidence tests:
- `test_cfg_diamond_join_fixpoint` — A → {B, C} → D; B moves root, C copies it;
  D's IN joins to `PartiallyMoved`. Confirms transfer per program point + join.
- `test_cfg_diamond_fixpoint_is_stable` — second solve from scratch equals the
  first: deterministic join → stable fixed point.
- `test_worklist_terminates_on_loop` — back-edge + self-loop CFG; solver
  terminates and reaches the same fixpoint on re-run (lattice-height bound).

## 4. R2.2 — Projection-aware PlaceState (`src/dataflow.rs`)

`PlaceNode` is a projection tree keyed by canonical Place = (root local +
projection path). Each node keeps its **default/inherited** state plus
materialized child overrides; empty-projection queries return a derived
**aggregate**. `join` is a deep per-projection lattice join — no collapse.

Contract examples, directly asserted:
```text
s         = Init          s.field_a = Moved      s.field_b = Init    (simultaneously)
```
Tests:
- `test_partial_move_preserved_simultaneously` — the exact contract invariant.
- `test_whole_place_move_is_whole` — Init --Operand::Move--> Moved for a whole
  Place (subtree fully Moved, no residual Init).
- `test_projection_set_adds_to_inherited` — moving `s.field` does NOT become a
  whole-root move: root stays `PartiallyMoved`, sibling stays `Init`; a later
  whole overwrite resets the subtree.
- `test_projection_join_keeps_per_field_state` — joining two partial trees keeps
  each field's own joined state (deep join, not flat collapse).

## 5. R2.3 — Projection-aware BorrowState (`src/dataflow.rs`)

`BorrowNode` is the mirror-image projection tree. Per AMEND-B the canonical
identity is the Place, so `s.field_a → Shared` and `s.field_b → Mutable` coexist
without any single-state collapse of `s`.

Transition tests (independent, map-level and MIR-level):
- `test_borrow_transitions_no_gate_channel` —
  `NotBorrowed→Shared`, `NotBorrowed→Mutable`, `Shared→Expired`,
  `Mutable→Expired`. The result type is `BorrowStateMap` only — there is no
  Gate verdict/rejection member to produce, so **no Gate rejection can be
  emitted** (AMEND-D, AMEND-C).
- `test_borrow_state_per_projection_not_collapsed` — field_a Shared and
  field_b Mutable simultaneously; root `s` reported independently.
- `test_mir_borrow_then_drop_propagation_only` — a real MIR `Borrow` then
  `Drop` through `OwnershipAnalysis.transfer`/`transfer_terminator` yields
  `Shared → Expired` and `Dropped` **as representation only** — no lifetime
  or conflict legality judgment is attempted (AMEND-C).

## 6. Termination argument (R2.1 "worklist terminates under lattice ordering")

- Place join: equal → same, else `PartiallyMoved`. Height ≤ 2, commutative,
  associative, idempotent — a finite-height join-semilattice.
- Borrow join: `NotBorrowed`/`Expired` act as identity; `Shared`⊕`Mutable` →
  `Mutable` (conservative representation). Finite, monotone.
- Worklist only ever moves states upward in these lattices → bounded iterations.
  Back-edge loop test terminates and is stable (see §3).

## 7. AMEND-A/AMEND-B/AMEND-C/AMEND-D conformance notes

- **AMEND-A** — flat per-local enum rejected in design: `PlaceState` is stored
  per canonical Place/projection (tree), partial-move info preserved per Place.
- **AMEND-B** — BorrowState tracked per canonical Place, never collapsed to the
  root local.
- **AMEND-C** — `Expired`/`Dropped` are propagation of explicit MIR events only;
  no "does this borrow expire here / is it legal / does it conflict" logic
  exists anywhere in P1-B.
- **AMEND-D** — `src/dataflow.rs` has zero references to `ownership_gate`; the
  engine produces `OwnershipState` (abstract states + fixpoint) and nothing
  else. Ownership Gate remains sole verdict authority, untouched.

## 8. STOP — CLOSED / VERIFIED 🔒 (lead closure ruling, 2026-09-23)

Closure Review passed; no Correction WP. Per the lead: P1-B stays FROZEN, no
auto-transition to P1-C or P1-C successors, no detector `evaluate_borrow`, no
commit, no pipeline invocation. OGA-DROP-I's Implementation WP opens ONLY on an
explicit execution order.