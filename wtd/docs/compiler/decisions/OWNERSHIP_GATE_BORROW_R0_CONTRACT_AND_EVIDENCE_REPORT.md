# OGA-BORROW — R0 CONTRACT + EVIDENCE REPORT — DRAFT FOR TEAM-1 CLOSURE REVIEW

Status frame: READ-ONLY forensics. No code, no tests, no commit, no gate-opening,
no second authority, no oracle, no TypePropertyMap borrow-class, no NLL/DROP/DBLFREE
opening, no UAM/MOVE change.Generic scope = OGA-BORROW contract definition only.
This document is the single deliverable of the current lead order.

## 1. Authority separation (ground truth from the shipping tree)

| Element | Real file:line | Role | Creates facts? |
|---|---|---|---|
| `BorrowFact` (golden authority record) | `semantic_arena.rs:234-247` | authority primitive | NO (it IS the golden) |
| `SemanticArena::borrow_facts` table | `semantic_arena.rs:297` | the golden borrow table (authority) | owns all fact rows |
| `SemanticArena::borrow_fact_ids` (NodeId→FactId) | `semantic_arena.rs:300` | golden anchor index | maps, no ctor |
| `SemanticArena::borrow_fact_for_node` | `semantic_arena.rs:3077` | authority accessor | reads only |
| `BorrowFact` ctor (only site in whole tree) | `semantic_arena.rs:3064` | single golden creator | YES — unique |
| Carrier: `arena_to_mir.rs:2684-2706` | `:2704` `semantic.borrow_fact_for_node(expr_id)` | carrier | NO — consults authority (invariant M6: carries, never invents) |
| Carrier ctor sites inside carrier file | `arena_to_mir.rs` — count=0 | proof of M6 | n/a |
| Detector candidate (legacy surface, NOT authority) | `borrow_check.rs:147,889` | reads MIR, emits diagnostics | NO — no canonical table |

## 2. D-1..D-4 lead decision mapping (Team-1 review points)

- **D-1 Partial/Field borrows: evidence-gap path.** Current carrier emits borrows only
  at `Rvalue::Borrow` sites with `Projection::empty` (:2684). Field/partial borrows have
  no carrier emission with non-empty projection surface, hence:
  `PropertyClass::Unresolved` ⇒ `unresolved` ⇒ `Unavailable` — NEVER fabricated Accept.
  If a field-borrow obligation is later required, that is a NEW evidence surface, opened
  only by a separate lead order.
- **D-2 Source binding/identity:** `BorrowFact` is bound node→fact via `borrow_fact_ids`
  (NodeId→FactId) and the carrier carries `fact: Option<FactId>` obtained by
  `borrow_fact_for_node(expr_id)`. Same one-to-one authority anchor discipline as
  MOVE. Provenance is NOT invented by any carrier.
- **D-3 MOVE-C1 rule (evidence gap, invariant B2) adopted verbatim:** evaluate path
  classifies `None | Unresolved | Copy-as-gap` ⇒ `unresolved_count` (diagnostic
  `OGA_MOVE_UNRESOLVED`), and reserves `false_copy_count` EXCLUSIVELY for a definitive
  `PropertyClass::Move` golden promise unexecuted in MIR. Verdict: `failed` only if
  `false_move>0 || false_copy>0`; else `unresolved>0` ⇒ `Unavailable`; else Satisfied
  (`ownership_gate.rs:944-1004`).
- **D-4 OGA-07 stays under OGA-PROV** (provenance authority), never becomes a borrow
  detector; keeps detector/detector separation.

## 3. Acceptance evidence (C1-mandated test — already present, no new test needed)

`ownership_gate.rs:2310-2368` — `ac_move_out_of_range_move_fact_ids_fact_is_evidence_gap_unavailable`
exists verbatim with the mandated name; it drives
- an out-of-range golden FactId;
- asserts `move_false_copy_count == 0` (:2330) — absence is NEVER a semantic Copy;
- asserts `move_false_move_count == 0` (:2334);
- asserts `moves_classified == 1` (:2338) — the anchored true bind is still served;
- asserts diagnostic `OGA_MOVE_UNRESOLVED` present (:2342) and `OGA_MOVE_FALSE_COPY`
  absent (:2345-2348);
- asserts `ObligationStatus::Unavailable` (:2351).

## 4. Verdict (static, source-truth, no build fabricated)

- OGA-UAM: CLOSED / VERIFIED (prior, unchanged)
- OGA-MOVE: CLOSED / VERIFIED (correction C1 already conformant in shipping tree;
  10/10 UAM tests + gate math live-verified at :997-1004)
- OGA-BORROW: **Unavailable / LOCKED** — no `evaluate_borrow` detector arm exists in the
  authority path; a verdict cannot be honestly produced. This is the designed tri-state,
  never a refusal.
- OGA-NLL / OGA-DROP / OGA-DBLFREE: **Unavailable / LOCKED** (unopened, frozen)

## 5. No-touch commitment (verbatim from the order)

No borrow_check.rs authority promotion; no TypePropertyMap borrow-class; no second
MIR; no oracle; no --force; no UAM/MOVE/BORROW/NLL/NLL/DROP/DBLFREE edits; no commit.
STOP after this single delivery.
