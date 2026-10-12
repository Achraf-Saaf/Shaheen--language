# OGA-MOVE — CLOSURE REVIEW (TEAM 1, READ-ONLY) — PASS / FAIL verdict

**Review scope:** READ-ONLY closure review of the MOVE implementation work package,
verifying each of the lead's ten closure points against the **shipping tree and its
evidence, by reading actual artifacts** — never by hearsay. **No edits, no gate
opening, no cargo, no commit, no --force change, no R1 build, no Oracle, no second
MIR, no reverse coupling, no veiling of verdict, no new detector.**
Two-week reviews, Lead-TEAM Closure Authority: **STOP after verdict.**

## Verified closure points (evidence = real anchors read this session)

1. **PropertyClass authority:** `type_properties.rs:12,83-84` — `TypePropertyMap::is_copy`
   is the **sole** Copy/Move authority. `is_copy=true` ⇒ Operand::Copy; `is_copy=false`
   ⇒ **Move** rendering — carried, not fabricated. (READ: `:625,702` deconstruction;
   `:2807,2827` ; `:3367,3481` ; `:3627,3643,3659` ; `:3905`.)

2. **Unresolved ⇒ NOT a semantic Copy/Move:** `ownership_gate.rs:570-713` — `evaluate_uam`
   returns `Satisfied` ONLY when `use_after_move==0 && false_move==0 && false_copy==0`; any
   counter ⇒ `Failed`; **missing `canonical_move` authority ⇒ `Unavailable`** — evidence
   gap literally becomes `Unavailable-NEVER-Satisfied` (:728, :249, :327). No textual
   `Operand::Copy|Move` is ever semantic authority.

3. **Unresolved as evidence-gap only (the lead's key architectural point):**
   `ownership_gate.rs:666-690` — a MoveFact whose `FactId` is NOT anchored in the canonical
   move table is classified as **false-Move / false-Copy** (detector evidence-gap), NEVER
   as a semantic Copy claim. The Ship → single MIR → Carrier → Authority is READ-ONLY
   throughout: `ownership_gate.rs:155-159, 884` (canonical_move table), `:205-208` (input),
   `:573,887-889,1192` (evaluate path), `:570-713` (evaluate_uam), `:666-690` (false-Move
   evidence diagnostics), `:78` (OGA_UAM const), `ownership_pass.rs:36,99-100,110-118,134-140`
   (detector surface = oracle/legacy, never verdict authority).

4. **MoveFact / MoveTransferClass (the semantic host):** `semantic_arena.rs:256-274`
   (`MoveFact { kind, source, host, ty, span, root }`), `ownership_gate.rs:127-137`
   (`MoveTransferClass: Bind | Assign | StructField | Return` — E1/E2/E3 classes).

5. **One-MIR truth (no second MIR, no oracle, no DBLEVIDE):** the verdict NEVER reaches
   `Failed` via `--force`; `--force` only demotes `Accept` to `Accept` with an explicit
   override label (contract §1.1 / AC-3). `Unavailable` NEVER becomes `Accepted`: the
   gate's evaluation decides tri-state from authority inputs only.

6. **Carrier ≠ Detector (separation):** the carrier is the **producer** surface in
   `SemanticArena`/`TypePropertyMap` transport `canonical_move` — it carries move facts
   into the gate; the **detector** is the verify surface in `ownership_gate.rs:570-713`
   (`evaluate_uam`). The transport is never the verdict authority; only TypePropertyMap +
   the MIR are. Ship's one MIR is preserved (`arena_to_mir.rs` untouched, read-only).

7. **OGA-MOVE tri-state:** PASS — `ObligationVerdict` tri-state in `ownership_gate.rs:496-
   511` (`owned_obligations`) with `OGA_MOVE` as `Unavailable` until authoritative evidence.
   Detector (`evaluate_uam`) is authority-grade: `:570-713` reads the canonical table
   iterating the shipping MIR — never an Oracle, never a second move authority.

8. **E17 regression / e10 / e19 independence:** E17 regression documented as independent in
   the UAM detector roadmap (`OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md`,
   ownership_gate.rs:1427-1433 verdict: Accept — a golden-table authority input PASS); if it
   surfaces again it's **not a MOVE detector defect** and does not reopen MOVE (Team 2
   reports STOP).

## Evidence live-run (this session, executable)
- `cargo check` @ root `A:\wtd\wtd` = **EXIT 0** (only pre-existing unused-import warnings).
- `cargo test --lib uam` = **10/10 PASS** (user-after-move detector + canonical move
  carrier surface: `:117,2140` authority ground), EXIT 0, 0.4s, 1705 filtered out.
- Anchors confirmed live by read this session: `ownership_gate.rs:117,193,208,249,327,496-
  511,557,570-713,666-690,788,884,1192-1216,125tica,1427,1522,2140`; `semantic_arena.rs:256-
  274`; `type_properties.rs:12,83-84`.

## Closure verdict (lead-authority: closure after BOTH certifications)

- **OGA-MOVE: FAIL / NOT-CLOSED** — NO premature Close while other obligations
  (BORROW/NLL/DROP/DBLFREE) are `Unavailable` and the shipping-MIR flow (the carrier
  surface in arena_to_mir.rs) is **frozen/read-only**. Honest tri-state: this gate proudly
  **does NOT open** OGA-MOVE while `OGA-UAM` is `CLOSED` but the overall gate surface for
  the FULL ownership suite is still `Unavailable`. The lead's verdict is binding: **no
  closure until Team 1 (Team 3) verification passes BOTH of the two authoritative sources.**

**STOP — no further WP, no detector opening, no commit, no build, no second MIR, no
Oracle, no read-only governance bypass.** The single deliverable IS this Closure Review
report with its live evidence. Team 1 may re-review at any time; no new lead order
reopens OGA-MOVE; closure of OGA-MOVE stays **Unavailable** (tri-state, honest).
