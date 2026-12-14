# OGA-DROP-I — Implementation Evidence Report (R0)

> Status: **CLOSED / VERIFIED / FROZEN 🔒** — official closure ruling by the
> Lead (2026-09-23): "OGA-DROP-I = CLOSED / VERIFIED / FROZEN", no Correction
> WP required. Command: **STOP** — no additional implementation, no
> remediation, no DROP-I modification, no P1-B/NLL change, DBLFREE stays
> LOCKED (not auto-opened; its required DROP scheduling evidence is now
> present and frozen, making it the natural next candidate when work resumes).
> Implemented against the sole authority `docs/compiler/DROP_I_CONTRACT_WP.md`
> (execution order explicitly: `AUTHORIZE IMPLEMENTATION — OGA-DROP-I`).
> Toolchain: GNU (`A:\wtd\wtd\w64devkit\bin` on PATH), `--offline`.

---

## 1. WP Scope — fixed BEFORE any code (per contract + user verbatim intent)

| Item | Content |
|---|---|
| **WP name** | OGA-DROP-I Implementation WP |
| **Sole authority** | `docs/compiler/DROP_I_CONTRACT_WP.md` (frozen) |
| **In scope** | `MirDropRecord` as canonical scheduling evidence on MIR, bound 1:1 to the drop-issuance sites of the shipping Arena→MIR emitter; `is_drop` made presence-aware (tri-state) WITHIN the OGA-DROP boundary only; exactly ONE computed OGA-DROP obligation inside the EXISTING `OwnershipForward::evaluate`; `drop_records` = scheduling evidence ONLY; live AC-DROP-I-1..12 / INV-D-I-1..8 evidence + byte/source-level delta report, then **STOP** |
| **Forbidden (contract)** | second gate / new authority; LIFO drop emitter semantic change (carrier-only append); DBLFREE / exactly-once-at-CFG / double-free proof; P1-B / canonical / OGA-NLL region changes; `drop_records` as DBLFREE evidence; any remediation outside the contract |
| **Guardrails** | G1 — presence-aware `is_drop` scoped to the DROP boundary, no `TypePropertyMap` redesign, missing registration ⇒ Unavailable; G2 — `drop_records` / `MirDropRecord` are OGA-DROP scheduling evidence only, never DBLFREE (LOCKED) |
| **Acceptance (live)** | AC-DROP-I-1..12 (contract §14) + INV-D-I-1..8 (contract §13), all demonstrated live over the golden drive |
| **Stopping rule** | evidence report submitted → **STOP** for closure review |

## 2. Deliverables — byte/source-level delta (implemented)

### 2.1 `src/mir.rs` — the canonical scheduling evidence type
- `MirDropRecord` struct (:342-358), mirroring `MirMoveRecord`:
  `place / ty / location / terminal / fact: Option<FactId>`. Docs cite
  OAD-D-2 / INV-D-I-1 and guardrail G2 (never DBLFREE evidence; `fact`
  reserved handle, `None` = honest gap, E-3).
- `MirFunction.drop_records: Vec<MirDropRecord>` (:599), initialized
  `drop_records: Vec::new()` in `MirFunction::new` (:693). A plain `Vec`
  channel — empty when no drops, NEVER silently absent.

### 2.2 `src/arena_to_mir.rs` — the carrier (sole drop-issuance wiring)
- `drop_all_active_locals` (:685-723): at the single point it pushes
  `Instruction::Drop(Place::local_only(local_id))`, it appends the matching
  `MirDropRecord { place, ty: decl.ty, location { block, statement:
  drop_statement }, terminal: false, fact: None }` (:707-717). The statement
  index is captured BEFORE the push — the record points at the exact emitted
  instruction. Carrier-only append: the LIFO sweep, its order and every
  emitted `Drop` instruction are byte-unchanged (E-4).
- This single site serves all five shipping sweep emitters
  (:1191/:2106/:2190/:2312/:3644 — terminal sweeps + the returned-value
  sweep whose `val`/`exclude` moves the host out of the carrier). The legacy
  `ast_to_mir.rs` emitter (:6437) is untouched and is NOT shipping.

