# OGA-UAM MOVE CARRIER — PRODUCER CONTRACT + EVIDENCE DESIGN (R0)

Date: 2026-09-20
Status: **DESIGN-ONLY / READ-ONLY — PASS WITH MANDATORY CORRECTIONS (Team 1, 2026-09-20); mandatory amendments C1–C6 applied; NOT an implementation authorization**
Phase: Producer Contract + Evidence Design — DESIGN-ONLY / READ-ONLY
Basis (the ONLY accepted UAM reference):
- `OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md` (**PASS / ACCEPTED / FROZEN** — lead decision 2026-09-20; amendments A–E embedded at §2, §5, §7, §11, §12).
- `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (**FROZEN**)
- `OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md` (**FROZEN**)
- `OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md` (**ACCEPTED / FROZEN**)
Location: `docs/compiler/decisions/`

This document defines the **contract the `arena_to_mir.rs` move-carrier must satisfy** so that, at a FUTURE, separately-authorized execution, the shipping MIR can carry genuine semantic move events into a `move_facts`-grade evidence surface. It is a design artifact, not a change. `arena_to_mir.rs` and `semantic_arena.rs` remain **frozen producers** for every purpose; nothing here permits editing them. No code, no cargo, no tests, no xtask, no commit.

> **Identity note (lead ruling):** this document is **not** a substitute for the accepted UAM contract, and its content is **not** mixed into the accepted version. It is a downstream producer contract feeding the accepted UAM contract only.

---

## 0. Purpose and boundary

The accepted UAM contract is unambiguous: OGA-UAM today has **ZERO authority-grade evidence source** (`AND_EVIDENCE §1`, `:43-47`); the only honest verdict is `Unavailable` (`:147`, `:235`, `:249`; `--force` neutral — AC-UAM-5). A UAM verdict may become `Satisfied`/`Failed` only on a canonical `move_facts` table (`AC-UAM-1`: FactId-keyed, `borrow_facts`-shaped, `semantic_arena.rs:270,3022-3023,3036`) — and the facts must be representable on the **existing shipping MIR** (`AND_EVIDENCE §4`).

The move carrier is the producer-side enabler of that table. It governs **what** `arena_to_mir` must emit so the move-fact pass (future, separately authorized) can materialize records from the shipping MIR — **not** the detector, **not** the fact table itself.

Boundaries (unchanged, hard):
- OGA-UAM remains `Unavailable` **until BOTH** carrier verification (§12) AND detector verification (accepted `AC-UAM-1..7`) succeed. Either alone is insufficient; this is explicit, not implied.
- MOVE / NLL / BORROW / DROP / DBLFREE stay **LOCKED**. This contract opens nothing.
- M7–M9, RES-6 stay **LOCKED**.
- No relabeling of `OwnershipPass` / `moved_fields` (`ownership_pass.rs:36,143,810`) as authority — that surface is oracle/legacy and must NEVER back a gate verdict (`AND_EVIDENCE §1`, `:40`).

---

## 1. The contract pipeline (lead-approved shape)

```
Semantic move event (Shahin semantics — accepted AND_EVIDENCE §2/§4)
       │
       ▼
TypePropertyMap.is_copy   (SOLE authority — accepted AND_EVIDENCE §6)
       │
   ┌───┴────┐
   │        │
 Copy      Move
   │        │
   ▼        ▼
Operand::Copy   Operand::Move          ──≥ arena_to_mir emission contract (§3/§4)
                  │
                  ▼
          move-fact materialization     (FUTURE, separately authorized — accepted
            (FactId + place + type_id     AC-UAM-1; borrow_facts shape)
             + span + node)
                  │
                  ▼
               OGA-UAM                   (accepted AND_EVIDENCE contract)
