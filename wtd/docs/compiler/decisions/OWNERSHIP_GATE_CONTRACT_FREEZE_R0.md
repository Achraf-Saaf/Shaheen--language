# OWNERSHIP GATE — CONTRACT FREEZE (R0)

Date: 2026-09-20
Status: **R0 FREEZE CANDIDATE — not ratified**
Phase: Architectural Reconciliation — DESIGN ONLY
Location: `docs/compiler/decisions/` (decision record; the frozen language spec in `spec/` is NOT modified by this document)

This document freezes the *contract* the Ownership Gate is going to be built against. It does NOT certify the current implementation. Per the governing rule below, every statement is classified as **CONTRACT REQUIRED**, **CURRENTLY IMPLEMENTED**, or **CURRENTLY VERIFIED**. The three classes are distinct and must never be conflated.

---

## 1. Governing decision — Gate-Centric Authority

```
SemanticArena
   │  canonical TypePropertyMap
   │  canonical ownership facts
   ▼
ArenaToMir
   │  materialized ownership / provenance
   ▼
Shipping MIR
   │  CFG + moves + borrows + drops
   ▼
═══════════════════════════════
      OWNERSHIP GATE
      SOLE VERDICT AUTHORITY
═══════════════════════════════
   Accept          Reject          Unavailable
     │               │               │
     ▼               ▼               ▼
  continue          halt            no success
```

Producers produce evidence. Checkers analyze structural facts. Oracles compare. **Only the Gate grants or denies the production ownership verdict.**

- One MIR. One ownership authority. One verdict.
- The Gate judges the **shipping MIR** (the exact buffer that proceeds to optimization/codegen) — never a MIR it built itself to judge another MIR.
- `OwnershipPass` and its engine are **ORACLE / DIFFERENTIAL ONLY**. They are never consulted for the production verdict.

---

## 2. Status ledger

| Item | Status |
|---|---|
| M1–M5 | CLOSED (evidence approved; not withdrawn) |
| M6 compile/integration | PRESENT (compile-wise) |
| M6 behavioral contract | NOT ESTABLISHED |
| R0 Contract Freeze | ACTIVE (this document) |
| M7–M9 | LOCKED |
| RES-6 | LOCKED |

Historical artifacts `e5_*`, `e8_*`, `OGA-07` are unverified historical claims with **zero authority** as acceptance evidence. Nothing in this contract derives correctness from them.

---

## 3. Three-layer rule (mandatory reading discipline)

- **CONTRACT REQUIRED** — what the Gate must do under this contract. Not proof that anything does it today.
- **CURRENTLY IMPLEMENTED** — what the working tree actually contains and wires. As-built facts, NOT correctness.
- **CURRENTLY VERIFIED** — what is proven by a runnable, authoritative certification on the shipping path. Absent the certification harness in §12, almost nothing is CURRENTLY VERIFIED.

A statement must never jump from CONTRACT REQUIRED or CURRENTLY IMPLEMENTED to "the system guarantees safety." Safety guarantees are claimed only where marked CURRENTLY VERIFIED.

---

## 4. Contract (12 sections)

### 4.1 Authority

- Gate = sole production authority over the ownership verdict. Only it grants (Accept), denies (Reject), or declines on insufficient evidence (Unavailable).
- No component may short-circuit the Gate. The driver consults the Gate before any optimization or codegen.
- CURRENTLY IMPLEMENTED: registered and run first (`src/main.rs:830,845`); Reject fatal in driver (`src/main.rs:853-855`). CURRENTLY NOT sole authority: verdict term is `oracle_valid && oga_07_count == 0` (`src/ownership_gate.rs:311`) — oracle boolean is co-decisive.

### 4.2 Inputs

Canonical authority inputs (the only evidence the Gate may judge on):