### 2.3 `src/type_properties.rs` — presence-aware tri-state classifier (E-1)
- `DropClass { Drop, NoDrop, Unresolved }` (:85-103). Doc pins guardrail G1:
  only `need_drop` may drive Drop classes in authority consumers; absence of a
  registration is NEVER fabricated into `NoDrop`.
- `TypePropertyMap::need_drop(type_id) -> DropClass` (:152-171): registered
  `is_drop` → `Drop`; registered non-drop → `NoDrop`; unregistered OR the
  explicit all-false `unresolved()` sentinel → `Unresolved` (evidence gap).
  The legacy bool `needs_drop` and the Move-axis `classify` are untouched
  (closed tracks; G1 — no redesign).

### 2.4 `src/ownership_gate.rs` — the ONE obligation, inside the existing gate
- Module doc table (:35-40): OGA-DROP row upgraded to
  `Satisfied / Failed / Unavailable` with the authority-grade source;
  DBLFREE row stays `NOT IMPLEMENTED`; the WP-R1 correction note preserved.
- `pub const` codes: `OGA_DROP_RECORD_GAP` / `OGA_DROP_UNRESOLVED` /
  `OGA_DROP_CLASS_DISAGREE` / `OGA_DROP_DOUBLE_DROP` / `OGA_DROP_MISSING_DROP`
  (:157-173).
- `DropOutcome { verdict, sites_checked, gap_count, violation_count,
  locations, diagnostics }` (:513).
- `effective_drop_location` (:613) — terminal re-anchor mirroring the
  `MirMoveRecord` rule; `collect_emitted_drops` (:671) — every
  `Instruction::Drop`.
- `evaluate_drop(&self, mir_functions) -> DropOutcome` (:1549), per function:
  1. **1:1 schedule↔emission audit (INV-D-I-3)**: every emitted Drop must be
     served by exactly one record at the same re-anchored (block, statement,
     place); an orphan on either side is `OGA_DROP_RECORD_GAP` → Unavailable.
  2. **Classifier (E-1 / INV-D-I-2, INV-D-I-7)**: per record
     `need_drop(rec.ty.0)` — Drop → site counted; NoDrop → emitter/classifier
     disagreement gap (`OGA_DROP_CLASS_DISAGREE`); Unresolved →
     `OGA_DROP_UNRESOLVED` gap.
  3. **Exactly-once (AC-DROP-I-5 / OAD-D-5a)**: same-block, statement-ordered,
     same-place second drop WITHOUT an intervening `Assign` reinit of that
     place → `OGA_DROP_DOUBLE_DROP` violation → Failed.
  4. **Missing-drop (AC-DROP-I-5 / OAD-D-5b)**: a local registered `is_drop`
     dropped nowhere, moved nowhere, and with NO emitted Drop for its place →
     `OGA_DROP_MISSING_DROP` violation → Failed. An emitted-but-unscheduled
     value is a scheduling gap (Unavailable), never a missing value.
  - Status: violations → Failed; else gaps → Unavailable; else Satisfied.
  - **Move-consumed values are NOT counter-evidence (AC-DROP-I-4 / INV-D-I-6)**:
    the emitter's universal, move-unaware LIFO still drops a moved-from value
    later — legitimate; a record covers it, so no missing / double drop.
- **Wiring (step 2g)**: `drop_ev = self.evaluate_drop(mir_functions)` (:2054);
  `owned_obligations(prov, uam, mov, bor, nll, drop_ev.verdict)` (:2079) — the
  literal `unavailable_obligation(OGA_DROP, …)` seam is GONE; diagnostics
  `extend(drop_ev.diagnostics)` (:2089); report fields destructured
  (:2097-2100). `no_verdict` (:1797) and the main `GateReport` construction
  fill the four new fields (`drop_sites_checked`, `drop_gap_count`,
  `drop_violation_count`, `drop_locations`, :415-422).
