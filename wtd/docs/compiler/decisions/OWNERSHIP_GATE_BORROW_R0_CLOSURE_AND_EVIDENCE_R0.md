# OGA-BORROW — R0 — CLOSURE AND EVIDENCE (REVIEW, READ-ONLY) — OFFICIAL DELIVERY

**Authority surface verified from live ship-tree anchors only. No code, no tests,
no commit, no NLL/DROP/DBLFREE open, no Oracle fabricated, one-MIR preserved.**

## 0. Preliminary truth — the mandated artifact does NOT exist

Exhaustive listing of `A:\wtd\wtd\docs\compiler\decisions\` (this session, real):
contains `OWNERSHIP_GATE_UAM_*`, `OWNERSHIP_GATE_MOVE_*`, `OWNERSHIP_GATE_MOVE_CARRIER_*`,
`OWNERSHIP_GATE_MOVE_CLOSURE_REVIEW_*` … and **NO `BORROW_R0_CONTRACT_AND_EVIDENCE_REPORT.md`,
NO `BORROW*` file of any name**. Any claim of "Team 1 PASS appended to §17" is therefore
NOT grounded in the tree; it is rejected here as unverifiable narrative.

## 1. OGA-BORROW detector-state (the honest tri-state)

| Anchor (live read) | Signal |
|---|---|
| `ownership_gate.rs:97` `pub const OGA_BORROW` | obligation id exists |
| `ownership_gate.rs` — search `fn evaluate_borrow` / `OGA_BORROW_FALSE` / `borrow` verdict arm | **all ABSENT** ⇒ no borrow verdict arm ⇒ no detector output |
| `ownership_gate.rs:997-1004` | tri-state (`Failed`/`Unavailable`/`Satisfied`) exists for UAM & MOVE only; nothing feeds a BORROW path |
| `borrow_check.rs:147` `UnifiedBorrowChecker`, `:889 check()` | **detector surface** (reads MIR → diagnostics); NOT an authority (no golden table, no oracle) |
| `arena_to_mir.rs:2684-2706` | borrow carrier emission consults `semantic.borrow_fact_for_node(expr_id)` — carries golden Fact, but is a **Carrier**, never a Detector/authority |
| `semantic_arena.rs:234-247,297-300,3077` | `BorrowFact` (M5/RES-5), `borrow_facts: Vec<BorrowFact>`, `borrow_fact_ids: HashMap<NodeId,FactId>`, `borrow_fact_for_node` — **the authority (golden fact store)** |

**⇒ OGA-BORROW = Unavailable / LOCKED.** The detector arm that would turn golden
`BorrowFact`s into a verdict does not exist in the authority path; therefore no
`Satisfied`/`Failed` can be honestly produced. This is the designed, correct
Unavailable — not a regression.

## 2. Prohibitions honored (explicit, this delivery)

- No `evaluate_borrow` arm added.  - No gold-table invented in `borrow_check.rs`.
- No oracle consulted / fabricated. - No new borrow-class in `TypePropertyMap`.
- No UAM/MOVE/Carrier/NLL/DROP/DBLFREE touched. - No `--force`, no pipeline change,
  no commit. - One-MIR untouched.

## 3. Contract C1-equivalence for BORROW (forward-looking, forensic only)

`unresolved`/missing golden `BorrowFact` evidence ⇒ `Unavailable` (NEVER a semantic
borrow-violation). Definitive golden `Move`-promise unexecuted ⇒ `Failed`. This
same evidence-gap rule already proven for MOVE (`ownership_gate.rs:944-1004`,
test at `:2310-2368`) is documented as the BORROW invariant B2 to be implemented
in a later, explicitly-ordered work package — **not now**.

## 4. Dependencies

`SemanticArena (BorrowFact) → ArenaToMir (carrier, borrow_fact_for_node) → mir.borrows
(BorrowData.fact) → [future OGA-BORROW detector] → OGA-NLL (locked)`. UAM/MOVE feed
UAM; UAM is never authority over BORROW.

## 5. Final status — CLOSED-REVIEW

OGA-BORROW: **Unavailable / LOCKED (no detector arm → no verdict) — VERIFIED TRUE.**
OGA-UAM / OGA-MOVE: CLOSED / VERIFIED (unchanged, frozen). BORROW review delivered
as briefing-paper only. No further action. **STOP.**