| # | Input | Source (as-built) |
|---|---|---|
| 1 | `TypePropertyMap` (Copy/Move/Drop per type) | `src/main.rs:809`; stored `src/ownership_gate.rs:70` |
| 2 | Shipping `&[MirFunction]` (the exact pipeline buffer) | `src/main.rs:833` via `PassContext`; consumed `src/ownership_gate.rs:358` |
| 3 | `BorrowData` + `Location{block,statement}` | `src/mir.rs:283-308`; `func.borrows` `src/mir.rs:532` |
| 4 | Canonical `FactId` table (`borrow_facts`/`borrow_fact_ids`) as `CanonicalBorrowTable` — the sole trusted provenance | `src/semantic_arena.rs:270,273`; `src/ownership_gate.rs:56-62` |
| 5 | Per-function CFG | REQUIRED; NOT an input today (producer exists: `mir_cfg`) |

Existing inputs that are NOT authority inputs (downgrade or remove at implementation):

- Oracle replay inside the gate: `OwnershipPass` + `set_type_props/set_node_type_ids/set_spans/run` (`src/ownership_gate.rs:225-229`).
- `oracle_valid` in the verdict (`src/ownership_gate.rs:230` consumed at `:311`).
- `arena` / `root` replay scaffolding (`src/main.rs:811-812`; `src/ownership_gate.rs:74-77`).
- `node_type_ids` — including its emptiness suspension (`src/ownership_gate.rs:214-216`).
- `spans` **emptiness** suspension (`src/ownership_gate.rs:217-219`); spans remain diagnostic-rendering only (`:285-288`).
- `arena.is_empty()` suspension (`src/ownership_gate.rs:220-222`).
- `symbol_strings` — render-only, optional (`src/ownership_gate.rs:78`).
- `receiver_kinds` — dead field, never read in `evaluate` (`src/ownership_gate.rs:72`; `src/main.rs:810`); remove.
- `requires()` advertising the replay (`src/ownership_gate.rs:382-385`); prune.

### 4.3 Shipping MIR identity (one-MIR rule)

- The Gate judges the same `Vec<MirFunction>` that proceeds to optimization and codegen: `arena_to_mir::generate_mir` (`src/main.rs:724-725`) → promoted `src/main.rs:743` → `PassContext::new(&mut mir_functions, ...)` (`src/main.rs:833`) → `evaluate(ctx.mir_functions)` (`src/ownership_gate.rs:358`).
- The Gate must NOT construct its own MIR to judge. A separate golden MIR is acceptable only in the certification harness.
- Optimization passes run after the Gate and mutate the same `Vec` (`src/main.rs:883-902`); the Gate always judges the pristine transient state; ordering frozen.
- CURRENTLY IMPLEMENTED: one-MIR holds accidentally in `main.rs` (743/833/358) but is not asserted; harness `golden_drive` (`src/ownership_gate.rs:425-472`) builds separate MIR — certification-only.

### 4.4 Verdict model

- Exactly three mutually exclusive verdicts: **Accept**, **Reject**, **Unavailable**. Every exit of `evaluate` maps to exactly one.
- **Accept** = complete authority-grade evidence for every obligation (§4.8). Effect: continue.
- **Reject** = concrete counter-evidence; each finding carries code + MIR location + source location + provenance chain where resolvable. Effect: halt, non-zero.
- **Unavailable** = mandatory authority evidence missing. Effect: no decision; never success.
- Verdict computed **before** diagnostics assembly; diagnostics never mutate it.
- No fallback: no legacy/oracle score rescues an unsupported Accept.
- CURRENTLY IMPLEMENTED: Accept/Reject shape present (`src/ownership_gate.rs:311-315`) but oracle-dependent; Unavailable maps to `PassResult{success:true, warnings}` (`:361-371`) and prints "ACCEPT" (`src/main.rs:846-847`) — this violates the contract.

### 4.5 Oracle fence

- `OwnershipPass` + `OwnershipContext` + `ownership.rs` engine = ORACLE/DIFFERENTIAL ONLY. Never in verdict arithmetic.
- `oracle_valid` deleted from all verdict computation (today `src/ownership_gate.rs:230` → `:311`).
- Oracle diagnostics attach to the report only as advisory, explicitly stamped (e.g. `differential` / `OWN-REPLAY` advisory).
- The replay claim in `requires()` (`src/ownership_gate.rs:382-385`) is removed; pass metadata advertises authority inputs only.

