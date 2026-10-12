# OWNERSHIP GATE — DETECTOR ROADMAP (R0)

Date: 2026-09-20
Status: **DESIGN-ONLY / READ-ONLY** — no implementation, no code, no cargo, no commit
Phase: Architecture Checkpoint → Detector Roadmap (post Gate-2 R1 CLOSED)
Basis: `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (FROZEN) + `OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md` (FROZEN)

---

## 0. Non-goals (hard boundary, unchanged)

- This is a roadmap DOC. It authorizes nothing to run.
- M7/M8/M9, RES-6: **LOCKED**. No detector is implemented by this document.
- No production-file change, no cargo, no xtask, no commit, no test creation.
- Producers (`SemanticArena` → `ArenaToMir`) are NOT redesigned; the golden
  record chain they already emit is the ONLY authority evidence source.
- No obligation may ever flip to `Accept` while its authority-grade evidence
  source is absent. `Unavailable` is the only honest state until then.

---

## 1. Current authority status (grounded, from the working tree — read-only)

| Obligation | Code | Detector today | Authority surface today | Verdict today |
|---|---|---|---|---|
| Provenance | `OGA-PROV` / OGA-07 | ✅ gate-owned (FactId→BorrowFact cross-check) | `SemanticArena.borrow_facts`/`borrow_fact_ids` (canonical table; `semantic_arena.rs:270,3022-3023`), materialized `arena_to_mir.rs:2676` | Accept possible (authority-grade, AC from R0) |
| Use-after-move | `OGA-UAM` | ❌ ZERO (no canonical move-fact table anywhere) | none | **Unavailable** (AC-3) |
| Borrow validity | `OGA-BORROW` | 🟡 legacy liveness in `borrow_check.rs:433-489` (→ oracle/goal path, NOT gate-owned CFG) | no gate-owned CFG/liveness authority | **Unavailable** |
| Move semantics | `OGA-MOVE` | 🟡 oracle move table (`ownership_pass.rs:36,143` — oracle, not gate) | no canonical move-fact table | **Unavailable** |
| NLL/liveness | `OGA-NLL` | 🟡 `nll.rs` + `detect_use_after_drop` (`polonius.rs:1111` — legacy/oracle) | no gate-owned NLL authority | **Unavailable** |
| Drop correctness | `OGA-DROP` | 🟡 legacy drop/use-after-drop (`polonius.rs:1111`; oracle-only) | no gate-owned drop-schedule authority | **Unavailable** |
| Double-free | `OGA-DBLFREE` | ❌ ZERO detector anywhere (`ownership_gate.rs:94-95` explicitly `NOT IMPLEMENTED`) | none | **Unavailable** |

> ℹ️ Most important honest statement: SIX of seven ownership obligations are
> **Unavailable** today, and that is **contract-compliant**, not a hidden bug.
> The ONE authority-grade detector (provenance) is the reusable-temple pattern
> for everything else.

---

## 2. The pattern that already works (OGA-PROV) — reuse, don't invent

The only obligation with a detector that satisfies the Gate contract today
follows EXACTLY this chain:

```
SemanticArena (golden record producer, authority)
   │  borrow_facts / borrow_fact_ids   (FactId → BorrowFact canonical table)
   ▼
ArenaToMir (materialize on shipping MIR)
   │  src/arena_to_mir.rs:2676  (BorrowData.fact = canonical FactId)
   ▼
Ownership Gate (sole verdict authority)
   │  cross-check: every MIR borrow resolves to canonical FactId
   │  provenance-verified / OGA-PROV verdict
   ▼