- **Seam updates (3, required by design)**: `contract_12_obligation_surface`
  (now asserts DROP Satisfied-vacuous + DBLFREE the single Unavailable),
  `pristine_fixture_never_fabricates_accept` (Unavailable count 2 → 1),
  `ac_nll_satisfied_does_not_imply_overall_accept` (DROP Satisfied, cap set by
  DBLFREE). Struct-literal MirFunction sites fixed with `drop_records: vec![]`
  in `src/alias_analysis.rs` (:109/:147), `src/mir_cfg.rs` (:357),
  `src/mir_canonicalize.rs` (:579) — all `#[cfg(test)]`.
- **Battery (11 tests, new)**: fixtures `DROP_SIMPLE` / `DROP_TWO` /
  `UAM_CLEAN` / `UAM_RETURN_HOST` + surgical corruptions —
  `ac_drop_i_1_2_inv_1_record_structure…`, `ac_drop_i_3_…_1to1`,
  `ac_drop_i_4_…_moved_from…`, `ac_drop_i_5_…_double_drop_rejects`,
  `ac_drop_i_5b_…_missing_drop_rejects`, `ac_drop_i_6_i_…unresolved…`,
  `ac_drop_i_6_ii_…gap_both_directions…`, `ac_drop_i_6_iii_…class_disagree…`,
  `ac_drop_i_7_…probe_direct_tristate`, `ac_drop_i_8_…lifo…`*,
  `ac_drop_i_9_10_single_obligation_slot_single_gate`,
  `inv_d_i_4_per_path_exactly_once_bounded_to_emission`.

### 2.5 Two findings fixed DURING test writing (honest deltas, in-scope)
1. **`need_drop` all-false sentinel**: an explicit
   `TypeProperties::unresolved()` registration must be `Unresolved`, NOT
   `NoDrop` — `unresolved()` is the all-false sentinel with no concrete
   property asserted (INV-D-I-2, G1). Locked by a probe test.
2. **Missing-drop vs 1:1-gap disjunction**: a value whose Drop **is emitted**
   but whose record is absent is a *scheduling* gap (Unavailable), NOT a
   missing value (Failed) — the two conditions are disjoint. Locked by
   `ac_drop_i_6_ii` (both directions).

## 3. Live Evidence (all captured `--offline`, GNU build, 2026-09-23)

| # | Evidence | Command | Result |
|---|---|---|---|
| E1 | Legal anchor (compile + linkage) | `cargo check --offline` | **EXIT 0** |
| E2 | OGA-DROP gate-level battery (AC-DROP-I-1..12 + INV-D-I-1..8) | `cargo test --offline --lib ac_drop_i_` | **11 passed / 0 failed** |
| E3a | Full gate suite incl. the 3 updated seam tests | `cargo test --offline --lib ownership_gate` | **65 passed / 0 failed** |
| E3b | Empty-channel (AC-DROP-I-2), moved-from exemption (AC-4), per-path exactly-once lemma (INV-4), carrier-only LIFO (AC-8) | same battery | **ok** (see §4) |
| E4 | Frozen-baseline integrity (P1-B engine / NLL / edge suites) | `--lib detector_nll`, `--lib dataflow`, `--test ownership_type_safety`, `--test ownership_edge_cases` | **7/7, 15/15, 32/32, 32/32** |
| E5 | Carrier regions (mir / arena_to_mir / drop_elaboration) | `--lib mir`, `--lib arena_to_mir`, `--lib drop_elaboration` | **275/275, 105/105, 17/17** |
| E6 | Carrier-only check (record count == emitted count; no semantic change) | battery `ac_drop_i_3` / `ac_drop_i_8` | **ok** |

## 4. Acceptance — AC-DROP-I-1..12 / INV-D-I-1..8 → live tests