Six fence sites to close before certification:

1. `src/ownership_gate.rs:230` — `oracle_valid` produced inside `evaluate`.
2. `src/ownership_gate.rs:311` — `oracle_valid && ...` in the verdict.
3. `src/ownership_gate.rs:225-229` — replay construction inside `evaluate`.
4. `src/ownership_gate.rs:326-332` — oracle diagnostics lifted as evidence rows.
5. `src/ownership_gate.rs:382-385` — `requires()` replay claim.
6. `src/main.rs:692-715` — standalone oracle run must stay output-only, formally labeled differential; its success print never presented as acceptance.

`GateReport.oracle_valid` (`src/ownership_gate.rs:140`) restamped advisory (e.g. `differential_ok`), excluded from terminal semantics.

### 4.6 Pipeline enforcement

- **Reject → HALT**: stop before canonicalize (`src/main.rs:864`), optimization (`:883-902`), post-optimization validation (`:904`), analyses (`:911-915`), codegen (`:952`). Driver exits non-zero.
- **Accept → CONTINUE**: existing downstream order runs (`src/main.rs:864-958`).
- **Unavailable → NO SILENT CONTINUE**: no codegen under Unavailable without explicit acknowledgement; the ACCEPT banner (`src/main.rs:846-847`) is never rendered for Unavailable.
- The authority channel is `GateReport.verdict` consumed at `src/main.rs:845-859`; `PassResult.success` is not an acceptable accept-test (binary: `src/pass_manager/result.rs:59-65`).

### 4.7 `--force` semantics

- `--force` (`src/main.rs:392`) may **demote halt consequences** only — only behind an explicit override marker ("ACCEPT-BY-FORCE / verdict overridden") rendered loudly on a distinct channel.
- `--force` must **never bypass gate evaluation** (today `src/main.rs:845` always executes; force only suppresses `exit(1)` at `:853-855` — preserved).
- `--force` must **never convert Reject or Unavailable into ordinary ACCEPT**.
- The skip-validation pattern (`src/main.rs:872-875`) is NOT transferable to a verdict authority: the Gate's authority is the judgment itself.

### 4.8 Ownership obligations

The Gate owns authoritative verdicts for:

1. Use-after-move (INV-MEM-05; `spec/04_ownership.md:28,335`).
2. Double-free (INV-MEM-09; `spec/04_ownership.md:32,339`).
3. Borrow validity (exclusivity, no-move-while-borrowed, no-borrow-outlives-owner; INV-BORROW-01..06; `spec/04_ownership.md:190-195`).
4. Drop correctness (deterministic order, no use-after-drop; INV-DROP-01 `spec/04_ownership.md:292`; §8.1 `:277-290`).
5. Move semantics (partial moves, reinit; INV-MOVE-01/02; `spec/04_ownership.md:155,173`).
6. NLL/liveness (borrow ends at last use; INV-NLL-01; `spec/04_ownership.md:246`).

**Obligation-availability rule:** if an obligation lacks an authority-grade evidence source (§4.9), the Gate is **Unavailable for that obligation**; the overall verdict cannot exceed Unavailable. **Accept is never legal on missing evidence.**

### 4.9 Provenance

- The `FactId` table (`borrow_facts`/`borrow_fact_ids`) is the sole trusted provenance, formed by:
  - Record (producer): `record_borrow_fact` (`src/semantic_arena.rs:3014-3026`) fired from `visit_reference_expression` (`:5382-5393`), stored `:270,273`.
  - Materialize (producer): `borrow_fact_for_node` (`src/semantic_arena.rs:3036-3038`) → `BorrowData.fact` (`src/arena_to_mir.rs:2675-2685`; `src/mir.rs:297`).
  - Verify (gate-owned): every emitted `Rvalue::Borrow` has a matching `BorrowData` at same `Location`+place+kind (`src/ownership_gate.rs:246-270`); every `fact` resolves AND is index-anchored (`:275-307`).