Accept / Reject / Unavailable
```

**The rule to copy for every future detector:**

1. Authority *evidence* must be produced by the golden `SemanticArena`
   (a canonical facts table) — never by the Gate itself.
2. The facts must be *materialized* onto the shipping MIR by `ArenaToMir`.
3. The Gate *consumes* those facts through its own cross-check and owns the
   verdict. The oracle is never consulted for the verdict (AC-1/AC-2).
4. Missing / empty / un-anchored authority input ⇒ `Unavailable` — never
   fabricated Accept (AC-3, §1.6 / §1.8 of contract).

---

## 3. Detector roadmap — what each UNIMPLEMENTED obligation needs

For every row below: **Dependency = the authority grade surface required**,
**Reuse = existing producers**, **Gate = how the gate consumes it**.

### 3.1 Use-after-move (OGA-UAM) — module `detector_uam.` (future)

- **Dependency (authority):** canonical MOVE-fact table in `SemanticArena`
  (exactly parallel to `borrow_facts`): record move of a place, materialize
  `MoveData.fact: Option<FactId>` per MIR move, and a `move_fact_ids` index.
- **Reuse:** `semantic_arena.rs` record chain (same harness as `:3022-3023`), and the `ownership_pass` move table is **advisory only** (never authority).
- **Gate detector:** gate-owned checker "every use after a move end-point of
  this place ⇒ Reject (OGA-UAM), else Accept; missing move facts ⇒ Unavailable".
- **Verdict today:** Unavailable. **Can be Accept only after the canonical
  authority move-fact table exists and is materialized on shipping MIR.**

### 3.2 Borrow validity / NLL (OGA-BORROW, OGA-NLL) — modules `detector_borrow_valid.`, `detector_nll.` (future)

- **Dependency (authority):** a gate-owned **CFG + liveness/live-range authority**
  built over the SHIPPING MIR (not the legacy `borrow_check` CFG, which today
  is oracle-path only; `borrow_check.rs:433-489`).
- **Reuse:** `semantic_arena` `BorrowData`+FactId (already materialized),
  `mir.rs` CFG blocks. The legacy `polonius.rs`/`nll.rs` liveness = differential/advisory only.
- **Gate detector:** gate-owned CFG-liveness checker consuming the canonical
  borrow facts ⇒ Reject on invalid-borrow-at-liveness-end-points; else Accept.
- **Verdict today:** Unavailable. Accept only after gate-owned CFG/liveness
  authority exists on shipping MIR.

### 3.3 Move semantics (OGA-MOVE) — module `detector_move_semantics.` (future)

- **Dependency (authority):** canonical move-fact table + partial-move /
  reinit authority (INV-MOVE-01/02) fed from `SemanticArena`.
- **Gate detector:** owns verdict over the move surface.
- **Verdict today:** Unavailable.

### 3.4 Drop correctness (OGA-DROP) — module `detector_drop.` (future)

- **Dependency (authority):** canonical drop-schedule authority (facts of an
  exactly-once deterministic drop per place) from `SemanticArena`.
- **Gate detector:** gate-owned drop-schedule checker over shipping MIR.
- **Verdict today:** Unavailable.

### 3.5 Double-free (OGA-DBLFREE) — module `detector_dblfree.` (future)

- **Dependency (authority):** canonical double-free evidence — two or more
  evaluated-drop end-points on the same place with no intervening reinit,
  model as authority drop/CFG facts from `SemanticArena` + materialized MIR.
- **Gate detector:** gate-owned exactly-once-drop checker.
- **Verdict today:** Unavailable (explicitly `NOT IMPLEMENTED`, `ownership_gate.rs:94-95`). This must NEVER silently Accept.

---

## 4. Sequencing rule (must NOT change)

Each of the six UNDONE detectors is **one milestone, contract-first**:

```
(N) Obligation Contract   ← for THAT obligation only (obligations table §4.8)
      ↓
Design + authority evidence model
      ↓
Producer facts (SemanticArena canonical table)   [additive; producers stay authority]
      ↓
ArenaToMir materialization on shipping MIR
      ↓
Gate-owned detector + tri-state verdict
      ↓
Behavioral tests (authority, not oracle)
      ↓
M6 Behavioral Verification (per-obligation AC from R0)
      ↓
NEXT obligation (LOCKED until current one passes)
```

**No obligation may be "accepted" while its previous obligation's detector
is Unavailable — the overall verdict can never exceed the lowest obligation
verdict (R0 §4.8 precedence: Failed > Unavailable > Accept; and ANY Unavailable
caps the whole verdict at Unavailable, contract §1.4).**

---

## 5. What CAN be built today WITHOUT breaking R0 (read-only, architectural)

- New canonical fact tables in `SemanticArena` are **additive authority**
  producers (same pattern as `borrow_facts`) — they do not touch the verdict.
- New gate-owned detector modules can be added as separate gate-checked
  surfaces, fed ONLY by those canonical tables, verdict-owned by the Gate.
- The oracle (`OwnershipPass`) remains **differential/advisory** on every
  surface forever (contract §1.2/§4.5 — never decision).
- No change to `main.rs` verdict consumption: verdict channel stays tri-state
  via `GateReport.verdict` + `--force` marker semantics (contract §4.6/§4.7).

---

## 6. What is FORBIDDEN even after this roadmap

- Building a new detector that reads advisory/oracle output as authority.
- Any detector that turns missing-authority into Accept.
- New production detector code before its obligation Contract is FROZEN and
  the milestone is separately authorized by the lead.
- M7/M8/M9, RES-6, or any refactor of producers.

---

## 7. Handoff decision (for lead, not the team)

The lead's next move (execution order) must pick **ONE obligation** from
§3.1–§3.5 to open as milestone N — but **only after** a separate contract
document for that obligation is reviewed and frozen. Until then, everything
stays as today:

```
M1–M5                       CLOSED
Gate 2 R1                   CLOSED (verdict authority, one-MIR, tri-state, oracle-free)
R0 Contract(s)              FROZEN
M6 infrastructure           CLOSED
M6 behavioral               NOT ESTABLISHED (6/7 obligations Unavailable — honest)
UAM/BORROW/MOVE/NLL/DROP/DBLFREE   Unavailable (contract-compliant)
M7/M8/M9, RES-6             LOCKED
```
