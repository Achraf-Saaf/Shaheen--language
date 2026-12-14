# OGA-MOVE Implementation Work Package — Team 1 Report (R0)

Date: 2026-09-21 — Status: IMPLEMENTED, suites green, live-driver delta demonstrated.
Basis: lead decision `MOVE-R0 = ACCEPTED WITH MANDATORY AMENDMENTS →
IMPLEMENTATION AUTHORIZED` (Amendments A–D, recorded in
`MOVE_R0_CONTRACT_AND_EVIDENCE_REPORT.md` §10/§11).
Scope: gate-owned move-semantics obligation via the tri-state authority chain
`TypePropertyMap → SemanticArena::MoveFact → ArenaToMir carrier → CanonicalMoveTable
(Gate evidence carrier) → shipping MIR`; OGA-MOVE detector + Ownership-Gate
integration. One structured report for Team 1 (7 sections).

---

## 1. Implementation

### 1.1 Classification authority — B2 in `src/type_properties.rs` (Amendment C)
- `TypeProperties::unresolved()` — NEITHER Copy NOR Move NOR Drop may be assumed
  (absence of a registered property is an evidence gap, never an implied Move).
- `PropertyClass { Copy, Move, Unresolved }` and `TypePropertyMap::classify(type_id)`
  — the ONLY tri-state fact used by authority consumers (carrier, OGA-MOVE). An
  unregistered TypeId classifies `Unresolved` (invariant B2).
- `TypePropertyMap::get()` default changed from `move_type()` to `unresolved()` —
  the dual-default contradiction (get → move_type vs presence-pump → Copy) is
  eliminated. `is_copy` for unregistered types is unchanged (`false`); the
  advisory consumers (`ownership_pass`, `semantic_arena::type_properties_of`)
  were diff-reviewed and are unaffected.

### 1.2 Golden MoveFact + carrier binding (Amendment A/B) — verified, no edit needed
- Authority ≠ Evidence is enforced by construction:
  - `SemanticArena::MoveFact` (semantic_arena.rs:250-274) = the golden semantic move
    event; recorded only for `Node::Identifier` sources on the 4 transfer hosts
    (Bind / Assign / StructField / Return), registered type, `!is_copy`
    (semantic_arena.rs:3375-3384).
  - `ArenaToMir` (arena_to_mir.rs:3636-3684) = producer/materializer; an
    `Operand::Move` is emitted ONLY when (i) presence probe succeeds, (ii)
    `!is_copy`, (iii) `move_fact_for_node(source)` is `Some` — then the record
    carries the canonical `FactId`. No record ⇒ Copy.
  - `CanonicalMoveTable` (ownership_gate.rs) = Gate **evidence carrier** only
    (doc comment reworded); it decides nothing.
  - Shipping MIR = representation the Gate judges; one-MIR identity preserved
    (no second MIR; gate runs first in PassManager, reads `arena_mir`).
- Drop / StorageDead carry no `Operand` (mir.rs `Instruction` enum) and the
  canonical event set only records transfer hosts — they can never be semantic
  Moves (structural + tested).

### 1.3 OGA-MOVE detector (`src/ownership_gate.rs`)
- `MoveOutcome` + `evaluate_move(&self, mir_functions, canonical_move)`:
  - **(1) Judge every executed whole-place Move** (`collect_emitted_moves`) against
    its `MirMoveRecord` at the same `effective_record_location` + place:
    - no record ⇒ false-Move (`OGA-MOVE-FALSE-MOVE`);
    - record `fact: None` (legacy) ⇒ false-Move;
    - `FactId` not in canonical table OR not in the `move_fact_ids` anchor index ⇒
      false-Move (un-anchored provenance);
    - classification `Unresolved` ⇒ evidence gap (`OGA-MOVE-UNRESOLVED`);
    - classification `Copy` ⇒ false-Move (a Move has no class backing);
    - classification `Move` ⇒ true Move (counted, location surfaced).
  - **Event↔execution 1:1**: a golden FactId executed more than once ⇒ false-Move.
  - **(2) false-Copy audit**: every indexed golden event not executed as a Move ⇒
    false-Copy; un-resolvable promise class ⇒ evidence gap.
  - **Correction C1 (lead, 2026-09-21)**: the unserved-golden-event audit
    classifies by promise class: `Some(PropertyClass::Move)` ⇒ `false_copy_count`
    (the ONE case with positive golden evidence that MIR contradicted);
    `Some(PropertyClass::Copy) | None | Some(PropertyClass::Unresolved)` ⇒
    `unresolved_count` (evidence gap, `OGA_MOVE_UNRESOLVED`) — lack of knowledge
    may NEVER become a semantic false-Copy (invariant B2: Unresolved ≠ Copy,
    Unresolved ≠ Move). Verdict linkage unchanged:
    `unresolved_count > 0 ⇒ Unavailable`; `false_copy_count > 0 ⇒ Failed`.
  - Verdict: `Failed` if any false-Move/false-Copy; else `Unavailable` if any
    evidence gap; else `Satisfied` (vacuously Satisfied for zero moves/events).
