# OGA-DROP Implementation (DROP-I) — Contract Work Package: Single-Team (Team 1 role) Closure Review

Date: 2026-09-22 — **STATUS: CLOSURE REVIEW PASS (pre-Lead)** — **awaiting Lead decision: APPROVE / AMEND / REJECT the OAD-D-1..7 recommended resolutions and the DROP-I contract.**
Organization note: Team 1 dissolved per Lead order ("ستكون فريق واحد"); the single team (this review) performs Team 1's read-only slate. Deliverable authored by the same team (Team 2 role) in the same session; this review is performed afresh against the frozen working tree.

---

## Basis

Lead-selected next phase ("OGA-DROP-I Contract WP (موصى به)") following OGA-DBLFREE-R0 closure: **read-only** contract/decision phase converting OAD-D-1..7 into recommended resolutions and defining the future OGA-DROP detector implementation contract (`docs/compiler/DROP_I_CONTRACT_WP.md`), in the mandatory chain Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval. **No implementation window is opened by this WP; DBLFREE implementation stays LOCKED** (its reason string requires DROP's schedule, `ownership_gate.rs:141-142`).

**Constraints honored during review:** zero `src/` edits, zero tests written, zero cargo/build/test runs, zero commits. Only Read/Grep/Glob against the frozen tree. No corrections required; no source touched.

---

## Re-verification performed (primary-source, not re-reading the deliverable)

| Claim in deliverable | Re-verified source (current session) | Result |
|---|---|---|
| Gate is SOLE authority; single `evaluate` dispatch; no current `evaluate_drop` | ownership_gate.rs:1-10, :1398 (`evaluate`), :375-378, :1648-1653; grep confirms no evaluate_drop/DropOutcome | ✅ |
| UAM/MOVE detectors consume `func.move_records` against `canonical_move` | ownership_gate.rs:746-1053 (rec-loop :813,:909, fact map checks :782,:789,:927,:960, event-origin :842-848,:1049-1053); `:1645,:1667` | ✅ |
| `OwnershipInput` has `type_props`/`canonical`/`canonical_move`, no drop slot | ownership_gate.rs:200-227 (:204,:221,:226); main.rs:814-829 (:815,:822-825,:826-829) | ✅ |
| `TypePropertyMap.is_drop` = canonical classifier candidate; `needs_drop` zero consumers | type_properties.rs:15-21,:128-130; population semantic_arena.rs:974-1049 (scalars `false` :981, Str `true` :990, Void `false` :997, Ref `false` :1004, Pointer `false` :1011, Struct derived :1020-1026, Enum derived :1032-1041, Array/Function/other `true` :1043-1048); grep `needs_drop` consumers → none outside type_properties | ✅ |
| **Invariant risk**: `unresolved()` has `is_drop:false` and `get()` returns it for unregistered types (silent "no drop" default) | type_properties.rs:57-68 (:64), :106-108; `classify()` presence-aware :114-120; `PropertyClass::Unresolved` :71-83 | ✅ — INV-D-I-2 correctly mandates a presence-aware probe |
| Emitter = static LIFO, move-unaware, five sites, return-value excluded; separate static needs-drop rule | arena_to_mir.rs:685-711 (:702-704,:705,:708,:693), :713-726; sites :1179,:2094,:2178,:2300-2304 (:2295-2300 exclusion), :3632 | ✅ |
| `MirMoveRecord` template (place/ty/location/terminal/fact) exists; `MirFunction` lacks `drop_records` | mir.rs:300-327 (:312,:314,:319,:322,:326; INV-OWN-A5 doc :302-308); mir.rs:547-584 (:561 borrows,:564 move_records) | ✅ |
| Carrier is the correct mirror (record never authority) | mir.rs:302-308 ("execution record... never an authority") | ✅ |
| No arena drop channel; drop events are emission-level | grep `drop_facts|drop_fact_ids|DropFact|record_drop|DropKind` in semantic_arena.rs → zero | ✅ |
| Fence classification unchanged (legacy/oracle/defense; INV-SEC-12 stub; no freed-set) | drop_elaboration.rs:28-98,:478-568,:656-660; nll.rs:1287,:1372,:1411,:1533; liveness_advanced.rs:265-271,:274; polonius.rs:1111,:1255; move_tracking.rs:157-169; ownership.rs:905,:1162-1176,:1998,:2070-2128,:2335-2337; ownership_pass.rs:496-498; mir_to_ir.rs:1098-1114,:1220-1229,:1316-1334,:1354-1420; runtime.c:800-805; security_validator.rs:155-160; semantic_arena.rs:339-341,:1811-1825 | ✅ |
| One-MIR / gate-first / verdict handling | main.rs:723,:727 (genesis), :745, :841, :865, :866-870 (assert), :899-936, :945-985, :992-996, :1033-1039, :1066,:1074 | ✅ |
| DBLFREE stays LOCKED; DROP precedes DBLFREE | ownership_gate.rs:141-142 (reason requires drop-fact + CFG exactly-once evidence); DROP-R0/DBLFREE-R0 closure decisions | ✅ |
| No drop obligation/hidden drop machinery in gate | grep in ownership_gate.rs for drop-machinery symbols → only obligation/reason/test surface | ✅ |

---

## Area-by-Area Review (mandatory chain)

### 1. Authority ✅ PASS
Gate-owned obligation, single `evaluate_drop` inside existing `evaluate` dispatch (`:1398`), evidence channel canonical-only (classifier `type_props` + buffer `drop_records` + `func.move_records`/`canonical_move` + shipping CFG). No second gate/pass/authority. Fence invokes the full legacy/cluster list from the closed DROP-R0/DBLFREE-R0 reports, unchanged. ✅

### 2. Invariants ✅ PASS
INV-D-I-1..8 all traceable to DROP-R0/DBLFREE-R0 obligations or invariant-B2 discipline. In particular INV-D-I-2 (presence-aware needs-drop) correctly identifies and nullifies the real risk that `unresolved()` currently yields `is_drop:false` (type_properties.rs:64,:106-108) — an unregistered type must be an evidence gap, never a silent "no drop". INV-D-I-7 (no silent emission change) protects the frozen emitter. ✅

### 3. Evidence ✅ PASS
E-1..E-7 with honest Present/Gap split and the **minimal-transport design**: no new `OwnershipInput` slot — classifier already rides `type_props` (`:204,:815`), schedule rides the gate-visible buffer (`drop_records`) read exactly as `func.move_records` is read today (`:813,:909`). `MirDropRecord` mirrors `MirMoveRecord`; provenance stays optional (`fact: Option<FactId>`, `None` = honest gap, never fabricated). ✅

### 4. Exclusions ✅ PASS
UAD/dangling (NLL), double-free proof (DBLFREE), emitter semantics, destructor effects, field/projection granularity, CLI/diagnostics — all correctly out of DROP-I scope or explicitly deferred. No boundary creep. ✅

### 5. OAD-D-1..7 recommended resolutions ✅ PASS
Each recommendation is evidence-backable and write-side-minimal: promote presence-aware `is_drop` (D-1); carrier records at the five emission sites (D-2); no new transport slot (D-3); static LIFO emission frozen, no flag/partial-move adoption (D-4); Reject on double/moved-drop + missing-drop, UAD out (D-5); `Drop` = deallocation event, destructor registry untouched (D-6); DBLFREE LOCKED until schedule lands (D-7). Deferred items (liveness-as-admission, field granularity) are named, not hidden. ✅

### 6. AC-DROP-I-1..12 ✅ PASS
All 12 criteria concrete and testable against the canonical channel (1:1 record↔emission, one-MIR, exactly-once per path, honest tri-state, fence, write-side orthogonality, DBLFREE-stays-LOCKED, zero-source-edits proof). Style consistent with the closed AC-UAM/BORROW/MOVE series. ✅

### 7. Approval gate + non-scope ✅ PASS
Contract effective only on Lead Approval; OAD-D resolutions authorize nothing in source today; a future implementation WP requires separate explicit Approval with non-fenced-oracle test strategy. Non-scope complete; §14/data-integrity standing of NLL §15 restamp carried correctly (documentation-only, requires explicit authorization, decoupled). ✅

### 8. Citation integrity ✅ PASS (no corrections required)
Every §10 citation re-verified this session against the current tree; no drift found; `main.rs` remains stable vs the NLL-R0/DROP-R0 citation sets; gate line numbers match the current file state (e.g. `:141-142,:565,:813,:909,:1320-1350,:1398,:1648-1653`).

---

## Findings Summary

| # | Area | Status | Finding |
|---|---|---|---|
| 1 | Authority | ✅ PASS | Gate-owned, single `evaluate_drop`, canonical-channel-only, full fence |
| 2 | Invariants | ✅ PASS | INV-D-I-2 correctly blocks the silent `is_drop:false` default for unregistered types |
| 3 | Evidence | ✅ PASS | Minimal-transport (no new slot); `MirDropRecord` mirrors `MirMoveRecord`; honest Gaps |
| 4 | Exclusions | ✅ PASS | UAD/NLL, double-free/DBLFREE, emitter, destructors, granularity all out |
| 5 | OAD-D-1..7 | ✅ PASS | Recommended resolutions evidence-backable and write-side-minimal |
| 6 | AC-DROP-I-1..12 | ✅ PASS | Concrete, canonical-channel-testable, style-consistent |
| 7 | Approval gate / non-scope | ✅ PASS | No window opened; DBLFREE LOCKED; restamp standing carried |
| 8 | Citation integrity | ✅ PASS | Zero corrections; current-tree accurate |

**Coverage finding (informational):** like the R0 phases, this contract is verified by read-only forensics; its AC-DROP-I-12 is a proof of the freeze, not of a detector (no detector exists by design). The most consequential design point endorsed by this review is INV-D-I-2 + OAD-D-1: promoting `is_drop` to canonical authority **requires** killing the current silent `unresolved() → is_drop:false` default — the very risk that would otherwise turn "no drop evidence" into a fabricated no-drop classification. The single best evidence for the carrier approach (OAD-D-2) is that `func.move_records` is already read gate-side today, so `drop_records` adds no new authority pattern.

---

## Team 1 Verdict (single-team role)

**CLOSURE REVIEW PASS (pre-Lead).**

The OGA-DROP-I Contract Work Package satisfies the mandatory chain (Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval) and its 15-section/12-AC structure is consistent with the closed-phase precedent. Every load-bearing citation was re-verified against the frozen working tree; **no corrections were required**, and no source modification, no tests, no cargo run, and no commit were performed during this phase or this review.

The contract recommends: promote a **presence-aware** canonical `is_drop` classifier; carry the drop schedule as `MirDropRecord` records appended at the existing five emission sites; add **no new transport slot**; keep the static LIFO emission frozen; Reject on double/moved-drop and missing-drop; keep `Drop` destructor-effect-free; keep DBLFREE LOCKED — all write-side-orthogonal to the closed UAM/MOVE/BORROW detectors.

Per protocol, the single team does not open implementation during this review, and does not finalize the OAD-D resolutions. **The Lead alone Approves, Amends, or Rejects** each recommended resolution (OAD-D-1..7) and thereby the DROP-I contract; any future detector implementation requires a separate, explicit Lead Approval before an implementation window opens.

(End of review — read-only phase.)