# OGA-P1-C — IMPLEMENTATION + LIVE EVIDENCE REPORT (R1)

**Authority precedent:** OGA-P1-C CONTRACT & EVIDENCE PLAN (APPROVED by Team 1 +
Lead; P1-C Contract CLOSED).
**WP state:** P1-C Implementation (contract-bounded) — STARTED → COMPLETE
(implementation + evidence only).
**Next action per contract §8 / WP plan:** STOP → Team 1 + Lead Closure Review
of this evidence. **NO automatic transition to any subsequent phase. NO NLL, NO
DROP, NO DBLFREE, NO new detector, NO second authority introduced.**

---

## 1. Scope discipline (contract §5 exclusions + frozen items)

| Scope/exclusion item | Status |
|---|---|
| `ast_to_mir.rs` | untouched |
| `arena_to_mir.rs` | untouched |
| baseline ownership tests (`ownership_type_safety.rs`, `ownership_edge_cases.rs`) | untouched (32/32 green) |
| NLL / DROP / DBLFREE legality | NOT implemented — `Expired`/`Dropped` are representation rows only (§5) |
| new detectors / new verdict type | none introduced |
| second MIR construction in the Gate | none — snapshot is computed from the very `&[MirFunction]` the Gate validates (I2) |
| Ownership engine inside the generic dataflow | not introduced — engine stays authority-free (AMEND-D) |

Files changed (nothing else):
- `src/dataflow.rs` — added P1-C snapshot value types + `GateStateSnapshot::from_mir`
  (plus 5 new evidence tests E1–E5/E8). Engine semantics untouched.
- `src/ownership_gate.rs` — `GateReport` gains three derived-evidence fields
  (`snapshot`, `snapshot_place_rows`, `snapshot_borrow_rows`); `evaluate`
  computes the snapshot AFTER the verdict and stores it as a value only. Verdict
  logic (`overall_verdict` over `obligations`) is byte-for-byte unchanged.

## 2. Deliverable gate (contract §7) — verified live on this host

| Evidence | Test / proof | Status |
|---|---|---|
| E1 Snapshot mapping | `e1_e8_snapshot_diamond_over_partial_move_and_is_stable` — diamond CFG (B moves root, C copies): root projects to `PartiallyMoved` | ✅ |
| E2 Full vs partial move | `e2_snapshot_partial_vs_full_move_projection` — whole ⇒ all `Moved`; `s.field_a` move ⇒ root `PartiallyMoved`, child `Moved`, sibling `Init` | ✅ |
| E3 Reinitialization | `e3_snapshot_reinit_resets_subtree` — whole overwrite after partial move ⇒ subtree `Init` (no stale `Moved`) | ✅ |
| E4 Borrow per-projections | `e4_snapshot_borrow_per_projection` — `s.field_a Shared` / `s.field_b Mutable` simultaneously; root not collapsed | ✅ |
| E5 Expired representation | `e5_snapshot_drop_expired_representation_only` — Drop ⇒ `PlaceKind::Dropped` + `BorrowPhase::Expired`, `borrow_kind: None`, no rejection channel | ✅ |
| E6 No Gate verdict delta | 49 baseline lib gate tests green with the snapshot ALWAYS connected + `p1c_snapshot_connected_verdicts_are_byte_identical` (verdict == `overall_verdict(obligations)`, two runs equal) | ✅ |
| E7 Baseline | 32/32 + 32/32 + 49/49 (unchanged) | ✅ |
| E8 Termination/stability | snapshot build on the same MIR twice ⇒ identical snapshots (covered inside E1 test); runs the existing termination-proven solver (I7) | ✅ |

Environment anchors (live this host):
```
cargo check --offline                                = EXIT 0  (legal verification tool)
cargo test --lib                           dataflow  = 15/15  pass  (10 P1-B + 5 P1-C)
cargo test --lib                        ownership_gate = 50/50  pass  (49 baseline + 1 P1-C I6)
cargo test --test ownership_type_safety              = 32/32  pass
cargo test --test ownership_edge_cases               = 32/32  pass
```

## 3. What the Gate reads — the value surface (contract §1.1 / D1)

Defined in `src/dataflow.rs` (dataflow still holds Zero references to
`ownership_gate`; the Gate imports ONLY the value type — I1):

```rust
pub enum PlaceKind { Uninit, Init, Moved, PartiallyMoved, Dropped }   // 1:1 mirror of PlaceState
pub enum BorrowPhase { NotBorrowed, Shared, Mutable, Expired }       // 1:1 mirror of BorrowState
pub struct PlaceFact    { pub place: Place, pub kind: PlaceKind }
pub struct BorrowFactRow { pub place: Place, pub borrow_kind: Option<BorrowKind>, pub phase: BorrowPhase }
pub struct GateStateSnapshot { pub places: Vec<PlaceFact>, pub borrows: Vec<BorrowFactRow> }
```