```

This document governs the **left half** (emission). The fact-materialization pass and OGA-UAM verdict are governed by the accepted contract and by future lead orders.

---

## 2. What is a semantic move event that MUST reach MIR

A **semantic move event** is a Shahin language event in which **ownership of a non-Copy value leaves its source place** — the source is consumed and the destination takes ownership. Grounding: `AND_EVIDENCE §2/§4` — the move-out is `Operand::Move(type_id, place)` / `Rvalue::Use(..)` consuming a place, and **must** be materializable into a `move_fact`-grade record (place + type_id + span + node).

**Classes that ARE semantic moves (the carrier must emit `Operand::Move`):**
- **E1 — value-passing bind:** `X = Y` where `Y` is non-Copy and its value passes once (ownership transfer into a fresh owner).
- **E2 — field re-parenting (partial move):** `X.f = Y.g` (or `X.g = Y`) for a non-Copy field — the field's value transfers to another owner (partial-move rules §5).
- **E3 — argument/return ownership transfer:** passing/returning a non-Copy value where callee or return takes ownership.
- **E4 — receiver-by-ownership:** consuming a value as a receiver/operand whose semantics consume it.

**Classes that are NOT moves — the carrier MUST NOT emit `Operand::Move`:**
- **N1 — Copy-type reads:** `TypePropertyMap.is_copy == true` ⇒ `Operand::Copy`, never Move (sole authority §4).
- **N2 — reinit / assignment store:** writing a place re-establishes it (`Init`/`Reinit` in accepted §4.2-4.3) — a store, not a move-out.
- **N3 — drop / `StorageDead`:** end-of-live deinitialization is a SEPARATE class (`AND_EVIDENCE` §2 negative space; `needs_drop` deferred to OGA-DROP, `type_properties.rs:88`). **Never** re-cast as `Operand::Move`.
- **N4 — reads that do not consume the source:** borrows, field reads for projection of value, method/operand reads kept in place, tag/discriminant loads.
- **N5 — compiler-internal chassis:** temporaries, glue, tag locals that Rust semantics would lower as a load/copy, not a move-out of user storage.

The single controlling sentence:

> **`Operand::Move` is emitted if and only if a non-Copy value's ownership actually leaves its source place as a Shahin semantic transfer (E1–E4). Everything else is Copy or nothing — never a Move.**

**The move itself reads its source** (`AND_EVIDENCE §2` clarification): that read is part of the transfer event (a move, not a UAM); only a **later, distinct read of the same place identity** after the MoveOut is a UAM candidate. The carrier does not silence or mark that later read — it only materializes the move; the detector (future) pinpoints the later use.

---

## 3. When lowering is `Operand::Move` and when it stays `Operand::Copy`

The lowering decision for a value-consuming use of a place `p` with type `T`:

| Condition | Lowering |
|---|---|
| `T` resolved AND `TypePropertyMap.is_copy(T)` == true | **`Operand::Copy`** (never Move — even if the use consumes the value) |
| `T` resolved AND `is_copy(T)` == false AND an E1–E4 transfer occurs | **`Operand::Move`** |
| `T` resolved AND `is_copy(T)` == false AND no E1–E4 transfer (borrow/metadate-only read) | **`Copy`/non-transfer** (no Move) |
| `T` **unresolvable** on the canonical map (presence probe below fails) | **NO guess.** Keep the current `Copy` lowering AND record the site in a carrier-quality notice, so the fact pass can decline (`Unavailable`) for that place — never a fabricated Move, never a silent Copy on a possibly-non-Copy type, never treated as a proven non-move |

The discriminator is a **pure function of the canonical `TypePropertyMap`** — never of the surrounding source text shape alone. A move appears in MIR **only when** type is non-Copy (T1) **and** ownership leaves (T2..T4).

**Presence probe (C2, mandatory):** `TypePropertyMap::get()` (`type_properties.rs:78-80`) is **NOT** a presence proof — for unregistered `type_id`s it synthesizes `move_type()` defaults and hides absence. "Unresolvable" must be decided by a dedicated presence probe: registry membership via `TypePropertyMap::iter()` (`type_properties.rs:92-95`) today, or an equivalent `contains`/`get_registered` accessor added at execution time as a tracked API change. **Unresolved sites never vanish silently:** they are recorded as carrier-quality notices and become **fact-pass completeness evidence** — the fact pass treats them as `Unavailable`-forcing gaps for those places (coherent with accepted `AC-UAM-1`), never as silent success.

---

## 4. Sole authority for Copy/Move: `TypePropertyMap.is_copy`

- The only legal distinguisher for **Copy/Move classification** is the canonical `TypePropertyMap` carried into the gate (`AND_EVIDENCE §6`; `type_properties.rs:12,83-84`). No oracle, no heuristic, no type-name guessing, no hardcoded name list, no second registry **for the Copy/Move decision** (**C1**).
- **Scope of the no-hardcoded-tables ban (C1):** it applies to the **Copy/Move discrimination only**. In particular, `arena_to_mir.rs:643-645` (`type_needs_drop_static`, a static match over `ShahinType`) is a **drop-emission** decision — outside the UAM carrier contract's scope and the property of the (currently LOCKED) OGA-DROP obligation. The carrier neither modifies it nor treats it as a Copy/Move source; its existence does not contravene this §4.
- The MIR operand already carries the required `type_id` (`arena_to_mir.rs:625,702` per `AND_EVIDENCE §1`/`§11`): the fused `Operand::Copy(TypeId, Place)` / `Operand::Move(TypeId, Place)` in shipping MIR. The carrier's job is to make the **kind** faithful to the authoritative decision — the `type_id` is the witness the fact pass and the gate re-check against the map.
- The `Operand::Copy` label in MIR is used **only** as a differential/consistency check against the map (`AND_EVIDENCE §6` "consistency check only, never a verdict input"). It is never a decision input.
- **Unresolved types** ⇒ carrier declines by the presence probe (C2; table §3), keeping the gate's `Unavailable` honest rather than risking false Accept/Reject.

---

## 5. Partial moves and MovePath

In the accepted model, a place is `SymbolId` + projection chain (`AND_EVIDENCE §3`); moving a projection `p.f` marks `p.f`, **not** whole `p` (`AND_EVIDENCE §3,§5`). The producer's obligations:

- **Emit the exact full place being transferred** — `Operand::Move(type_id, p.f)` as `p`'s local + `f`-projection — never a synthesized whole-struct `Move` when only a field transfers, never a staged per-field sequence when the whole struct transfers, and never a `Move` of a **Copy** field (T1 short-circuit).
- **MovePath consistency** (`move_tracking.rs` path structures, matching place identity + projections): the emitted move's path must equal the semantic field path **under the C3 identity mapping (§7)**, parent `p` becomes partially moved; siblings `p.g` stay live (`AND_EVIDENCE §5` reading rule).
- **Reading rule (accepted `AND_EVIDENCE §5`, correction C):** use of a place `P` is a UAM candidate iff the moved path equals `P` **or `P` is an ancestor of the moved path** (whole-place read of a partially-moved aggregate). A non-moved sibling `p.g` stays valid. The carrier does **not** decide verdicts — it must only emit field-exact moves so the future fact pass can apply this rule.
- **No healing:** after `p.f` moved, the carrier must not re-steal or re-mark siblings.

---

## 6. Prohibitions — Drop / StorageDead → Move

The carrier MUST NOT, under any circumstance:
1. Re-cast a `Drop(place)` or `StorageDead(local)` event as `Operand::Move` (class N3; these belong to OGA-DROP / OGA-NLL — both LOCKED).
2. Emit a `Move` for a Copy-type place (T1 short-circuit).
3. Emit a `Move` for a borrow, metadate-only read, tag/discriminant load, or linearization/temporary chassis (N4/N5).
4. Emit `Move` to "repair" missing dataflow or to make downstream analyses "see more" — the carrier is a faithful projection of Shahin semantics, not a tuning knob.
5. Emit `Move` on an unresolvable type (decline pathway, §3).

These five are greppable in review: each emitted `Operand::Move(` in stage-runs must be justifiable by exactly one E1–E4 class and the authoritative type decision.

---

## 7. Source identity: semantic expression → MIR place

Every emitted move must be traceable 1:1 to the **resolved place of the source expression** (the same binding that carried its `type_id`), per the accepted model's place identity = `SymbolId` + projection chain (`AND_EVIDENCE §3`).

- **I0 — identity mapping (C3, fixed, mandatory):** the semantic place `(SymbolId + projection chain)` maps bijectively to the MIR place `(LocalId + projection chain)` — `Place::Local { local, projection }` in the fused `Operand::Copy/Move(TypeId, Place)`. The mapping is fixed by the single arena→MIR lowering (`main.rs:723`, one `ArenaToMir`): exactly one `LocalId` per live `SymbolId` binding at the move site, and a projection-item-preserving map. **This mapping is the object that lets AC-PROD-3 and AC-PROD-7 prove path identity end-to-end** (semantic `p.f` ≡ MIR `local[f]`). A broken mapping — two `LocalId`s for one symbol, or a projection that renames the source — is a carrier defect.
- **I1 — place fidelity:** the operand's `Place` (via I0) is the semantic *source* location of the moved-from value (e.g. `Y.g` in `X.f = Y.g`, not `X.f`). A renamed/aliased place that breaks identity is a carrier defect.
- **I2 — type fidelity:** the operand's fused `type_id` equals the canonical map entry for that same source place. Disagreement = carrier defect (and, per `AND_EVIDENCE §6`, would force the gate's consistency check to flag the record — the detector declines on conflict).
- **I3 — locability:** each emitted move is resolvable to a source node/span through the arena→node binding the fact pass will use (the `borrow_facts` span/node shape, `semantic_arena.rs:270,3022-3023`). Unlocatable moves are chassis (N5), not transfers.
- **I4 — one event, one move:** one semantic transfer yields at most one emitted Move; two Moves for one transfer is a false-Move defect (§8).

---

## 8. No false Move, no false Copy

- **No false Move:** every emitted `Operand::Move` corresponds to exactly one E1–E4 transfer of a non-Copy value. False means: (a) Move on a Copy type; (b) move-out emitted at a non-transfer site; (c) two Moves for one transfer; (d) Move on an unresolvable type. Any of (a)–(d) fails the carrier.
- **No false Copy:** a site where ownership genuinely leaves (E1–E4 ∧ non-Copy) must emit Move; emitting Copy there hides a transfer from the future OGA-UAM (false-Accept risk). Zero false Copies is as mandatory as zero false Moves.
- **Computable form (C4, mandatory):** with `S` = the **independently-declared transfer set** (§12 AC-PROD-2 fixtures, enumerated *before* the producer runs from the legacy transfer site classes `ast_to_mir.rs:1914-1926`) and `M` = the set of emitted `Operand::Move` sites:
    `false_Move = #{ m ∈ M : site(m) ∉ S }`
    `false_Copy = #{ s ∈ S : no Move emitted at s }`
  `S` is declared independently of producer output and is the *same* set AC-PROD-5 counts against.
- **Hypothesis discipline (Team 1 review focus):** a textual occurrence of `Copy|Move` in the producer is **NOT** itself evidence of a semantic event. The decision for every site is proven (§12 evidence), never assumed from the textual shape. The site inventory (§13) is a survey to analyze — and per lead ruling, **"all these should become Move" is a hypothesis to prove per-site, NOT a decision.**

---

## 9. Preserving current program semantics — two levels (C5)

The carrier changes the operand **class** (Copy↔Move) for ownership-relevant transfers only. Two levels, asserted separately:

- **L1 — Behavior/value semantics (MUST be unchanged):** resulting values, evaluation order, side-effecting expressions, tag/discriminant computation, borrow effects, and all outputs asserted by existing certification suites (AST-1 / OGA-07 / `e5_*` / `e8_*` where they assert values/behavior) stay identical across stage runs. Verified by behavior/value goldens.
- **L2 — Ownership MIR representation (intended change, allowed and enumerated):** at each proven E-class site the operand may legitimately reclassify `Copy → Move`. These reclassifications are the *subject* of the carrier test, so **byte-identical MIR is NOT required at reclassified sites**. Every expected `Copy → Move` reclassification must be enumerated in the §13 site table (one row, one expected class); **any MIR-text delta NOT present in the enumeration is a contract violation.**

Evidence form: L1 goldens byte-identical on behavior/value assertions; L2 produces a delta report listing exactly the enumerated reclassifications, with **zero unexplained deltas**.

---

## 10. one-MIR invariant

- The carrier is produced in the **same `arena_to_mir` lowering** that yields the single shipping `MirFunction` buffer. It never builds a second `Vec<MirFunction>`, never runs a post-lowering rewrite that rebinds operands, never calls a second `generate_mir`.
- All facts are posed over the existing shipping MIR, lowered once (`AND_EVIDENCE §4,§11`). No re-run of `arena_to_mir` at verdict time, no second arena pass.
- The driver's one-MIR assertion (`src/main.rs:860-864`) stays green on every stage run — same buffer identity for borrow evidence and the move carrier.
- Golden fixtures are permitted only in the certification harness (precedent `golden_drive`, `src/ownership_gate.rs:599-649`), never in the production verdict path.

---

## 11. Carrier → OGA-UAM relationship (later)

The carrier's product — faithful `Operand::Move` emission on shipping MIR — is the input the FUTURE move-fact pass (`AND_EVIDENCE §4.1, §9`) turns into `move_facts`-grade records:

```
shipping MIR  (this carrier's emission)  ──►  move_facts table (FactId)
        ──►  OGA-UAM evidence (Satisfied/Failed/Unavailable)
        ──►  OwnershipGate::evaluate  ──►  GateReport (verdict oracle-free)
```

The carrier itself never computes a verdict, never feeds the gate directly, and never decides Accept. Its only contract with OGA-UAM is to make every genuine transfer observable and classifiable.

**Explicit availability rule:** OGA-UAM remains `Unavailable` until BOTH:
1. **Carrier verification** (AC-PROD, §12) — emission faithful on the accepted fixtures; AND
2. **Detector verification** (accepted `AC-UAM-1..7`) — the whole evidence table + verdict path verified.
If only one succeeds, the standing verdict is still `Unavailable`. This is the lead's explicit rule; it is not a design aspiration.

---

## 12. Acceptance evidence (before ANY implementation)

The producer Execution Gate opens only when the following exist (design now; produced only under a later, separate order):

- **AC-PROD-1 — Site table complete.** Every row of §13 carries per-site analysis: verdict (E1–E4 / N1–N5), the authoritative type decision, an exhibiting fixture, and a conclusion (stay-Copy / stay-guard / become-Move / chassis). Analysis, not hypothesis, for every row.
- **AC-PROD-2 — Discrimination evidence.** Copy-heavy fixture set ⇒ zero Moves; transfer fixture set ⇒ every transfer emits exactly one Move; verifiable against the canonical map (accepted `AC-UAM-2`).
- **AC-PROD-3 — Partial-move evidence.** One-field reparent emits a field-exact Move; parent partially moved; no synthesized whole-struct Move; path identity proven **under the C3 mapping (§7 I0)** (accepted `AC-UAM-4`; MovePath §5).
- **AC-PROD-4 — Negative-class evidence.** Drop/StorageDead fixtures emit zero `Operand::Move`; tag/discriminant fixture resolves `:3905` to its proven class (N4/N5 or E-class).
- **AC-PROD-5 — False Move / false Copy counters (computational, C4).** With `S` = the independently-declared transfer set (AC-PROD-2 fixtures, enumerated before the producer runs, mirroring `ast_to_mir.rs:1914-1926` classes) and `M` = all emitted Move sites:
    `false_Move = #{ m ∈ M : site(m) ∉ S }`
    `false_Copy = #{ s ∈ S : no Move emitted at s }`
  **Accept ⇒ both counts = 0** on the certified suites.
- **AC-PROD-6 — one-MIR + two-level invariance (C5).** `main.rs:860-864` green; no second MIR/arena; **L1** behavior/value goldens identical; **L2** delta report enumerates exactly the §13-reclassified sites with zero unexplained deltas.
- **AC-PROD-7 — Carrier → fact-pass coupling.** The move-fact materialization pass (future, separate order) fed the shipping buffer reproduces the expected `move_facts` records (place + type_id + span + node) for the accepted fixtures — the direct enabler of accepted `AC-UAM-1`. Place identity in each record is verified **under the C3 mapping (§7 I0)**.
- **AC-PROD-8 — Standing declaration.** A signed statement records that OGA-UAM stays `Unavailable` until §11's BOTH-conditions hold (never only carrier, never only detector).

Until then: **DESIGN-ONLY.** No implementation, no producer change, no fact table, OGA-UAM = Unavailable.

---

## 13. Site inventory — the `arena_to_mir.rs` textual `Copy|Move` surfaces (analysis obligations, NOT decisions)

The shipping producer has **10 textual fittings of `Operand::Move(`**; 9 are `Copy|Move` pattern-guard arms (extraction, no emission) and 1 is a genuine emission. **Per §8 hypothesis discipline, none of these rows is pre-decided** — each must be analyzed under §3/§4, and a site where the semantic event is N-class must stay Copy/guard regardless of its textual shape. (Team 1 will review exactly this: no assumption that textual `Copy|Move` ≡ semantic move event.) **Bidirectionality (C6):** a textual `Operand::Copy` is as much a hypothesis as a textual `Move` — the false-Copy audit reads the **Copy-ledger (C6, §13.1)** below, so the audit is never one-sided.

| Site (`arena_to_mir.rs`) | Current shape | Semantic-event analysis obligation (§3/§4) | Verdict status |
|---|---|---|---|
| :625 | guard: **drop-exclusion check** — pattern-matches the `exclude` operand inside `emit_drops_and_storage_dead` (`:618-641`); extraction, **NO emission** | Never a transfer (N-class); adjacent to the real `Instruction::Drop` (`:635`) / `Instruction::StorageDead` (`:638`) emissions it excludes from — §6 class separation | to analyze |
| :702 | guard: op place/type extraction | Read-side helper; N-class unless E-class evidence | to analyze |
| :2807 | guard: field-access object | E1/E2 only if ownership leaves; N4 otherwise | to analyze |
| :2827 | guard: struct-type name from object | Type identification; N-class | to analyze |
| :3367 | guard: TypeId extraction (Copy\|Move\|Constant) | Type instrumentation; N-class | to analyze |
| :3481 | guard: place extraction | Read-side helper; N-class | to analyze |
| :3627 | guard: field-access object (alt) | same as :2807 | to analyze |
| :3643 | guard: struct-type name (alt) | same as :2827 | to analyze |
| :3659 | guard: struct-place from object | Struct-construct object; E1/E2 if ownership leaves | to analyze |
| :3905 | **genuine emission**: `Operand::Move(num_tid, tag_place)` | Discriminant/tag load — N4/N5 candidate (not a transfer) unless proven E-class | to analyze |

Each row must, at execution planning: (a) name the semantic event class with spec grounding, (b) confirm the authoritative `is_copy` decision, (c) provide an exhibiting fixture, (d) state the conclusion. Rows without (a)–(d) block the producer Execution Gate.

### 13.1 Companion ledger — candidate `Operand::Copy` sites (false-Copy audit, C6)

The producer has **~51 textual fittings of `Operand::Copy`**. The §8 "no false Copy" proof is **bidirectional**: every Copy-certified row below must be justified as N-class or proven-live-Copy, or reclassified to `Move` in the L2 enumeration (§9). This ledger is the reverse half of the AC-PROD-5 audit, produced from a full site scan at execution planning (mirroring `git grep -n "Operand::Copy"` over `src/arena_to_mir.rs`). **Representative candidate rows** (full scan replaces this excerpt):

| Site (`arena_to_mir.rs`) | Current shape | Analysis obligation (§3/§4) | Verdict status |
|---|---|---|---|
| :2330 | user expression as `Operand::Copy(type_id, place)` — `Into::Use`, array `elem_place` read | **E-class candidate** (value passes into a consuming `Use`) — reclassify to Move only if type non-Copy ∧ E1–E4 proven | to analyze |
| :2356 | counter `add_place` copy-read into `Use` | E3 candidate if non-Copy ownership leaves; N4 otherwise (`is_copy` authority) | to analyze |
| :3353 | loop counter copy-read | N5/non-transfer unless E-class proven on a non-Copy value | to analyze |
| :2787 | struct place → copy operand | E2 candidate (struct-construct/consume) iff non-Copy ∧ ownership leaves | to analyze |
| :3459 | indexed element read → copy operand | E-class candidate iff value leaves source; N4 otherwise | to analyze |

Cash rule: a Copy site becomes `Move` **only** with (§3/§4) proof (non-Copy ∧ E1–E4) and appears in the §9 L2 delta enumeration; otherwise its verdict stays `Copy` and is recorded as N-class in AC-PROD-5's `false_Copy = 0` evidence.

---

## 14. Scope inventory (at execution time, under a separate lead order)

| File | Allowed change |
|---|---|
| `src/arena_to_mir.rs` | operand-class emission at proven E1–E4 sites + §13 table corrections (each justified per-row) |
| `src/semantic_arena.rs` | **never** in this contract (canonical `type_prop_map` + `borrow_facts` patterns already exist) |
| `src/move_tracking.rs` | reuse as-is (read-only) for MovePath-consistent path semantics |
| new certification fixtures / harness | AC-PROD-1..8 evidence |
| anything else | only by explicit separate lead order |

## 15. Prohibitions (this phase)

No edit to `arena_to_mir.rs` / `semantic_arena.rs` / `move_tracking.rs`; no UAM detector; no second discriminator; no Drop/StorageDead→Move; no false Move/Copy; no non-ownership semantic change; no relabel of `OwnershipPass`/`moved_fields`; no oracle in verdict; no MOVE/NLL/BORROW/DROP/DBLFREE; no M7–M9; no RES-6; no cargo / cargo test / build / xtask / commit during the contract phase.

## 16. Verification gates

1. **Gate A — Team 1 review (read-only):** correctness of §2 event classification, §3/§4 authority, §5 MovePath/partial-move, §13 site-table soundness and hypothesis discipline, §6–§10 invariants, every `file:line` basis. Emphasis per lead: **no textual `Copy|Move` appearance may be assumed to be a semantic move event**.
2. **Gate B — Lead acceptance:** the producer contract enters the producer Execution Gate ONLY by lead decision, and only in pursuance of the accepted UAM contract's milestones.
3. **Gate C — Stage verification:** AC-PROD-1..8 (§12), jointly re-verified with accepted `AC-UAM-1..7`; OGA-UAM leaves `Unavailable` only when §11's BOTH conditions hold.

---

## 17. References

- `OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md` (**ACCEPTED / FROZEN** — sole UAM contract; §1 authority surface, §2/§4 move-out definition, §5 partial moves + reading rule, §6 sole authority, §7 CFG, §8 verdicts, §9 FactId/provenance, §11 one-MIR + location mapping, §12 AC-UAM-1..7).
- `src/arena_to_mir.rs` — `:625, :702` (move/copy surface carrying `type_id`; accepted contract §1), `emit_drops_and_storage_dead` `:618-641` (`Instruction::Drop` `:635`, `Instruction::StorageDead` `:638`), `type_needs_drop_static` `:643-645` (drop-emission table — **out of UAM scope, C1**), site table §13 (`:625,702,2807,2827,3367,3481,3627,3643,3659,3905`), Copy-ledger candidates §13.1 (`:2330,2356,3353,2787,3459`).
- `src/type_properties.rs` — `TypeProperties.is_copy` `:12`, `is_copy()` `:83-84`, `needs_drop` `:88`, `get()` default-for-unregistered `:78-80` (**not** a presence proof, C2), `iter()` presence probe `:92-95`.
- `src/ast_to_mir.rs` — legacy transfer site classes `:1914-1926` (basis for the independently-declared transfer set `S`, C4).
- `src/semantic_arena.rs` — `borrow_facts` template `:270`, FactId + push `:3022-3023`, `borrow_fact_for_node` `:3036` (the ONE authority-grade table/provenance shape UAM must reuse).
- `src/ownership_gate.rs` — `OGA_UAM` `:78`, UAM reason `:85-86`, `Unavailable` `:147`, `unavailable_obligation` `:235`, OGA-UAM→unavailable `:249`; `GateDiagnostic` `:185-193`; `oga_07_locations` `:226`; `golden_drive` `:599-649`.
- `src/ownership_pass.rs` — `moved_fields` `:36,143,810` (oracle/legacy; never a verdict authority).
- `src/main.rs` — one-MIR assertion `:860-864`.
- `spec/04_ownership_freeze.md` RULE 4 `:53-57`, RULE 6 (`نسخ_مباشر`); `spec/04_ownership.md` INV-MEM-05 `:28,335`.