- New codes: `OGA-MOVE-FALSE-MOVE`, `OGA-MOVE-FALSE-COPY`, `OGA-MOVE-UNRESOLVED`.

### 1.4 Ownership Gate integration
- `owned_obligations(prov, uam, mov)`, order now `[PROV, UAM, MOVE, BORROW, NLL,
  DROP, DBLFREE]` (consistent in `evaluate` and `no_verdict`).
- `GateReport` gains `moves_classified`, `move_false_move_count`,
  `move_false_copy_count`, `move_unresolved_count`, `move_locations`.
- Missing `canonical_move` ⇒ OGA-MOVE `Unavailable` (never fabricated); the
  detector NEVER changes the OGA-UAM verdict (Amendment order: canonical Move
  event ↓ OGA-MOVE ↓ OGA-UAM, no reverse coupling).
- `main.rs` renders the OGA-MOVE evidence line in the obligations block. Production
  verdict stays pure: `Failed > Unavailable > Accept` — OGA-MOVE success alone
  never yields Accept.

## 2. Evidence (live driver, `target/debug/shahin.exe`)

`متغير س = "نص"; متغير ب = س; رجع 0` (clean single move — LEGAL):
- MIR: `Assign(1, use(move(0)))` in the shipping MIR (carrier + golden FactId).
- Gate: `OGA-MOVE — 1 true Move(s) class-verified; 0 false-Move(s); 0 false-Copy(s);
  0 unresolved-property evidence gap(s)` → **Satisfied**; UAM also Satisfied
  (1 checked, clean). Overall stays **Unavailable → EXIT=2** (BORROW/NLL/DROP/DBLFREE
  lack evidence) — behavior preserved for legal programs.

Pristine numbers fixture (`متغير ب = س` on Number): zero moves/events → vacuous
Satisfied, `EXIT=2` (number is Copy; `TypePropertyMap` is the copy authority).

Violation fixture (`...متغير ج = س;` double-bind reuse): the pre-existing MIR
validator (outer belt) still fires first — `MIR validation error in 'shahin_main':
Local 0 used after move at b0:5` → **EXIT=1** (unchanged; `--force` does NOT bypass).
The Gate-side OGA-UAM Reject path (the INNER belt) remains exercised in unit tests;
OGA-MOVE independently reports the two transfers Satisfied (each class-legal), which
never cancels UAM's concrete counter-vote.

## 3. Tests

### 3.1 Suites (all run on this working tree)
| Suite | Result |
|---|---|
| `cargo test --lib ownership_gate` | 37 passed, 0 failed (10 new OGA-MOVE AC tests incl. C1 + 2 updated + 25 prior) |
| FULL `cargo test --lib` | **1718 passed, 0 failed, 7 ignored** (was 1708 → +10) |
| `cargo test --bin shahin` | 6 passed, 0 failed |

### 3.2 New AC tests (fixtures: UAM_CLEAN / UAM_REUSE / UAM_REINIT / BORROW_FIXTURE)
- `ac_move_clean_string_transfer_is_classified_true_move_satisfied` — true Move
  (moves_classified == records, locations surfaced, zero gaps).
- `ac_move_number_copy_program_is_vacuous_satisfied` — zero moves/events.
- `ac_move_hand_injected_unbacked_move_is_false_move_reject` — non-carrier emitter.
- `ac_move_unserved_golden_event_is_false_move_and_false_copy_reject` — record popped
  (Move-class promise unexecuted ⇒ false-Copy Failed; executed move unbacked ⇒
  false-Move Failed).
- `ac_move_unresolved_property_is_evidence_gap_never_fabricated` — empty
  TypePropertyMap ⇒ Unavailable, zero fabrication (invariant B2, Amendment C).
- `ac_move_out_of_range_move_fact_ids_fact_is_evidence_gap_unavailable` — C1
  mandatory: an indexed golden FactId that does NOT resolve in `move_facts` is
  absence-of-knowledge ⇒ OGA-MOVE **Unavailable**, `move_false_copy_count == 0`,
  `OGA_MOVE_UNRESOLVED` emitted, and NO `OGA_MOVE_FALSE_COPY`. The overall report
  is Reject only because the CLOSED OGA-UAM audit independently flags the tampered
  unserved event (out of C1 scope; production canonical tables are internally
  consistent) — proving MOVE never manufactures UAM's false-Copy.