| # | Contract item | Where demonstrated |
|---|---|---|
| AC-DROP-I-1 | record structure + names the emitted site | `ac_drop_i_1_2…structure` |
| AC-DROP-I-2 | `Vec` channel, empty never absent | `ac_drop_i_1_2` + pristine asserts |
| AC-DROP-I-3 | 1:1 count + statement-order line-up | `ac_drop_i_3` |
| AC-DROP-I-4 | moved-from (and returned) drop not counted | `ac_drop_i_4` (UAM_CLEAN, UAM_RETURN_HOST) |
| AC-DROP-I-5 | exactly-once: double ⇒ Reject; missing ⇒ Reject | `ac_drop_i_5`, `ac_drop_i_5b` |
| AC-DROP-I-6 | Unavailable conditions i/ii/iii (unresolved / 1:1 gap both directions / class disagree) | `ac_drop_i_6_i`, `ac_drop_i_6_ii`, `ac_drop_i_6_iii` |
| AC-DROP-I-7 | presence-aware tri-state probe | `ac_drop_i_7` |
| AC-DROP-I-8 | carrier-only; LIFO preserved | `ac_drop_i_8` |
| AC-DROP-I-9 | exactly ONE obligation slot | `ac_drop_i_9_10` |
| AC-DROP-I-10 | single existing gate, no second authority | `ac_drop_i_9_10` |
| AC-DROP-I-11 | verdict precedence Failed > Unavailable > Accept | `ac_drop_i_5/5b` (+`overall_verdict` equality) |
| AC-DROP-I-12 | verdict == pure decision over own surface | all battery asserts `report.verdict == overall_verdict(…)` |
| INV-D-I-1 | mirrors MirMoveRecord | `ac_drop_i_1_2` |
| INV-D-I-2 | unregistered / unknown ⇒ gap | `ac_drop_i_6_i`, `ac_drop_i_7` |
| INV-D-I-3 | 1:1 both directions | `ac_drop_i_3`, `ac_drop_i_6_ii` |
| INV-D-I-4 | exactly-once bounded to emission (per-path terminal sweep) | `inv_d_i_4` |
| INV-D-I-5 | same-block double-drop ⇒ Reject | `ac_drop_i_5` |
| INV-D-I-6 | moved-from not missing | `ac_drop_i_4` |
| INV-D-I-7 | classifier disagreement surfaced | `ac_drop_i_6_iii` |
| INV-D-I-8 | precise reasons, no fabricated Accept | gap/violation tests assert non-empty reason + `verdict != Accept` |

## 5. Honest limitations (claim boundaries — by design, in contract)

- `drop_records` cover the **shipping Arena→MIR carrier only**; the
  legacy `ast_to_mir` emitter has no records and is not shipping.
- `fact: None` is a reserved handle — scheduling evidence carries no canonical
  fact binding yet (E-3 honest gap), which does not block OGA-DROP (no
  canonical-table dependency).
- Missing-drop uses the **static-emission model**: every shipping function's
  per-path terminal sweep drops every live needs-drop local, backed by the
  previously-established lemma (each shipping top-level function ends in a
  terminal sweep / return block); return-excluded values are covered by their
  terminal move record.
- Cross-block / CFG-level exactly-once and double-free are **DBLFREE's
  territory (LOCKED)** — G2; the detector never reaches there.
- `classify` (Move axis) and `needs_drop` (bool) are untouched: closed tracks
  / G1. Only the NEW `need_drop` probe is promotion-scoped to OGA-DROP.

## 6. Status Update

| Item | Status |
|---|---|
| P0 / P1-A / P1-B · OGA-NLL-R1 | CLOSED / VERIFIED 🔒 (unchanged) |
| OGA-DROP-R0 | CLOSED / VERIFIED 🔒 (contract authority) |
| **OGA-DROP-I** | **CLOSED / VERIFIED / FROZEN 🔒** (official closure, 2026-09-23) |
| DBLFREE | 🔒 LOCKED — evidence prerequisite (DROP scheduling) now present & frozen; natural next candidate when work resumes, NOT auto-opened |

**STOPPED (official).** No commit, no DBLFREE work, no remediation, no new track.