`GateStateSnapshot::from_mir(&[MirFunction])` is the ONLY constructor the Gate
may call. It:
1. runs the existing `OwnershipAnalysis` over the same shipping `&[MirFunction]`
   slice the Gate validates (one-MIR identity, I2);
2. joins every block's IN fixpoint **and** its OUT (transfer applied to that
   fixpoint) into a function-level "may" summary — the IN alone would miss the
   effects of exit/single blocks that have no successor;
3. projects the canonical Places named by the shipping MIR (instruction
   destinations, operand/borrow/drop places, terminator operands, `borrows`,
   `move_records`) into deterministic `PlaceFact` / `BorrowFactRow` rows.

No engine handle, no node handle, no reverse channel to the dataflow — AMEND-D
hold and the Gate consumes the snapshot strictly as derived evidence.

## 4. Gate wiring — value only, verdict untouched (I6)

In `OwnershipForward::evaluate`, the snapshot is computed AFTER step 4 (verdict)
and step 6 (diagnostics) — the exact step ordering in the contract:

```
1. authority-input gate           (unchanged)
2. provenance / UAM / MOVE / BORROW detectors   (unchanged)
3. owned-obligation surface       (unchanged)
4. verdict = overall_verdict(&obligations)      (unchanged — pure fn of obligations)
5. P1-C snapshot computed as derived evidence   (added — value channel)
6. report assembled
```

`GateReport.snapshot: Option<GateStateSnapshot>` is `Some` in every real
evaluation and `None` only in the no-verdict path. The snapshot enters NO
obligation and NO verdict branch; `overall_verdict` remains a pure function of
`obligations`, so verdicts are byte-identical with the snapshot connected (I6).
`snapshot_place_rows` / `snapshot_borrow_rows` are diagnostics-only counters.

## 5. Evidence detail per test

- **E1 + E8** (diamond + stability): `build_diamond` (A → B/C → D; B moves root,
  C copies). Snapshot root local 1 → `PartiallyMoved` (may-summary over the
  diamond). `GateStateSnapshot::from_mir` on the same MIR twice ⇒ equal
  snapshots, proving deterministic collection + stable fixpoint (I7 → E8).
- **E2** (full vs partial): a partial move of `s.field_a` with explicit
  re-init of `s.field_b` projects `{s: PartiallyMoved, s.field_a: Moved,
  s.field_b: Init}`; a whole-move variant with the same fields named projects
  `{s: Moved, s.field_a: Moved, s.field_b: Moved}` — no residual Init (I3).
- **E3** (reinit): after `Move(s.field_a)`, a whole overwrite of `s` clears the
  subtree: `s` and `s.field_a` both project `Init` (I3, lossless mapping).
- **E4** (borrow non-collapse): `&s.field_a` and `&mut s.field_b` on the same
  root project two independent rows `Shared` / `Mutable` while the root stays
  `NotBorrowed` (I4, AMEND-B carried forward).
- **E5** (Expired): `Drop(s.field_a)` projects `PlaceKind::Dropped` +
  `BorrowPhase::Expired` with `borrow_kind: None`; the test asserts the fact is
  REPRESENTATION ONLY — no rejection/legality output (I5, AMEND-C).
- **E6** (verdict stability): `p1c_snapshot_connected_verdicts_are_byte_identical`
  runs `OwnershipForward::new(golden_drive(BORROW_FIXTURE)).evaluate(&mir)`;
  asserts snapshot connected (rows ≥ 1 each), `report.verdict ==
  overall_verdict(&report.obligations)`, and two evaluations produce identical
  reports. Combined with the 49 pre-existing gate tests now executing on the
  snapshot-connected path (all still green), this proves byte-identical verdicts
  under connectivity (I6).

## 6. Frozen-boundary re-verification

- No verdict type introduced in `dataflow.rs`; the only `ownership_gate`
  mentions there are the two prohibition doc-comments (I1).
- The Gate's only dataflow import is `use crate::dataflow::GateStateSnapshot;`.
- `ast_to_mir.rs` / `arena_to_mir.rs` / baseline tests: untouched (I8).
- `--all-targets` still fails on the pre-existing untracked `tests/e10_collection_contracts.rs`
  / `tests/e19_option_result_contract.rs` (`ArenaTypeKind::List/Map`) — unrelated
  to P1-C, same as P1-B; not evidence against this WP.

**STOP — implementation + evidence delivered. Awaiting Team 1 + Lead Closure
Review. No automatic transition to any subsequent phase.**