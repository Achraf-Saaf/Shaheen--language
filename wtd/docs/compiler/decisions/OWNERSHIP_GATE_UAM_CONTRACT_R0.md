# OWNERSHIP GATE — OGA-UAM CONTRACT + EVIDENCE DESIGN (R0)

Date: 2026-09-20
Status: **ACCEPTED WITH MANDATORY AMENDMENTS (lead decision 2026-09-20) — amendments 1–5 applied; pending R0 FREEZE (no Execution Gate opened)**
Phase: Contract + Evidence Design — DESIGN-ONLY / READ-ONLY
Basis:
- `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (**FROZEN**)
- `OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md` (**FROZEN**)
- `OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md` (**ACCEPTED / FROZEN**) — UAM is the prioritized first obligation.
Location: `docs/compiler/decisions/`

This document defines **what** Use-After-Move means for the Shahin Ownership Gate and **what evidence it requires** to issue a verdict. It does NOT authorize implementation: no production code, no tests, no cargo, no xtask, no commit may happen until this contract clears Team 1 review and the lead issues the UAM Implementation Execution Order.

---

## 0. Decisive architectural dependency (read first)

**The shipping MIR currently carries almost no ownership-transfer signal.**

- The Gate's `MoveOut` evidence model (this contract, §3) is carried exclusively by **explicit `Operand::Move(TypeId, Place)`** operands in MIR (the `MoveData::build_from_mir` trigger set, `src/move_tracking.rs:137-153`).
- The legacy path (`ast_to_mir.rs`) does emit real moves at value-passing sites (`ast_to_mir.rs:1914-1926`, `:3235`, `:3409` comment, `:4439`, `:4533`).
- The **shipping path** (`arena_to_mir.rs`) does **not**: a measured count shows 10 textual occurrences of `Operand::Move(` in `arena_to_mir.rs`, of which **9 are `Operand::Copy(_,p) | Operand::Move(_,p)` pattern guards** (type-extraction arms, no emission: `:625, :702, :2807, :2827, :3367, :3481, :3627, :3643, :3659`) and **1 is a real emission** — the sum/any discriminant tag (`arena_to_mir.rs:3905`). User-level value moves are materialized as `Operand::Copy` (`:2330, :2356, :3353`, …).
- `semantic_arena.rs` records **only** borrow facts (`record_borrow_fact`, `:3014`); it has no move facts (`FactKind` / `moved_from` / `OffAtMove` = zero hits). No alternative authority-grade move table exists on the shipping path.

Consequence (honest, per R0 §4.8 obligation-availability rule):

> **On today's wiring, OGA-UAM = Unavailable is CORRECT and MANDATORY.** A detector fed a near-empty move carrier risks under-approximation; under-approximation close to empty risks **false Accept** — prohibited. "No move signal" from a producer that cannot emit moves is *evidence the carrier is absent*, not *evidence no moves exist*.

Two enablers are therefore REQUIRED before UAM can leave `Unavailable`:
1. A **producer-scope authorization** (separate mini-contract, lead-issued, NOT implied by this document) to make `arena_to_mir` materialize ownership transfers as `Operand::Move` at the same site classes the legacy path already handles, using `TypePropertyMap.is_copy` as the copy/move discriminator. `arena_to_mir.rs` and `semantic_arena.rs` remain **frozen producers** for every other purpose; this contract does not touch them.
2. The **detector contract** defined below, verified afterward (Gate 3 / AC-10-style behavioral harness).

This contract is the design for #2 and the precise statement of #1's evidence requirement. Neither is an implementation authorization.

---

## 1. Definition of Use-After-Move in Shahin (spec-grounded)

**Spec basis:** RULE 4 (`spec/04_ownership_freeze.md:53-57`) — "After a value is moved, the source location MUST NOT be accessed"; INV-MEM-05 (`spec/04_ownership.md:28,335`). Language semantics: values move by default; no implicit copy unless the type implements `نسخ_مباشر` (freeze §1.1, RULE 6).

**Contractual definition (per place `p`, per use site `L_use`):**

The move-out event itself **is a read** of the source: transferring a value reads it *out of* the source place. UAM is therefore, by definition, a **later, distinct read** of the same place `p` — a second value-consuming use that occurs after `L_mv` and without an intervening reinit. The move event `L_mv` is never itself `L_use`.

> `UAM(p, L_use)` holds if and only if ALL of the following hold, intraprocedurally:
>
> 1. A path `q` designating `p` (or a field descendant of `p`, see §5 partial moves) has an **explicit move-out** `L_mv` — an `Operand::Move` carrier **excluding** a `Drop`/`StorageDead` event (§3).
> 2. `L_use` is **reachable from `L_mv`** in the function CFG (§7), with `L_use` occurring after `L_mv` on that path, and **`L_use ≠ L_mv`** (preamble above: UAM is a later read; the move's own read of the source is part of the transfer, not a finding).
> 3. No **Init/reinit** of `q` occurs between `L_mv` and `L_use` on the arriving path (§4).
> 4. The use at `L_use` is a **READ / value-consuming use** of `p` (Copy-read, field-read, method-call receiver, operand of a binary/unary/cast, return/argument pass) — **not** a fresh assignment store of `p` (a store is a reinit, not a use-after-move).
> 5. The type of `q` is **not a Copy type** per the canonical `TypePropertyMap` (§6).

**Elements explicitly NOT use-after-move (negative space):**
- Reinit/assignment store of the moved place (INV-MOVE-02 reinit — legal).
- A READ of a **Copy-type** place.
- Use of a value after its **drop / `StorageDead`** — classified to OGA-DROP / OGA-NLL (liveness), **not** OGA-UAM. The move-path state keeps a separate "dead" class so the two obligations never brand each other's findings.
- Fresh initialization before any move-out.
- Use-before-any-move on the arriving path.
- Move that occurs after the last use (redundant, not an error in this obligation).
- Cross-function dataflow (forwarded moves/returns). OGA-UAM is **intraprocedural** in R0; interprocedural evidence is out of scope and must never silently Accept (→ Unavailable if relied upon).

---

## 2. Place tracking (`Place`)

- Tracked unit: the MIR `Place` (root **`LocalId`** + **projections**). Locations are `Location { block, statement }` (`src/mir.rs:306-309`).
- `MovePathIndex` tree per function: `MovePath { place, parent, children, is_moved }` (`src/move_tracking.rs:22-32`); path identity = root local + field projection chain.
- **Phase-1 scope (documented limitation):** full path precision begins at the root local (`LocalDecl.ty`, `src/mir.rs:146-150`). Projection-subtype resolution uses the fused operand `TypeId` (`Operand::Move(TypeId, Place)`, `src/mir.rs:160-162`) and `FieldAccess.result_ty` (`src/mir.rs:197-206`) when present; any place whose type cannot be resolved from authority inputs is **Unavailable for that place** (decline, never Reject-on-unknown).
- Per-path availability state = **available | explicitly-moved | dead**; partial state per §5.

---

## 3. `MoveOut` representation on the shipping MIR

Carrier contract — `MoveOut { path: MovePathIndex, location: Location }` (`src/move_tracking.rs:36-41`, `record_move` `:188-207`), with a **strict segregation of move-out classes**:

| Class | Trigger on shipping MIR | Owned by |
|---|---|---|
| **Explicit transfer (UAM carrier)** | `Rvalue::Use(_, Operand::Move)`; `FieldAccess.object` = `Operand::Move`; `StructConstruct` field operand = `Operand::Move` — the `MoveData` trigger set (`src/move_tracking.rs:137-153`) | OGA-UAM / OGA-MOVE |
| **Deinitialization / end-of-live** | `Instruction::Drop(place)` (`src/move_tracking.rs:157-170`), `StorageDead(local)` (`:171-178`) | OGA-DROP / OGA-NLL (NOT OGA-UAM) |

Evidence requirement on the producer (#2 mini-contract): the shipping producer must emit class-1 carriers at genuine transfer sites (mirroring `ast_to_mir.rs:1914-1926`), for every non-Copy place read, discriminator = canonical `TypePropertyMap.is_copy`. Until the carrier exists, **the move table is empty/single-signal ⇒ §8 Unavailable**.

The Gate's evidence does **not** rebuild MIR: `MoveData::build_from_mir(&MirFunction)` (`src/move_tracking.rs:104-185`) reads the function in place (one-MIR, §12).

---

## 4. Init and Reinit

- Every `Assign(place, _)` records an `Init { path, location, is_reinit }` (`src/move_tracking.rs:45-54`), produced at `:117-133`; `is_reinit = path was moved`; the `Init` clears the moved state (`:131-133`). `InitKind` (`:59`) distinguishes initialization depth.
- Contract: a path is **available** at `L_use` iff, along the arriving CFG path, there is no outstanding class-1 explicit move-out (§3) without a subsequent `Init` on the same path.
- **Conditional reinit** (reinit in only one branch after the move, use after the join) is path-sensitive: {reinit on all arriving edges} ⇒ Satisfied; {on no arriving edge} ⇒ Failed; {on some but not all} ⇒ **Unavailable** (precision unavailable — decline, never Approve, never Reject). Unchanged by this amendment: an undecidable conditional reinit **stays Unavailable**.
- **Conditional move** (class-1 move in one or more branches, then a use of the same place at the join) is **NOT** downgraded to Unavailable. Reachability is directly decidable: if `L_use` is forward-reachable from `L_mv` along at least one arriving edge with no intervening reinit ⇒ **Failed** (a concrete violating path exists — R0 §4.4), with `(use_loc, move_loc)` in the diagnostic. Branch-locality of the move does not soften the verdict.

---

## 5. Partial moves

- Partial moves over `field` projections are the `FieldAccess` / `StructConstruct` move carriers (§3 class-1) recorded against child paths.
- The `parent`/`children` structure of `MovePath` (`src/move_tracking.rs:22-32`) gives the partial state: moving one field moves a child path only.
- Verdict rules for partials — **the reading rule is precisely**:
  > A use of place `P` is UAM if and only if a moved path exists that is **equal to `P` or an ancestor of `P`**.
  - READ of a **moved field** (`P` equals the moved child path) ⇒ Failed.
  - READ of the **whole parent** after any field move (`P` is an ancestor of the moved child — partially-moved aggregate) ⇒ Failed ("use of partially moved value").
  - READ of an **unmoved sibling field** (the moved path is neither equal to `P` nor an ancestor of `P`) ⇒ Satisfied (allowed).
  - **Field-level reinit** of the moved child ⇒ Satisfied (INV-MOVE-02 reinit).
  - Parent-level reinit ⇒ re-initializes all children (un-moves them).
- Phase-1 precision limit: field-type resolution through projections must come from authority inputs (fused `TypeId` / `result_ty`); unresolvable field types ⇒ Unavailable for that field.

---

## 6. Copy vs Move discrimination (authority: TypePropertyMap)

- Discriminator = canonical `TypePropertyMap` on the place's type (`src/type_properties.rs` `TypeProperties.is_copy/is_move`, `:10-21`; accessor `:72-90`) — R0 authority input §4.2 #1, already fed to the Gate (`OwnershipInput.type_props`, `src/ownership_gate.rs:114-117`).
- Rule:
  - place type **resolved and `is_copy == true`** ⇒ the read is a Copy-read, **never** UAM.
  - **resolved and `is_copy == false`** ⇒ a read of an availability-broken place is UAM (per §1).
  - **type unresolved / absent from the map** ⇒ **Unavailable for that place** (never Reject).
- The fused operand `TypeId` (`Operand::Copy(TypeId, Place)`, `src/mir.rs:158-164`) is the MIR-side witness; `TypePropertyMap` is the semantic-side authority. They must agree; disagreement (witness says Copy but map says non-Copy, or vice versa) ⇒ **Unavailable** (evidence conflict) — never silent Accept.

---

## 7. CFG traversal between move and use

- Reachability = intraprocedural forward reachability over basic-block successors: `MirFunction::build_cfg` / `ControlFlowGraph` (`src/mir.rs:692`, `:912`) and `MirCfg::build` (`src/mir_cfg.rs:28`, `succs`/`preds`/`entry`/`reachable`).
- Algorithm contract: for each class-1 move-out `(path, L_mv)`, compute the set of use sites `L_use` for `path` that are forward-reachable from `L_mv` with no intervening `Init` on any arriving edge (flow-sensitive forward sweep; per-path availability lattice per §4).
- **Branching:** a use reached from a branch-local move along a decidable path (no back edge) is **Failed** — branch-locality of the move does not soften the verdict (§4 conditional move). The only downward moves are to Unavailable, and only for edge-sensitivity (next bullet) or authority-input gaps (§6).
- **Loop handling (documented approximation, decline-only):** if a moved path is used at a point reachable through a back edge where reinit is edge-dependent, phase-1 does not run a fixed-point iteration. Conservative rule: unresolved edge-sensitivity ⇒ **Unavailable** for that path. The approximation may ONLY move the verdict to Unavailable — never to Accept.
- No interprocedural reachability in R0 (§1 negative space).

---

## 8. Tri-state outcomes (per the gate's obligation surface)

| Evidence state | OGA-UAM verdict | Overall effect (unchanged `overall_verdict`: Failed > Unavailable > Accept) |
|---|---|---|
| Move carrier present + complete authority inputs + **zero** findings (§1) | **Satisfied** | Accept permitted ONLY if every other owned obligation is also Satisfied |
| ≥ 1 finding (§1) | **Failed** | **Reject** (concrete counter-evidence) |
| Move carrier absent / type unresolved / conditional-reinit precision unavailable / authority-input conflict (§6) | **Unavailable** | Overall caps at **Unavailable**; never Accept, never a fabricated Reject |

Standing on today's wiring: **OGA-UAM = Unavailable** (carrier absent — §0). That standing is correct behavior, not hidden failure.

---

## 9. Linking every result to MIR location

- Every **Failed** finding renders with: code `OGA-UAM`, `use_location: (block, statement)` of `L_use`, plus the paired `move_location: (block, statement)` of `L_mv` in the message — matching the OGA-07 diagnostic payload shape (`GateDiagnostic { code, message, location, provenance }`, `src/ownership_gate.rs:185-193`; `oga_07_locations: Vec<(usize, usize)>`, `src/ownership_gate.rs:226`).
- **Location mapping is fixed:** MIR `Location { block, statement }` (`src/mir.rs:306-309`) maps to `(block, statement)` as `(usize, usize)` — `BlockId` is `usize`-backed, so the conversion is a direct copy with no aliasing or ambiguity. Both `move_location` and `use_location` use this identical mapping.
- Every **Unavailable** decline flows into the OGA-UAM obligation `reason` (current text slot `UAM_UNAVAILABLE_REASON`, `src/ownership_gate.rs:85-86`) with the precise missing-evidence cause (carrier absent vs unresolved type vs conditional reinit).
- Source-span resolution via the advisory `spans` (`OwnershipInput.spans`, `src/ownership_gate.rs:128-130`): resolvable ⇒ `location: Some(line,col)`; unresolvable ⇒ `None` — **the downgrade never changes the verdict** (contract §1.10).

---

## 10. FactId / provenance linkage (where required)

- **Provenance is NOT decisive for the UAM verdict.** It is a diagnostic-carrying field, exactly as in OGA-07.
- Rule: if the moved/used place corresponds to a borrowed place with a canonical `BorrowData.fact` (`src/mir.rs:283-298`) anchorable in the `CanonicalBorrowTable` (`src/ownership_gate.rs:99-105`), the finding attaches `ProvenanceChain { fact_id, fact }` (`src/ownership_gate.rs:177-180`) as `provenance`. Otherwise `None`.
- The `CanonicalBorrowTable` remains the **only** provenance trusted by the gate (contract §1.9); no second provenance source is admitted.

---

## 11. Integration into OwnershipForward → OGA-UAM → GateVerdict → overall_verdict

```
OwnershipForward::evaluate(&[MirFunction])                [shipping buffer, one-MIR]
   ├─ authority inputs used by UAM:
   │     • shipping MIR (existing parameter — already an authority input)
   │     • OwnershipInput.type_props (TypePropertyMap — existing authority input)
   │     • OwnershipInput.canonical (FactId table — provenance for diagnostics only)
   ├─ UAM evidence builder (new module, e.g. src/uam_evidence.rs):
   │     build(&mir_functions, &type_props) → UamEvidence
   │         per-function { move_outs (class-1 only), inits/reinits,
   │                        per-path availability lattice, findings, declines }
   ├─ obligations[OGA_UAM] := Satisfied | Failed | Unavailable (per §8)
   └─ GateReport { verdict = overall_verdict(obligations), diagnostics
                    (incl. OGA-UAM findings / suspends) }
```

- **Mechanism** (fixed semantics, free implementation choice — precedent: Implementation Contract §1.1): either (a) build the evidence **inside `evaluate`** from the passed `&[MirFunction]` (no input-struct change), or (b) prebuild into a new `OwnershipInput` slot in `main.rs` from the **same buffer**. If (b), the slot is an authority field (like `canonical`), never a context hint. The authority channel consumed by the driver (`pm_ctx.ownership_gate_report.verdict`, `src/main.rs:865-868`) is unchanged; `PassResult.success` is never the gate's accept-test.
- Diagnostic assembly stays **after** the verdict; diagnostics never mutate it (frozen R0 §4.10).
- New gates may add `uam_findings` / `uam_locations` counters mirroring `borrows_checked` / `oga_07_counts`; no change to `--force` semantics and no ACCEPT banner for any Reject/Unavailable.

---

## 12. One-MIR guarantee (no MIR rebuild)

- The UAM evidence builder borrows the shipping `&[MirFunction]` from `PassContext` — the exact buffer whose pointer identity is already asserted by the driver after the run (`src/main.rs:860-864`). It NEVER constructs a second `Vec<MirFunction>` (no `ArenaToMir::generate_mir`, no `clone()` of a function in the verdict path).
- Golden fixtures are permitted **only** in the certification/test harness (precedent: `golden_drive`, `src/ownership_gate.rs:599-649`), never in the production verdict path.
- Grep-able invariant for implementation review: the UAM production path contains no MIR-building call.

---

## 13. Acceptance criteria (Gate 3 / UAM-VERIFIED)

UAM may count as authority-grade only when ALL hold (AC-10-style, on the shipping path):

- **AC-UAM-1.** Producer move carrier exists and is verified (`arena_to_mir` emits `Operand::Move` on a verified goldens set) — lead-scope authorization recorded separately (§0 / producer contract).
- **AC-UAM-2.** Copy/Move discrimination uses `TypePropertyMap` only; copy-reads produce zero findings on a copy-heavy fixture.
- **AC-UAM-3.** Behavioral harness (new, not `e5_*`/`e8_*`/`OGA-07` recreations — those carry zero authority) proves: move-then-use ⇒ `OGA-UAM` Reject with `(use_loc, move_loc)`; reinit-then-use ⇒ no finding; **branched move then join-use ⇒ Failed, never Unavailable (§4/§7)**; partial-move rules (§5) hold; conditional reinit ⇒ Unavailable, not Accept.
- **AC-UAM-4.** Standing tri-state is honored: while any other owned obligation is Unavailable, overall never Accepts; UAM `Failed` always Rejects; a `--force` run keeps the original verdict verbatim behind the BY-FORCE marker.
- **AC-UAM-5.** One-MIR assertion (`src/main.rs:860-864`) remains green on every verified run.
- **AC-UAM-6.** Every finding carries code + MIR location + source span (or `None`) + provenance (or `None`); verdict-before-diagnostics preserved.
- **AC-UAM-7.** **No false findings on Copy/Drop fixtures**: copy-heavy fixtures and drop/StorageDead fixtures produce zero OGA-UAM findings (drop/StorageDead belong to OGA-DROP / OGA-NLL); and the move carrier **preserves non-ownership semantics** (carrier contract): emitting `Operand::Move` changes the transfer class only — never values, evaluation order, or side effects.

Until all hold, the gate's report must keep **OGA-UAM = Unavailable** (never a silent happy path).

---

## 14. Scope inventory

| File | Allowed change (at implementation time, under a separate order) |
|---|---|
| `src/ownership_gate.rs` | OGA-UAM obligation surface: reason text update, verdict wiring, report counters |
| `src/main.rs` | transport only IF mechanism (b) §11 is selected |
| `src/uam_evidence.rs` (new) | the UAM evidence builder + MoveData/def_use/CFG consumption |
| new behavioral harness | tests under AC-UAM-* |
| `src/arena_to_mir.rs` **ONLY IF** the lead issues the separate producer-scope mini-contract (§0 #1) | move-carrier emission |
| `src/move_tracking.rs` | reuse as-is (read-only) — no change required |
| `src/semantic_arena.rs` | **never** |

## 15. Prohibitions (this phase)

No modification of `semantic_arena.rs` / `arena_to_mir.rs` (frozen producers); no relabeling of `OwnershipPass` / `borrow_check` / `nll` as gate authority; no oracle in verdict arithmetic; no `--force` change; no opening OGA-MOVE / OGA-BORROW / OGA-NLL / OGA-DROP / OGA-DBLFREE; no M7/M8/M9; no RES-6; no cargo / cargo test / build / commit during the contract phase.

## 16. Verification gates

1. **Gate 1 — Team 1 review (read-only):** correctness, authority boundary (§0, §6, §10), one-MIR (§12), partial-move (§5), Copy/Move semantics (§6), tri-state mapping (§8), and every `file:line` basis.
2. **Gate 2 — Lead acceptance:** the contract enters the UAM Implementation Execution Gate ONLY by lead decision, AND (per §0) only with the producer-scope authorization if the move carrier must be emitted.
3. **Gate 3 — UAM behavioral verification** under §13.