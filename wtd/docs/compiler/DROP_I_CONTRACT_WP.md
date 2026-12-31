# OGA-DROP Implementation (DROP-I) — Contract Work Package

**WP type:** Contract / Decision (read-only). **NOT** an implementation window.
**Author:** Single team (Team 1 dissolved; one remaining team per Lead directive "ستكون فريق واحد").
**Date:** 2026-09-22 (session date).
**Status:** **APPROVED 🔒 by Lead decision (2026-09-22)** — `CONTRACT APPROVED`; OAD-D-1..7 approved with two binding guardrails fixed in `decisions/OWNERSHIP_GATE_DROP_ICONTRACT_APPROVED.md` (G1: presence-aware `is_drop` promotion is scoped to the DROP obligation boundary only — no general `TypePropertyMap` redesign, missing registration ⇒ Unavailable, never silent `is_drop:false`; G2: `drop_records`/`MirDropRecord` are canonical **scheduling** evidence for OGA-DROP only — no evidence jump to DBLFREE, DBLFREE stays LOCKED). Closure Review PASS (`DROP_I_CONTRACT_WP_CLOSURE_REVIEW.md`). **This approval authorizes no source change and opens no implementation window; OGA-DROP-I implementation stays LOCKED.**
**Chain honoring:** `Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval → (Implementation — FUTURE, not here) → Closure Review → STOP.`
**Baseline (frozen):** P0 / P1-A CLOSED / VERIFIED; P1-B CONTRACT APPROVED / implementation track; OGA-NLL-R1 CLOSED / VERIFIED; OGA-DROP-R0 CLOSED / VERIFIED 🔒 (contract-only, drop authority NOT claimed); OGA-DBLFREE-R0 CLOSED / VERIFIED 🔒; **DBLFREE implementation LOCKED 🔒** — unchanged by this WP.
**Phase constraint honored:** READ-ONLY. No `src/` edits, no tests written, no cargo/build/test runs, no commit. All citations below verified by direct Read/Grep/Glob of the working tree (`A:\wtd\wtd`) this session.

---

## 1. Purpose & Lineage

OGA-DROP-R0 (closed/verified) established that **no canonical drop authority and no drop-schedule evidence exist** on the shipping path, and supplied the evidence model, dependency DAG (MOVE→DROP→DBLFREE), fence, and **OAD-D-1..7** left open as future gates. This Work Package converts those gates into **fixed recommended decisions** and defines the **contract a future OGA-DROP detector implementation ("DROP-I") must satisfy** — so that when the Lead later approves an implementation window, the work is fully specified: Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval.