- The M5 record/materialize/verify chain is retained as evidence producers. Producing does not grant verdict authority.
- Missing/invalid/un-anchored provenance is a hard Reject input.

### 4.10 Diagnostics

- Every Reject finding carries: `code` (OGA identifier; pattern `OGA-07` `src/ownership_gate.rs:46`; new codes per obligation in §4.8), MIR code location `(block, statement)` (as-built `oga_07_locations` `src/ownership_gate.rs:147,256,289`), source location from `SpanTable` when resolvable (`src/ownership_gate.rs:285-288,321-325`), and the provenance chain `FactId → BorrowFact` when resolvable (`ProvenanceChain` `src/ownership_gate.rs:100-104`; render `:118-132`).
- The E8 diagnostic shape is retained as the diagnostic contract (a target, not authority evidence).
- Verdict computed before diagnostics; diagnostics never change verdict (frozen: `src/ownership_gate.rs:309-315` vs `317-333`).
- Unavailable diagnostics use `OGA-SUSPEND` with the precise missing-input reason (shape `src/ownership_gate.rs:166-170`; rendered "NO VERDICT (OGA-SUSPEND: ...)").
- Advisory oracle diagnostics are stamped; they appear in reports but cannot satisfy diagnostic-evidence requirements for a verdict.

### 4.11 Unavailable semantics

- `Unavailable` is an independent third state (`src/ownership_gate.rs:94`), triggered only by missing mandatory authority evidence (§4.2 inputs 1-5 absent; CFG/table/MIR absent). Diagnostic-only inputs (spans/symbols) are dropped from the trigger set.
- Unavailable maps to "no decision issued" with explicit reporting. It is **never** `PassResult{success:true}` (current violation `src/ownership_gate.rs:361-371`) and **never** rendered "ACCEPT" (current violation `src/main.rs:846-847`).
- Driver renders "NO VERDICT (OGA-SUSPEND: <reason>)" and does not proceed to codegen without explicit acknowledgement (§4.6).
- Channel problem (frozen): `PassResult` is binary (`success` + errors/warnings; `src/pass_manager/result.rs:59-65`). The contract fixes the **semantics**; the gate↔driver channel must express tri-state. Whether the driver consumes `GateReport.verdict` directly or a new PassResult outcome is the **mechanism**, selected at implementation.

### 4.12 Acceptance criteria

The Gate may be certified as sole authority only when **all** hold:

- **AC-1** No oracle term in the verdict: `oracle_valid` absent from all verdict arithmetic (`src/ownership_gate.rs:230,311`); grep-verified.
- **AC-2** Tri-state channel wired: driver consumes the verdict; `r.success` is not the accept-test (`src/main.rs:846-847` replaced).
- **AC-3** Unavailable never success: no code path maps Unavailable to a continuing accept state (`src/ownership_gate.rs:361-371` eliminated or re-semanticized).
- **AC-4** Every §4.8 obligation has an evidence source, or the Gate is Unavailable for it: no Accept while any owned obligation is unverifiable.
- **AC-5** Reject halts unconditionally pre-optimization, before `src/main.rs:864`, non-zero (`src/main.rs:853-855` preserved, minus the `success` misinterpretation).
- **AC-6** One-MIR rule verified: gate input identity with the shipped `Vec` (`src/main.rs:743/833/358`) asserted; no second MIR in the verdict path.
- **AC-7** All six fence sites closed (§4.5).
- **AC-8** `--force` emits an explicit override marker and never bypasses evaluation (§4.7).
- **AC-9** Double-free obligation has an authority-grade evidence source and check, or the Gate verdict surface reports Unavailable for it (§4.8).
- **AC-10** `e5_*`/`e8_*`/`OGA-07` unit tests are replaced by a certification harness that re-proves each obligation under this contract; historical results carry zero authority.

---

## 5. Obligation contract vs current implementation

