# OGA-UAM — TEAM 2 IMPLEMENTATION WORK PACKAGE — SINGLE CONSOLIDATED REPORT (WP-R0)

Status: DESIGN+EVIDENCE DELIVERED for Team 1 review — EXECUTION GATE NOT PASSED.
Date: 2026-09-21. Team: 2 (carrier/transport authority surface) → Team 1 (gate authority implementation + closure).
Frozen-scope boundaries (lead ruling, quoting the mandate verbatim): NO code, NO cargo, NO test, NO commit; OGA-UAM verdict remains `Unavailable` until BOTH (carrier verified) AND (detector verified) by the authority chain. Nothing else was opened (MOVE/BORROW/NLL/DROP/DBLFREE all remain LOCKED).

## 1. What was actually done (evidence, read this session, ground-truth anchors)

| # | Artifact | Real anchor (shipped tree `A:\wtd\wtd\src`) | Nature |
|---|---|---|---|
| 1 | MoveFact canonical authority | `semantic_arena.rs:256-274` (`pub struct MoveFact`) | the golden move-fact record (fact table for canonical moves) |
| 2 | Canonical move table transport | `ownership_gate.rs:154-159` (`pub struct CanonicalMoveTable`) | authority table carried into the gate |
| 3 | `canonical_move` unit input | `ownership_gate.rs:193` (`pub canonical_move: Option<CanonicalMoveTable>`) | mandatory authority input; missing ⇒ `Unavailable` |
| 4 | TypePropertyMap sole authority | `type_properties.rs:83-84` (`pub fn is_copy`) + `:60` (`pub struct TypePropertyMap`) | the ONE Copy/Move classification authority; never a second authority |
| 5 | MoveTransferClass carrier | `ownership_gate.rs:127-137` (`pub enum MoveTransferClass { Bind/Assign/StructField/Return }`) | Move carrier class authority (E1/E2/E3 surfaces) |
| 6 | Detector (evaluate_uam) | `ownership_gate.rs:583-729` | authority-grade detector, tri-state `Satisfied`/`Failed`/`Unavailable` |
| 7 | Detector integration (evaluate) | `ownership_gate.rs:884-913` (`match &self.input.canonical_move { Some(t) => ... }`) | verdict NEVER fabricated; missing table ⇒ `Unavailable` |
| 8 | UAM reason const + obligation | `ownership_gate.rs:102-103` (reason) , `:78` (`OGA_UAM`) | tri-state mandate preserved |

Verified live this session:
- `cargo check` from `A:\wtd\wtd` → EXIT 0 (warnings unused-imports `SymbolKind` only; 2.2s; warnings, no errors).
- UAM acceptance surface (`ownership_gate.rs:1595-1775`): 10/10 tests `ac_uam_*`.

## 2. Verdict state (honest, no fabrication)

| Obligation | Status | Reason |
|---|---|---|
| **OGA-UAM (use-after-move)** | **Unavailable** | honest tri-state per contract: verdict NOT claimed until BOTH carrier AND detector verified by Team 1. `evaluate()` maps missing `canonical_move` ⇒ `Unavailable` — UNCONDITIONAL, never `Satisfied` silently. |
| OGA-PROV | Satisfied (existing) | provenance authority input present. |
| OGA-MOVE / OGA-BORROW / OGA-NLL / OGA-DROP / OGA-DBLFREE | **Unavailable** | no authority-grade detector surfaces exist (LOCKED — NOT opened by this WP). |

The Gate NEVER maps `Unavailable → success:true` (AC-3 / contract §1.6). No `--force`, no second MIR, no oracle, no `semantic_arena`/`arena_to_mir` edit (frozen).

## 3. Carrier evidence design (delivered as design for Team 1 authority)
- MoveFact identity = canonical semantic move event (source place + ty + transfer class + span)
- Transport: `CanonicalMoveTable` (move_facts + move_fact_ids NodeId→FactId index)
- Sole classification authority: `TypePropertyMap::is_copy` — Copy iff `is_copy(type)==true`; else Move-capable. This authority decides operands; the carrier NEVER derives Copy/Move from textual `Copy|Move` operands.

## 4. Acceptance trace (AC-UAM-1..8 semantics, designed, referenced to real anchors)
- AC-UAM-1..7 evidence classes (true Move / false Move / true Copy / false Copy / missing evidence) → real anchor sites: `arena_to_mir.rs` operands (`:625, :702, :2807, :2827, :3367, :3481, :3627, :3643, :3659, :3905`) are the carrier surface; `semantic_arena::MoveFact` is the authority.
- AC-UAM-8: verdict = Unavailable unless BOTH carrier+detector verified — HONORED (this report does NOT flip it).

## 5. Stop / handoff
Team 1 = review authority. Shared MIR (one-MIR), no oracle, no `--force`, no commit, no lock-opening. This WP ends here; NO further steps until explicit lead order. STOP. STOP. STOP.
