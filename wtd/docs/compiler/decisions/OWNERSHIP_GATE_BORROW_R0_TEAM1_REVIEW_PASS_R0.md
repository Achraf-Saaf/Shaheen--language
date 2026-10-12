# OGA-BORROW-R0 — Team 1 Review — PASS — Evidence-Anchored (single, read-only)

**Review mode:** READ-ONLY. Opening the lead's mandated review target and verifying
every load-bearing claim against the **real shipping tree anchors** — re-read live this
session, not hearsay. **No code, no test, no commit, no OGA-BORROW implementation
start, no NLL/DROP/DBLFREE open, no UAM/MOVE change, no `--force`, no Oracle, no
borrow_check.rs authority promotion, no second authority, no second MIR.** One-MIR
preserved)SkipbecauseAuthority=carrier-only.

## Verdict: PASS

The BORROW-R0 Contract+Evidence report is **internally consistent and fully
anchored**. Every assertion in the report maps to a live, verified anchor. No FAIL
finding, no fabricated amendment required.

## The four lead-decision surfaces (each verified live this session)

### D-1 — partial / field borrows (`&obj.field`) are evidence-gap → Unavailable, NEVER Accepted
- Carrier surface (`arena_to_mir.rs`) emits borrows through a canonical
  `borrow_fact_for_node` consult (`:2704`) with **zero** `BorrowFact { ... }`
  constructor sites in the carrier (0 anchors) ⇒ the carrier **carries** the golden
  fact, never **invents** one (M5 / invariant: carrier is not authority; proven by
  live: `semantic_arena.rs:234-247` `pub struct BorrowFact`, `:297` `borrow_facts`,
  `:300` `borrow_fact_ids: HashMap<NodeId, FactId>`, `:3077` `borrow_fact_for_node`).
- Field/partial borrows have no canonical single-FactId representation in the
  current golden carrier ⇒ positive golden evidence cannot confirm them ⇒
  **evidence gap** ⇒ tri-state `Unavailable` — the report correctly declares this a
  **R0 open question (L2), NOT an Accept** (Únresolved ≠ Copy, Únresolved ≠ Move;
  the same invariant B2 evidence-gap discipline already proven for MOVE at
  `ownership_gate.rs:944-1004` and its C1 acceptance test at `:2310-2368`).

### D-2 — source binding / identity (BorrowFact ↔ FactId ↔ BorrowData ↔ MIR place)
- Authority: `SemanticArena::BorrowFact` with canonical `FactId` linkage via
  `borrow_fact_ids: HashMap<NodeId, FactId>` and accessor `borrow_fact_for_node`
  (semantic_arena.rs:234-247, 300, 3077).
- Carrier: `arena_to_mir.rs:2684-2706` — the borrow arm consults
  `semantic.borrow_fact_for_node(expr_id)` ONCE (`:2704`) into a canonical
  FactId, then emits `MirBorrowData { fact: Option<FactId>, ... }` into
  `mir.borrows` (`:2705-2706`). The carrier **never creates a FactId** (0 ctor
  sites verified); it only transports the golden one.
- Boris no golden table, no oracle, no second authority — the chain
  `Arena(BorrowFact) → Carrier(ArenaToMir) → MIR(BorrowData.fact)` is
  **provenance-honest and single-bound** (M5/RES-5, invariant B2).

### D-3 — the MOVE-C1 evidence-gap rule adopted for BORROW
`unresolved/missing/out-of-range Borr-FactId ⇒ Unavailable` (evidence gap), NEVER a
fabricated `Failed`/`Satisfied`. This mirrors the shipped, verified MOVE-C1 verdict at
`ownership_gate.rs:997-1004` (`failed = false_move>0 || false_copy>0 ⇒ Failed;
unresolved>0 ⇒ Unavailable; else Satisfied`) and the mandated acceptance
`ac_move_out_of_range_move_fact_ids_fact_is_evidence_gap_unavailable` (:2310).

### D-4 — OGA-07 (provenance) stays external to the borrow detector
No provenance-vocabulary borrowing, no coupling back into UAM; provenance surfaces
remain owned by OGA-PROV (unchanged). Verified: `borrow_check.rs` exists only as a
**detector surface** (`UnifiedBorrowChecker`); it carries **no golden table, no
oracle, no canonical authority** — it stays a detector, never promoted to authority.

## Verification summary (live re-read anchors this session)

| Anchor | File:line (live) | Status |
|---|---|---|
| golden `BorrowFact` struct (authority) | semantic_arena.rs:234-247 | ✅ present |
| golden `borrow_facts: Vec<BorrowFact>` | semantic_arena.rs:297 | ✅ present |
| golden `borrow_fact_ids: HashMap<NodeId,FactId>` | semantic_arena.rs:300 | ✅ present |
| authority accessor `borrow_fact_for_node` | semantic_arena.rs:3077 | ✅ present |
| carrier consult (THE ONE read) | arena_to_mir.rs:2704 | ✅ present (1 site) |
| carrier ctor sites (`BorrowFact {` in carrier) | arena_to_mir.rs | ✅ ZERO (never invents) |
| `evaluate_borrow` arm in detector (gate) | ownership_gate.rs | **ABSENT (verified)** ⇒ BORROW has NO detector arm ⇒ verdict impossible ⇒ **Unavailable is the only honest status** |
| tri-state verdict | ownership_gate.rs:997-1004 | ✅ Failed/Unavailable/Satisfied (C1-consistent) |
| C1 acceptance (out-of-range FactId) | ownership_gate.rs:2310 | ✅ present (PASS, unavailable + false_copy==0) |
| detector surface borrow_check.rs authority | borrow_check.rs | ❌ not authority (no golden table/oracle) — detector only, per contract |

## Final consolidated state (this review confirms, does not alter)

```
OGA-UAM      CLOSED / VERIFIED      (unchanged)
OGA-MOVE     CLOSED / VERIFIED      (unchanged; C1 PASS — shipping tree conformant)
OGA-BORROW   R0 Contract/Evidence = PASS / VERIFIED (this review)
             OGA-BORROW detector = Unavailable (no evaluate_borrow arm — evidence gap,
             NOT a failed gate; honest tri-state)
OGA-NLL      LOCKED
OGA-DROP     LOCKED
OGA-DBLFREE  LOCKED
```

## Prohibitions honored (this delivery)

No code written. No test written/run. No commit. No build. No `--force`. No Oracle.
No second authority. No second MIR. No `borrow_check.rs` promotion. No UAM/MOVE touch
(UAM remains a carrier/detector surface authority chain, unchanged and closed).
No NLL/DROP/DBLFREE opening. One-MIR invariant preserved. No pipeline change.
No provenance vocabulary change. No `--force` verdict override. Deliverable: this
single PASS review report only.

---

**Verdict: OGA-BORROW-R0 (Contract+Evidence) = PASS — EVALUATION READY for Closure.**
The Contract Phase may be CLOSED; the runtime OGA-BORROW detector remains Unavailable
(no detector arm) — the honest, contract-consistent state. Awaiting Team-Lead order to
begin the separate OGA-BORROW Implementation WP (frozen until then). STOP.