- `ac_move_duplicate_fact_service_is_false_move_reject` — event↔execution 1:1.
- `ac_move_drop_and_storagedead_are_never_semantic_moves` — injected Drop/StorageDead.
- `ac_move_reinit_program_has_no_fabricated_move_evidence` — reinit (per-scope) is
  evidenced, never fabricated.
- `ac_move_never_reverses_the_uam_verdict` — OGA-MOVE Satisfied does not change UAM
  Reject (use-after-move on UAM_REUSE); dependency order respected.
- Updated: `contract_12_obligation_surface_is_explicit` (order/slots + MOVE
  Satisfied assertion), `pristine_fixture_never_fabricates_accept` (Unavailable
  count 5→4 + MOVE counters).

### 3.3 Environment/pre-existing notes (NOT OGA-MOVE scope)
- `tests/differential_tests.rs::differential_different_sources_produce_different_pipeline`
  remains failing on the working tree — previously proven an E17 inferred-template
  uncommitted-rework regression, non-UAM (no Strings/moves in those programs).
- `tests/e10_collection_contracts.rs` and `tests/e19_option_result_contract.rs`
  (untracked WIP) do not compile and block `cargo test --tests`; untouched as
  distinct work streams.

## 4. Gate integration
- OGA-MOVE joins OGA-PROV and OGA-UAM as the authority-grade obligations; BORROW /
  NLL / DROP / DBLFREE stay `Unavailable` with precise reasons.
- Evidence surfaces in the gate report; production verdict remains `Unavailable →
  exit 2` for legal programs (no accept fabricated).

## 5. Contract compliance (Amendments A–D)
- **A** Authority ≠ Evidence: TypePropertyMap = class authority, SemanticArena
  MoveFact = golden semantic event, ArenaToMir = producer, CanonicalMoveTable =
  Gate evidence carrier, shipping MIR = judged representation; no fifth authority.
- **B** `!is_copy` alone never emits `Operand::Move`; Move requires semantic
  event + canonical source/place identity + classification, jointly.
- **C / B2** absence/unresolved ⇒ evidence gap / `Unavailable`, never fabricated
  Move; dual-default contradiction removed.
- **D** Carrier ≠ Detector: B1/B5 CFG/init-state/dataflow concerns live in the
  detector; the carrier performs no CFG analysis. Partial-move / re-initialization
  evidence: per-place records bind each transfer to its golden event; reinit is
  evidenced (UAM_REINIT test); deeper partial-move cases remain covered by the UAM
  scan and the use-after-move inner belt, with any residual scope documented as an
  evidence gap (never a fabricated verdict).
- Frozen decisions untouched; UAM CLOSED/VERIFIED 🔒 unchanged (no reverse edits).

## 6. Remaining Unavailable conditions
- BORROW (no CFG-liveness borrow checker), NLL (no liveness evidence), DROP (no
  drop-schedule source), DBLFREE (not implemented). These keep the overall verdict
  `Unavailable → EXIT=2` for legal programs. Runtime/`--force` execution is not
  demonstrable on this box (no LLVM); READ-typed behavior preserved.

## 7. Commit / status
- Working tree uncommitted. No commit performed (lead order: not before Closure Review).
- Changes (this session, MOVE scope): `src/type_properties.rs` (B2 authority),
  `src/ownership_gate.rs` (untracked: OGA-MOVE detector + fields + 10 new / 2 updated
  tests), `src/main.rs` (evidence render line), this report.
- **Correction C1 (Closure-Review finding)**: step-(2) `Some(Copy) | None` golden
  promises reclassified from `false_copy_count` to `unresolved_count` (evidence gap);
  `false_copy_count` now reserved exclusively for definitively `Move`-class promises
  unexecuted in MIR. Scope strictly inside `evaluate_move`; UAM / Carrier /
  TypePropertyMap / CanonicalMoveTable / pipeline / --force / BORROW / NLL / DROP /
  DBLFREE / oracle / MIR architecture untouched (verified by code+suite).
- Pre-existing unrelated workstreams (untracked WIP tests e10/e19, E17 differential
  regression, many tracked modifications, staged deletions in the worktree) are
  flagged and left untouched as requested.
- Next step (per lead order): hand this single corrected report to Team 1 for the
  final OGA-MOVE Closure Review.