It does **not** implement anything. It does not open DBLFREE (which consumes DROP's schedule only after it exists — `ownership_gate.rs:141-142`) and does not modify any producer.

---

## 2. Authority

1. **The drop detector is a gate-owned obligation of the Ownership Gate.** The Gate is the SOLE production verdict authority (`ownership_gate.rs:1-10`; `OwnershipForward` `:375-378`; pass `name()` "ownership-gate" `:1648-1649`, `PassKind::Validation` `:1653`; run `main.rs:844,:865`). DROP-I introduces exactly one new obligation surface and exactly one new `evaluate_drop` branch inside the existing `evaluate` dispatch (`ownership_gate.rs:1398`) — it does NOT create a second gate, a second pass, or a parallel authority.
2. **The detector's evidence is canonical-channel-only.** It consumes: (a) the canonical needs-drop classifier (Sec. 4.1), (b) the drop-schedule records carried on the shipping MIR buffer (Sec. 4.2), (c) OGA-MOVE's consumption truth (`func.move_records` vs `canonical_move`) exactly as the existing `evaluate_uam`/`evaluate_move` consume it (`ownership_gate.rs:746-1053`, esp. `:813,:909,:927,:960`), and (d) shipping CFG (`mir_cfg.rs:6-28`; run `main.rs:992`; gate-side precedent `ownership_gate.rs:565`).
3. **No second authority, ever.** `drop_elaboration.rs`, `nll.rs` drop helpers (`:1287,:1372,:1411,:1533`), `liveness_advanced::compute_drop_tracking` (`:274`, zero shipping callers), `polonius.rs:1111` (set-based, cannot detect double-drop), `move_tracking.rs:157-169` (exactly-once *seed*, algorithm reference only), `ownership.rs` AST drop bookkeeping (`:905,:1162-1176,:1998,:2070-2128,:2335-2337`), `ownership_pass` oracle (`main.rs:691-717`), and the codegen null-guard (`mir_to_ir.rs:1098-1335,:1354-1420`, `runtime.c:800-805`) stay **fenced**: none may run on the shipping path as a checker, feed a verdict, or be cited as authority in a closure decision.

---

## 3. Invariants (hard rules a DROP-I detector must satisfy)

Each invariant cites the DROP-R0/DBLFREE contracts it formalizes; none is new policy — each is an explicitization of what the closed reports already mandated.

| # | Invariant | Formal statement | Source of obligation |
|---|---|---|---|
| INV-D-I-1 | **Single authority, single buffer** | DROP-I judges the single shipping MIR buffer at gate-first position (`main.rs:865-870`); it never reads a second MIR, never runs post-transform, never reconstructs drops. | DROP-R0 §4; `main.rs:841-870` |
| INV-D-I-2 | **Presence-aware needs-drop** | Any type whose registered property is unknown (`TypePropertyMap::get` → `unresolved()`, `type_properties.rs:106-108`, `:57-68`) may not be classified "no drop"; a drop site on such a type in an emitted schedule is an **evidence gap ⇒ Unavailable**, never a fabricated false. Mirror of invariant B2 / `PropertyClass::Unresolved` (`:71-83`). | B2 discipline (carrier/MOVE); DROP-R0 OAD-D-1 |
| INV-D-I-3 | **Record↔emission 1:1** | Every `Instruction::Drop` emitted by the arena lowering has exactly one carrying record; every carrying record maps to exactly one emitted Drop. The schedule is the emitted schedule, nothing else. | MOVE carrier precedent (INV-OWN-A5, `mir.rs:302-308`), DROP-R0 §5 |
| INV-D-I-4 | **No re-derivation** | DROP-I consumes move consumption truth as given (`func.move_records`, `canonical_move`); it never re-validates move semantics and never synthesizes missing drop records. A missing record ⇒ Unavailable. | DROP-R0 §7-8; no-fabrication ceiling `ownership_gate.rs:22-27,:39-42` |
| INV-D-I-5 | **Exactly-once per owned value per path** | On every feasible CFG path, each owned value is dropped exactly once: a second drop of an already-consumed/dropped value and a never-dropped live value are both violations (within the enforcement boundary, Sec. 5). | DROP-R0 §6 model; DBLFREE reason `ownership_gate.rs:141-142` |
| INV-D-I-6 | **Write-side orthogonality** | Implementing DROP-I must not change `evaluate_uam`/`evaluate_move`/`evaluate_borrow`, the carrier, the arena, or the MIR drop emission semantics (`arena_to_mir.rs:685-711`). Closed detectors stay frozen. | DROP-R0 §8.3 |
| INV-D-I-7 | **No silent behavior change** | Promoting the needs-drop classifier must not silently change which values the shipping emitter drops; any classifier↔emitter disagreement is adjudicated as an evidence gap, not by changing emission. | DROP-R0 §3 note (three ad-hoc rules) |
| INV-D-I-8 | **Honest tri-state** | Missing/unbindable evidence ⇒ Unavailable (never Accept-on-inference); authority-grade violation ⇒ Reject (Failed beats Unavailable, `ownership_gate.rs:22-27`); complete+valid ⇒ Accept. Overall verdict rendered by the single `main.rs:899-936` path. | DROP-R0 §10 |

---

## 4. Evidence Components (needed by DROP-I) and Availability

| # | Evidence component | Needed for | Status today | Design decision (recommended) |
|---|---|---|---|---|
| E-1 | **Canonical needs-drop classifier** | decide which values carry a drop obligation | **Present as data, inert as authority** — `TypePropertyMap.is_drop` populated (`type_properties.rs:15-21,:128-130`; population `semantic_arena.rs:974-1049`: scalars/void/ref/pointer `false`, Str `true`, Struct/Enum derived `:1020-1041`, Array/Function/other `true`), transported to the gate (`OwnershipInput.type_props`, `ownership_gate.rs:204`, `main.rs:815`), but `needs_drop()` has **zero consumers**. The shipping emitter uses a separate static rule (`type_needs_drop_static`, `arena_to_mir.rs:713-726`). | **Promote `is_drop` to canonical (via a presence-aware probe mirroring `classify()`, `type_properties.rs:114-120`) — OAD-D-1.** `need a drop` = registered `is_drop == true`; registered `is_drop == false` = definitive no-drop; **unregistered = Unavailable** (INV-D-I-2). |
| E-2 | **Drop-schedule records (the schedule)** | the object exactly-once reasoning operates on | **GAP** — `MirFunction` has `borrows`/`move_records` (`mir.rs:561,:564`) but **no `drop_records`**. Drops are born only inside the emitter (`arena_to_mir.rs:685-711`; sites `:1179,:2094,:2178,:2300-2304` (return-value excluded `:2295-2300`), `:3632`). | **Add a carrier record `MirDropRecord` on `MirFunction`, appended by `drop_all_active_locals` at each emission site, mirroring `MirMoveRecord` (`mir.rs:300-327`: place, ty, location, terminal, fact)** — OAD-D-2. No arena-side channel needed (drop events are emission-level, absent during `analyze`). |
| E-3 | **Drop provenance (the "drop-fact")** | anchor each record to canonical authority (DBLFREE's reason begs "drop-fact", `ownership_gate.rs:141-142`) | **GAP** — `Instruction::Drop` carries no kind/fact (`mir.rs:354`). | Provenance = the (needs-drop classifier binding + emission `Location`), carried optionally as `fact: Option<FactId>` mirroring `MirMoveRecord.fact` (`mir.rs:326`) — **bound only when an arena-adjacent drop obligation index exists; `None` is an honest gap, never a fabricated binding.** |
| E-4 | **Move consumption truth** | a moved-from value no longer carries a drop obligation *here* | **PRESENT (canonical)** | Consumed as given: `func.move_records` + `canonical_move`, exactly the existing `evaluate_uam`/`evaluate_move` pattern (`ownership_gate.rs:746-1053`; transport `main.rs:826-829`). OGA-MOVE closed/verified. |
| E-5 | **CFG path order** | "exactly once **per path**" | **PRESENT (shipping analysis)** | `MirCfg` (`mir_cfg.rs:6-28`) run on the buffer (`main.rs:992`); gate-side precedent `ownership_gate.rs:565`. |
| E-6 | **Verdict channel** | single tri-state rendering | **PRESENT** | `overall_verdict` (`ownership_gate.rs:645-659`), `no_verdict` (`:1320-1350`), verdict handling (`main.rs:899-936`). |
| E-7 | **Liveness** | drop-after-last-use placement discipline | **PRESENT as analysis** (`LivenessAnalyzer` run `main.rs:993`); evidence-grade admission is **deferred** (OAD-D-5/次级 decision) | Liveness remains an analysis reference for placement review; it is **not** admission evidence in DROP-I v1. |

**Transport conclusion (OAD-D-3, recommended):** **no new `OwnershipInput` slot is required.** The classifier already rides in `type_props` (`:204,:815`); the schedule rides on the gate-visible shipping buffer (`drop_records`), read the same way `func.move_records` is read today (`ownership_gate.rs:813,:909`). This is the minimal write-side surface and keeps the "canonical" tables (borrow/move) semantically intact.

---

## 5. Exclusions (boundary of DROP-I)

1. **Out of scope:** use-after-drop and dangling-on-drop validation (NLL territory — `polonius.rs:1111`, `nll.rs:1533`); double-free *proof* (that is DBLFREE, consuming DROP's schedule); borrow/move/UAM re-derivation; runtime/freed-set proof.
2. **Emitter semantics frozen:** DROP-I does not change what `drop_all_active_locals` emits (static LIFO scope-exit, move-unaware — `arena_to_mir.rs:685-711`). Rust-style `DropStyle`/flag/partial-move elaboration (`drop_elaboration.rs:28-98,:478-568`) is **adopted only for exactly-once reasoning relative to the existing emission**, never as a producer change. Field-projection moves and the codegen `null_moved_place` projection early-return (`mir_to_ir.rs:1354-1360`) are surfaced as documented limitations (ties to DBLFREE OAD-B-3/4), not resolved by DROP-I.
3. **Destructor effects (OAD-D-6, recommended default):** `Instruction::Drop` remains a deallocation event with **no destructor-effect model**; `custom_destructors` (`semantic_arena.rs:339-341,:1811-1825`) stays a name↔destructor registry, unconsumed. No reorder/double-count claims involving destructor side effects.
4. **Enforcement boundary (OAD-D-5, recommended default):** DROP-I Reject set = (a) a `Drop` on a feasible path of an already-consumed value (prior move-out via `move_records` or prior `Drop`) and (b) a live owned value never dropped before scope exit within the static-emission model. Use-after-drop (calling the moved value) is NLL-side and **excluded**.
5. **Non-goals:** no CLI/flag/diagnostic changes for this contract phase; no second MIR; no change to `lib.rs check()`; no modification to UAM/MOVE/BORROW/NLL/DROP closures; no opening of DBLFREE; no restamp of NLL §15 without explicit Lead authorization (item stands as documentation-only).

---

## 6. OAD-D-1..7 — Recommended Resolutions (for Lead Approval)

| OAD | Question | Recommended resolution (this WP) | Consequence if approved |
|---|---|---|---|
| OAD-D-1 | Canonical needs-drop classifier | **Promote `TypePropertyMap.is_drop` to authority via a presence-aware probe** (unregistered ⇒ Unavailable, INV-D-I-2), replacing the three ad-hoc rules (`arena_to_mir.rs:713-726`, `ast_to_mir.rs:6421`, `nll.rs:1287`). Emitter alignment verified at implementation (INV-D-I-7). | E-1 becomes admission-grade; detector decisions are type-proven. |
| OAD-D-2 | Drop-schedule producer | **Carrier records `MirDropRecord` on `MirFunction`** (E-2), appended at the five emission sites by the existing emitter; no arena channel. | E-2 exists with 1:1 record↔emission (INV-D-I-3). |
| OAD-D-3 | Transport slot | **No new `OwnershipInput` slot**; schedule rides on the buffer (`drop_records`), classifier already in `type_props`. | Minimal write-side surface; canonical tables intact. |
| OAD-D-4 | Drop semantics | **Static LIFO scope-exit stays the emission semantic**; flag/partial-move elaboration NOT adopted as a producer. Exactly-once is proven relative to the static emission. | No parity risk; field/projection-move limitations surfaced as Unavailable-style gaps, not silent behavior changes. |
| OAD-D-5 | Enforcement boundary | Reject on (a) double-/moved-drop and (b) missing-drop of live value (static model); UAD/dangling excluded (NLL). | Reject set is authority-grade and canonical-evidence-demonstrable. |
| OAD-D-6 | Destructor representation | `Drop` = deallocation event, no destructor-effect model in DROP-I. | No effect-reorder/double-count claims; `custom_destructors` stays registry-only. |
| OAD-D-7 | Ordering (DBLFREE/NLL) | DBLFREE stays **LOCKED** until DROP-I's schedule lands; NLL keeps its own OAD-1..7 track. DROP-I consumes MOVE throughput only. | Dependency chain MOVE→DROP→DBLFREE preserved; no auto-open. |

**Deferred (explicit, not hidden):** liveness as admission evidence and field-precision granularity (whole-place vs field `Place` for the exactly-once proof) are resolved at implementation design under the approved E-2 record structure — flagged as the OAD-D-5/次级 items above, not silently defaulted.

---

## 7. Acceptance Criteria AC-DROP-I-1..12 (for the future implementation WP)

| # | Criterion |
|---|---|
| AC-DROP-I-1 | Canonical needs-drop authority is exactly the presence-aware `is_drop` probe; unregistered type ⇒ Unavailable, never fabricated no-drop |
| AC-DROP-I-2 | `drop_records` carrier exists on the shipping buffer with 1:1 record↔emission, mirroring `MirMoveRecord` (place, ty, location, optional `fact`) |
| AC-DROP-I-3 | Detector judges the single shipping MIR at gate-first position (`main.rs:865-870`); one-MIR asserted; no second MIR consumed |
| AC-DROP-I-4 | Move consumption truth consumed as given (`func.move_records` + `canonical_move`), never re-derived; a moved-from value's drop in the same function is not counted |
| AC-DROP-I-5 | Exactly-once per owned value per CFG path proven over E-2 + E-4 + E-5; double-drop and missing-drop of live values both detected within the Sec. 5 boundary |
| AC-DROP-I-6 | Missing/unbindable evidence ⇒ Unavailable (honest ceiling, `ownership_gate.rs:22-27,:39-42`); no Accept-on-inference |
| AC-DROP-I-7 | Authority-grade violation ⇒ Reject; Failed beats Unavailable; single verdict path (`main.rs:899-936`) |
| AC-DROP-I-8 | Emitter behavior unchanged (`arena_to_mir.rs:685-711` untouched); classifier↔emitter disagreement adjudicated as gap, never silent emission change |
| AC-DROP-I-9 | Legacy/oracle/dormant drop machinery and codegen/runtime null-guard never authority; fence invariant held |
| AC-DROP-I-10 | UAM/MOVE/BORROW verdict paths + carrier + closed detectors unchanged (write-side orthogonality) |
| AC-DROP-I-11 | DBLFREE remains LOCKED by this WP; the report evidences the MOVE→DROP→DBLFREE ordering, not an opening |
| AC-DROP-I-12 | The contract phase performed zero source edits / tests / cargo runs / commits (read-only proof of the freeze) |

---

## 8. Approval Gate (Lead)

This contract takes effect **only on Lead Approval**. On approval:
- OAD-D-1..7 recommended resolutions become binding decisions for the **future** implementation WP (they authorize *nothing* in source today, and they do not open an implementation window).
- The future DROP-I implementation WP requires a **separate, explicit Approval** (per the mandatory chain) with a dedicated test/regression strategy that does NOT depend on fenced engines for expected values except as differential oracles.

If the Lead **amends** any OAD-D item, the amendment is recorded here (versioned) before any further step.

---

## 9. Explicit Non-Scope (of this WP)

- No source modification of any kind; no cargo/build/test; no commit.
- No implementation of the detector, no `evaluate_drop`/`DropOutcome`, no new type/pass/CLI.
- No change to the emitter, MIR, carrier, arena, gate verdict logic, or any closed detector.
- No opening of DBLFREE or NLL work.
- No production drop authority is claimed by this WP.
- **Data-integrity note (unchanged standing, Lead-ruled):** NLL report §15 source-index staleness is documentation-maintenance-only, decoupled from every closure including DBLFREE-R0, and requires explicit Lead authorization to restamp (read-only). This WP does not modify any NLL deliverable.

---

## 10. Source Line Evidence (index of claims in this WP)

- **Gate & authority:** `ownership_gate.rs:1-10` (sole authority), `:22-27,:39-42` (no-fabrication ceiling / Failed precedence / honest Unavailable), `:200-227` (`OwnershipInput`: `type_props` `:204`, `canonical` `:221`, `canonical_move` `:226`; **no drop slot**), `:375-378` (`OwnershipForward`), `:564` n/a, `:645-659` (`overall_verdict`), `:746-1053` (UAM/MOVE consume `func.move_records` vs `canonical_move` — `:813,:909,:927,:960`), `:1320-1350` (`no_verdict`; `oracle_consulted false` `:1347`), `:1398` (`evaluate` dispatch), `:141-142` (`DOUBLE_FREE_UNAVAILABLE_REASON`), `:1619`, `:1648-1653` (pass identity), `:565` (`func.build_cfg()` gate-site precedent). Gate file grep for drop machinery beyond the obligation/reason/test surface: zero.
- **Driver / one-MIR:** `main.rs:565-569,:591,:635,:644-646,:655-658,:661-663` (front-end), `:723,:727` (ArenaToMir genesis), `:745` (shipping buffer), `:803-832` (transport; `type_props` `:815`, `canonical` `:822-825`, `canonical_move` `:826-829`), `:841` (`shipping_mir_ptr`), `:842-852` (registration/context), `:865` (gate first), `:866-870` (one-MIR assert), `:899-936` (verdict handling), `:945-985` (in-place passes), `:992-996` (analyses incl. Cfg `:992`, Liveness `:993`), `:1033-1039` (codegen), `:1066,:1074`. `ast_to_mir` chain (`certification.rs:464`, `ast_to_mir.rs:584-635`) NOT shipping.
- **Classifier (needs-drop):** `type_properties.rs:15-21` (`is_drop` field), `:25-33` (`copy_type`: `is_drop:false`), `:36-44` (`move_type`: `is_drop:true`), `:47-55` (`zero_sized`: `is_drop:false`), `:57-68` (`unresolved`: `is_drop:false` — **the silent-false risk this WP kills with INV-D-I-2**), `:71-83` (`PropertyClass` tri-state), `:106-108` (`get` → `unresolved()` for unregistered), `:114-120` (`classify` presence-aware), `:128-130` (`needs_drop`; **zero consumers**). Population: `semantic_arena.rs:974-1049` (scalars `false` `:981`; Str `true` `:990`; Void `false` `:997`; Ref `false` `:1004`; Pointer `false` `:1011`; Struct derived `:1020-1026`; Enum derived `:1032-1041`; Array/Function/other `true` `:1043-1048`).
- **Schedule/carrier template:** `mir.rs:300-327` (`MirMoveRecord`: place `:312`, ty `:314`, location `:319`, terminal `:322`, `fact: Option<FactId>` `:326`), `:346-355` (`Instruction`; `Drop(Place)` `:354` no kind), `:547-584` (`MirFunction`: `borrows` `:561`, `move_records` `:564`; **no `drop_records`**). `mir.rs:302-308` (INV-OWN-A5: records are execution records, never authority).
- **Emitter (frozen):** `arena_to_mir.rs:685-711` (`drop_all_active_locals`: static check `:702-704`, `Instruction::Drop` `:705`, `StorageDead` `:708`, reverse/LIFO `:693`); `:713-726` (`type_needs_drop_static`); sites `:1179,:2094,:2178,:2300-2304` (return-value excluded `:2295-2300`), `:3632`.
- **Fence (legacy/oracle/defense — unchanged from DROP-R0/DBLFREE-R0):** `drop_elaboration.rs:28-98,:478-568,:656-660` (legacy-only `ast_to_mir.rs:587,:619`; `borrow_check.rs:889-890`); `nll.rs:1287,:1372,:1411,:1533`; `liveness_advanced.rs:265-271,:274` (zero shipping callers), `:306-318`; `polonius.rs:617-621,:1111,:1255`; `move_tracking.rs:73,:104,:157-169` (exactly-once seed, algorithm reference only); `ownership.rs:905,:1096-1209,:1601-1602,:1998,:2070-2128,:2335-2337`; `ownership_pass.rs:496-498` (advisory oracle; `main.rs:691-717`); `mir_to_ir.rs:1098-1114,:1220-1229,:1316-1334,:1354-1420` + `runtime.c:800-805` (defense-in-depth, no freed-set); `security_validator.rs:155-160` (INV-SEC-12 stub). Destructor registry `semantic_arena.rs:339-341,:1811-1825`.
- **Ordering:** `ownership_gate.rs:141-142` (DBLFREE reason requires DROP's "drop-fact + CFG exactly-once-drop evidence"). `MOVE → DROP → DBLFREE` DAG ratified by DROP-R0/DBLFREE-R0 closure decisions.

---

*End of OGA-DROP-I Contract Work Package. Nothing beyond reading was performed during this phase. Status stamped by Lead decision 2026-09-22: **APPROVED 🔒 (contract only)** — OAD-D-1..7 approved with guardrails G1/G2; OGA-DROP-I implementation and DBLFREE remain **LOCKED**.*