This is the decisive honesty table. **CONTRACT** is what this freeze requires; **Current implementation** is what exists in the working tree today.

| Obligation | Contract | Current implementation |
|---|---|---|
| Use-after-move | Gate must decide (Reject with code/location/provenance) | NOT Gate-owned: oracle-only, folded through `oracle_valid`; legacy borrow_check/polonius never invoked on shipping path |
| Double-free | Gate must decide | NO production detector exists anywhere; only a test-only positive assertion; freeze "Enforced" claim unsupported |
| Borrow validity/NLL | Gate must decide over CFG | NOT consumed by Gate; checkers legacy-only; no CFG input |
| Drop correctness | Gate must decide | NOT Gate-verified; drop_elaboration legacy-only, no checker anywhere |
| Provenance | Gate must verify (sole trusted FactId table) | WORKING-TREE implementation present end-to-end; needs verification (see §6 audit) |
| Accept / Reject / Unavailable | Gate must expose tri-state channel; Unavailable never success | NOT established as a proper channel: Unavailable currently success:true + prints ACCEPT; verdict oracle-dependent |

---

## 6. Audit — safety-obligation closed set (21)

Extracted from `spec/04_ownership.md` (+ `04_ownership_freeze.md`).

**INV-MEM-01..10** (spec `:24-33`, `:331-340`): NO UB / explicit ownership / safe borrowing / deterministic destruction / no use-after-move / no use-after-drop / no data races / no leaks / no double-free / no dangling.
**INV-MOVE-01** (`:155,:341`) partial move; **INV-MOVE-02** (`:173,:342`) reinit after move.
**INV-BORROW-01..06** (`:190-195,:343-348`): one &mut or many & / not outlive owner / no move-while-borrowed / no mutate-while-shared / no two &mut / &mut exclusive.
**INV-NLL-01** (`:246,:349`): borrow active until last use.
**INV-DROP-01** (`:292,:351`): deterministic documented drop order.
**INV-CLOSURE-01** (`:271,:350`): closure capture follows borrow rules.
Freeze rules: RULE 1-6 (`:36-62`), §3.1 borrow-checker mandate (`:67-69`), §3.2 lifetime inference (`:71-73`), §3.3 MIR move tracking (`:75-77`).

## 7. Audit matrix (Specified / Producer / Checker / Production path / Gate evidence)

Pattern per obligation (verified with `grep`: `arena_to_mir.rs` contains ZERO calls to `validate_nll`, `borrow_check`, `elaborate_drops`, `polonius`, `region_inference`; those run only in legacy `ast_to_mir.rs:587-635`, which `main.rs` does not execute):

| Invariant | Specified | Producer | Checker | Production path | Gate evidence |
|---|---|---|---|---|---|
| INV-MEM-02,03,05,06,07,10 | yes | ownership.rs:1581+/ownership_context.rs:131,157,175 | oracle pass | S: oracle print-only (halt only via gate aggregate) | aggregate `oracle_valid` only |
| INV-MOVE-01/02 | yes | moved_fields ownership_pass.rs:36,810 | oracle (reinit ownership_pass.rs:363-369) | S: oracle only | aggregate only |
| INV-BORROW-01..06 | yes | ownership_context.rs:157,175; BorrowData mir.rs:283 | oracle; borrow_check.rs:2449 (legacy) | S: oracle only | aggregate only |
| INV-NLL-01 | yes | update_last_use ownership_pass.rs:277-279 | nll.rs:1458 (legacy) | S: oracle liveness only | no CFG/NLL surface |
| INV-MEM-04, INV-DROP-01 | yes | drop_elaboration (legacy) | NONE | NONE | NONE |
| INV-MEM-08, INV-MEM-01 | yes | NONE | NONE | NONE | NONE |
| INV-MEM-09 double-free | yes | drop_elaboration (legacy) | **NONE ANYWHERE** | NONE | NONE |
| Provenance/FactId | NOT in spec | semantic_arena.rs:3014-3026,5382-5393 | gate OGA cross-check ownership_gate.rs:236-307 | **S: full end-to-end** | **dedicated verdict surface** |
| INV-CLOSURE-01 | yes | — | oracle (guard positive-only) | S: oracle only | aggregate only |

## 8. Claimed vs NOT PROVEN (freeze/spec assert enforcement; shipping path lacks it)

1. **INV-MEM-09 double-free** — freeze `04_ownership_freeze.md:88` "✅ Enforced"; spec §8.2 `:289`. Evidence: NO detector anywhere, only positive-path tests. **CLAIMED / NOT PROVEN** (strongest).
2. INV-MEM-07 data races — freeze `:89` "✅"; dedicated BorrowConflict checker legacy-only; oracle-aggregate. **CLAIMED / NOT PROVEN** (dedicated surface).
3. INV-MEM-05 use-after-free — freeze `:87` "✅"; the labeled borrow checker runs legacy/cert paths only. **CLAIMED / NOT PROVEN** (dedicated surface).
4. §3.1 borrow checker MUST enforce RULE 2 at compile time (`:67-69`) — RULE-2 checker off shipping path. **CLAIMED / NOT PROVEN**.
5. §3.3 MUST track moves at MIR level (`:75-77`) — moves tracked at AST/arena level; MIR-level facts legacy-only. **CLAIMED / NOT PROVEN**.
6. INV-NLL-01 — no NLL/CFG analysis on shipping path. **CLAIMED / NOT PROVEN**.
7. §11 enforcement list (`:357-362`) — certified paths run the legacy dataflow; gate absent from list. **CLAIMED / NOT PROVEN** as written.
8. INV-MEM-04/08, INV-DROP-01 — no checker on any path. **NOT PROVEN**.
9. "No null references ✅ Enforced" (`freeze:91`) — Option machinery, outside gate scope; listed for completeness. **CLAIMED / NOT PROVEN** by ownership stack.

## 9. Proven at production path (accurate, not uniform-negative)

- **Provenance/FactId chain** — the only invariant with a dedicated gate verdict surface (`canonical_ok`; `src/ownership_gate.rs:281-283`), fully wired on main.exe (record → materialize → verify → hard exit).
- **Gate Unavailable input policy** — never-fabricate input gate (`src/ownership_gate.rs:195-222`) fed real inputs at `src/main.rs:808-821`.
- **Oracle-class haltable aggregate** — INV-MEM-05/06/10, INV-MOVE-01/02, INV-BORROW-01..06 do halt via the aggregate `oracle_valid` (main.rs:845-855): proof of the aggregate class, not per-invariant surfaces.

**Epistemic caveat (kept):** provenance chain, gate wiring, and `BorrowData.fact` are uncommitted working-tree content (`ownership_gate.rs` untracked; `git log -S "OGA-07"` = 0 commits). "Proven at production path" = reachable in the current working tree, NOT attested in any commit.

---

## 10. Hard boundaries (non-negotiable)

- No production code, no tests, no cargo, no xtask, no commit during R0.
- No relabeling of borrow_check/ownership_guard/OwnershipPass as Gate authority.
- No safety claim appears in this document unless marked CURRENTLY VERIFIED; all others are CONTRACT REQUIRED or CURRENTLY IMPLEMENTED.
- No M7/M8/M9 work. No RES-6. No recreation of e5_*/e8_*/OGA-07 as contract evidence.

---

## 11. Sequence (frozen)

```
R0 Contract Freeze      ← this document
      ↓
Architectural review    (Team 1 vs code, read-only)
      ↓
Implementation contract
      ↓
Gate implementation
      ↓
Behavioral tests
      ↓
M6 Behavioral Verification
      ↓
M7
```

No step may be skipped.

---

## 12. Review handoff

After ratification, Team 1 reviews this document **against the code** (read-only) before any implementation contract is drafted. The review verifies each `CURRENTLY IMPLEMENTED` and `CONTRACT REQUIRED` claim's file:line basis and flags any claim that overstates current behavior.