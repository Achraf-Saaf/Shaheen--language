# BATCH-2 / BATCH-3 — CONSOLIDATION REVIEW (R0)

> Status: **READ-ONLY CONSOLIDATION REVIEW — AWAITING LEAD AUTHORIZATION**.
> No source changes, no test changes, no commits, no new contract, no new
> authority, no producer changes. BATCH-1 is CLOSED / VERIFIED / FROZEN and is
> NOT reopened. Suite state locked at (lib 1787/0/7, gate 84/0).
> Authority: the Lead's BATCH-2/3 Consolidation Review order (🔓, Read-Only).
> Every claim below is grounded in the working tree at the cited `file:line`.

---

## 1. Current Evidence

### 1.1 The single verdict surface (shared by B2 + B3)
- `overall_verdict` (`ownership_gate.rs:885-899`, invoked :2912): **any Failed
  ⇒ Reject; else any Unavailable ⇒ Unavailable (never Accept); only all-Satisfied
  ⇒ Accept.** Documented precedence at :881-884.
- Driver enforcement is real and driver-level: `pipeline_decision`
  (`ownership_gate.rs:920-932`, pure) → `Halt{exit_code:1}` Reject /
  `Halt{exit_code:2}` Unavailable; the driver exits at `main.rs:917/:933`,
  making :943+ (canonicalize → optimize → `mir_to_ir` at :1031, codegen :1062)
  unreachable on un-forced Reject/Unavailable. `--force` is consequence-only
  (never rewrites the verdict — `ownership_gate.rs:902-932`; tests
  :3719-3741, :3743-3761, :4775-4826).

### 1.2 How evidence-silence is graded TODAY (post-BATCH-1)

| Silence class | Current grading | Provider |
|---|---|---|
| Move carrier present but `fact: None` | **false-Move ⇒ Failed** | UAM :1516-1541; MOVE :1681-1694 |
| Move: unresolved TYPE class (B2) | Unavailable (`OGA_MOVE_UNRESOLVED`) | MOVE :1726/:1807/:1827 |
| Move: duplicate execution (>1) | false-Move ⇒ Failed | MOVE :1762-1778 |
| Borrow **projected** row `fact: None` / absent / unanchored | `OGA_BORROW_UNRESOLVED` ⇒ Unavailable | BORROW :1985-2068 (BATCH-1 split) |
| Borrow **whole-place** row `fact: None` | false-record ⇒ Failed (byte-identical) | BORROW :2000/:2028/:2056 |
| **OGA-07 2b-i/2b-ii**: emitted borrow with no row; ANY row `fact: None` / invalid / unanchored — **NO `is_partial` exemption** | **HARD REJECT ⇒ OGA-PROV Failed ⇒ overall Reject** | :2716-2791, :2888-2907 |
| NLL marker-less target | uncovered/gap ⇒ **Unavailable** (:2226-2235); **never a claim** (E5, `detector_nll.rs:594-606`); violations admitted only for marked targets (:199-244) | `detector_nll.rs`, `evaluate_nll` |
| DBLFREE untracked/ambiguous/no-drop-class | labeled `DBLFREE-EVIDENCE` gap ⇒ Unavailable (precedent) | :1126/:1179/:1235/:1401-1415 (Model A fixpoint :1270-1455) |

**Critical masking finding:** after BATCH-1, a projected borrow whose row is
canonically silent (e.g. golden `&ن.حقل`) grades **BORROW=Unavailable** but the
**same row violates OGA-07** (:2742-2791, no `is_partial` predicate) →
**OGA-PROV=Failed → overall Reject**. The honest Unavailable never survives to
the final verdict today. This is the *incoherence* at the heart of BATCH-2.

### 1.3 Shipping building blocks available for safe gate-owned derivation (no new authority)
- `Place` with full projections (`mir.rs:284`), `borrow_source`
  (`mir.rs:615`, a marker-independent "reference → source root" record, populated
  `ast_to_mir.rs:2015-2018,2063-2066`), `move_records`/`drop_records`
  (`mir.rs:595/:599`), `StorageLive/Dead` surface (`detector_nll.rs:375-388`).
- `func.build_cfg()` (`mir.rs:768-838`); `MirCfg::build`
  (`mir_cfg.rs:28-78`, the DBLFREE Model-A authority, consumed at
  `ownership_gate.rs:1279`).
- Fixpoint machinery: `DataflowAnalysis` trait + `DataflowSolver`
  (`mir.rs:1030-1097`) and the shipped marker-agnostic `LivenessAnalysis`
  example (`mir.rs:1101-1155`) — NOT yet consumed anywhere; unused building block.
- The DBLFREE precedent itself: gate-owned derived evidence with strict labeled
  EVIDENCE-gap discipline (`ownership_gate.rs:1270-1455`) is the ratified model
  for "derived ≠ canonical, never fabricated".

### 1.4 BATCH-3 enforcement evidence TODAY — what is proven vs missing
- Proven at unit level: verdict→PassResult mapping (:3002-3033), pure
  `pipeline_decision` rule (:920-932), `--force` consequence-only (:3719-3826).
- **Missing:** `main.rs` has NO `#[cfg(test)]`; `tests/*.rs` has ZERO references
  to `ownership-gate`/`GateVerdict`/`OwnershipForward`; the driver is
  binary-private (`real_main`); no subprocess test asserts exit 1/2 before
  Optimization/mir_to_ir. Subprocess precedent exists:
  `tests/harness/run_phase2_tests.rs:29-32`.

---

## 2. BATCH-2 Remaining Work

Scope (Evidence-Silence Completion — the DBLFREE precedent applied to
UAM/MOVE/BORROW, with the strict doctrine from the Lead's questions).

**The Fail-vs-Unavailable doctrine** (the Lead's "حقيقة لا وجود لها" vs
"حقيقة لم تُنقل") — concrete decision rule:

| Class | Meaning | Outcome |
|---|---|---|
| **Contradiction** | record carries a `fact` that is broken (FactId not in table / unanchored / kind-mismatch) or a 1:1 duplicate/overserve | **Failed** — concrete counter-evidence (already correct today; unchanged) |
| **Not transferred** | an ANCHORED canonical event provably exists for the same execution, but the carrier record's `fact: None` | **gate-owned derived binding** (`Derived-MIR` provenance label) ⇒ Satisfied — *evidence derived from data already inside the gate* |
| **Does not exist** | no anchored canonical event matches, anywhere | **labeled EVIDENCE gap** ⇒ Unavailable — never false-Move, never fabricated |

**Concrete work items (bounded — 5 items):**
1. **UAM** :1516-1541 and **MOVE** :1681-1694 — split `fact: None` into the
   Not-transferred / Does-not-exist classes above. Derived binding must be a
   MUST-proof: unique anchored event match (place+location+Move-class) + the
   existing `executed_per_fact` 1:1 guard + `canonical_ids` anchor; any
   ambiguity ⇒ labeled gap, never satisfice.
2. **OGA-07 coherence** (:2716-2791) — align the cross-check with the BORROW
   grading split: a **projected** row with `fact: None`/unresolved is the known
   authority-channel silence ⇒ grade evidence gap (**Unavailable**) so the honest
   BATCH-1 outcome reaches the final verdict (capped, never Accept). **Whole-place**
   rows keep `false record` / OGA-07 HARD REJECT (byte-identical). No BATCH-1
   projection semantics touched — the `is_partial` predicate (:1943) already exists.
3. **NLL marker-less** — explicitly **EXCLUDED from derived verification** in this
   batch: a must-proof lifetime end where no marker exists requires a new
   contract-documented end-point definition (extreme fabrication risk, cf. §R).
   Scope is limited to reason-string/label precision. Marker-less stays an honest
   Unavailable (already correct).
4. **Provenance labels** — diagnostics/report carry `Canonical` vs `Derived-MIR`
   on every place-binding verdict.
5. **Battery** — golden drives where the arena is fact-silent (struct-literal
   moves, field moves, `&ن.حقل`) proving each lands on a precise labeled
   outcome; invariant tests: *derived ≠ canonical*, *no fabricated verdict*,
   *no Accept without concrete evidence*.

**Frozen, out of B2:** producers, `detector_nll.rs`, `mir.rs`,
DROP/DBLFREE internals, `evaluate_drop`, `MirMoveRecord`/`MirDropRecord`
definitions.

---

## 3. BATCH-3 Remaining Work

Scope (this review takes ONLY the enforcement-evidence slice, not the original
counter-consolidation half).

**What must be proven (trace, per the Lead):**
> real `.sha` program → real driver (`main.rs:803-941`) → verdict → halt before
> Optimization / `mir_to_ir` (`4c️⃣` :1031, `6️⃣` :1062), and `--force` bypass.

- Missing test evidence (nothing exists today, §1.4): exit **1** (Reject) and
  exit **2** (Unavailable) with Optimization/mir_to_ir markers and
  `--verbose` pass lines ABSENT; Accept → exit 0 with markers PRESENT;
  `--force` on Reject/Unavailable → exit 0 with override label
  (`ACCEPT-BY-FORCE`/`CONTINUE-BY-FORCE`) and backend runs.
- **Minimal harness (zero production change):** subprocess e2e on
  `target/debug/shahin.exe` (pattern `tests/harness/run_phase2_tests.rs:29`)
  with `.sha` fixtures; assert on exit code + presence/absence of stable
  markers (prefer `--verbose` pass names over emoji output).
- In-process alternative (needs a lib driver entry — a production refactor) is
  **not** the minimal path; optional and out of the core scope.

**Critical B3 dependency on B2:** the driver always supplies a canonical table
from real sema (`main.rs:822-829`), so an **overall-Unavailable (exit 2)** is
unreachable from real source under today's grading — a projected-borrow program
is hard-Rejected by OGA-07 instead. BATCH-2 item 2 is what makes a REAL program
reach exit 2 (the field-borrow case). Without B2, only exit 1 is provable e2e.

---

## 4. Shared Dependencies

| Dependency | B2 needs | B3 needs | Shared? |
|---|---|---|---|
| One verdict surface (`overall_verdict` :885) + one halt path (`pipeline_decision` :920, driver :899-941) | re-labeled verdicts must be enforced | proves the enforcement | **same surface, complementary** |
| Honest overall-Unavailable reachable from a real program | field-borrow case ⇒ Unavailable (item 2) | required for the exit-2 e2e | **B3's exit-2 evidence depends on B2 item 2** |
| e2e harness + fixtures | demonstrates derived-gap programs halting before backend | the harness itself | **B2 reuses B3's scaffold** |
| Place identity (`Local + Projection*`, BATCH-1, closed) | names places in derived evidence | positions fixtures | already landed |
| Frozen set (producers, `detector_nll.rs`, DROP/DBLFREE) | same | same | identical boundary |

No conflicting touch-set: B2 touches *grading* inside `ownership_gate.rs`; B3
touches *only a new test file*. No ordering hazard: the B3 harness can be
written first and de-risks B2.

---

## 5. Can They Be Batched?

**YES.** Explicit answer to the Lead's question.

Rationale:
1. They are **two halves of the same defect**: today a real program that should
   be an honest Unavailable is either (a) *masked* into a hard Reject by OGA-07
   (:2742-2791) — the B2 incoherence — or (b) not *provably* halted at the
   driver — the B3 evidence gap. Both are "gate verdict truthfulness + reach",
   not separate features.
2. **Disjoint touch-sets** (grading inside a permitted file vs one new test
   file) — no handshake risk at the code level.
3. **Strong mutual evidence coupling**: B2 item 2 is required to make B3's
   exit-2 e2e obtainable from a real program (§3); B3's harness gives B2's
   re-labeled verdicts their enforcement demonstration (§4). Merging produces a
   stricter proof than either alone.
4. **Same frozen boundary**, same suite command, same evidence-report template.

The merge MUST carry explicit boundaries (else it collapses into the risk of
the original BATCH-2):
- B2 = the five bounded items only; B3 = the enforcement-evidence slice only
  (no counter-consolidation).
- NLL marker-less derived-lifetime is EXCLUDED (honest gap stays);
  `detector_nll.rs`/`mir.rs`/producers stay frozen.
- BATCH-1 projection semantics untouched; whole-place grading byte-identical.
- `evaluate_drop` and all DBLFREE internals untouched.

---

## 6. Recommended Batch

**MERGED — "BATCH-2/3 — OGA Evidence-Silence & Enforcement Coherence."**
(If the Lead declines a merge, fallback order: **BATCH-3 alone** is the safest
small batch — it de-risks everything and builds the scaffold B2 reuses; BATCH-2
alone is the honest-truthfulness pick but is the authority-boundary-adjacent one.)

Internal sequencing (executed as one WP):
1. **B3 harness first** — subprocess e2e on CURRENT behavior: proves Reject
   exit 1 + Accept exit 0 + `--force`; documents that exit 2 is not yet
   reachable from real source (captured as pre-change evidence).
2. **B2 grading + labels** (items 1, 2, 4) and precise NLL reason strings
   (item 3-bounded).
3. **B3 exit-2 e2e now reachable** via the real field-borrow fixture.
4. Full regression, invariant battery, evidence report → **STOP**.

## 7. Production Touch-Set (merged batch — explicit)

**In:**
- `src/ownership_gate.rs` — the five B2 items (derived-binding split for
  UAM/MOVE `fact: None`; OGA-07 projected-silence coherence; provenance labels;
  battery + invariants). NOT touched inside the file: `evaluate_drop`,
  DBLFREE logic/`DblfreeState`, `MirMoveRecord`/`MirDropRecord` shapes.
- ONE new subprocess test file + its fixture corpus
  (e.g. `tests/ownership_gate_e2e_halt.rs` + `.sha` fixtures under
  `tests/fixtures/`). No `main.rs` production change on the minimal path.

**Frozen / out (identical to every prior batch):** `semantic_arena.rs`,
`arena_to_mir.rs`, `mir.rs`, `type_properties.rs`, `mir_to_ir.rs`,
`detector_nll.rs` (STAYS frozen — NLL derived-lifetime excluded),
`security_validator.rs`, `qamar/runtime.c`, `ownership_pass.rs`, all
`pass_manager` internals, `evaluate_drop`/`drop_records`/`MirDropRecord`.
No new contract, no oracle, no second authority, no producer repair, no MIR
rewriting in the gate. No commits unless the Lead's execution order authorizes.

## 8. Risks (merged batch)

| Risk | Mitigation |
|---|---|
| **Derived-binding fabrication** (the #1 authority-boundary risk): a derived Satisfied for a move whose event does not truly exist could fake evidence | binding is a MUST-proof: unique anchored event match + place/location/Move-class + `executed_per_fact` 1:1 + `canonical_ids` gate; any ambiguity ⇒ labeled gap (Unavailable), never Satisfied; `Derived-MIR` label is mandatory; invariant test "no Accept without concrete evidence" pinned |
| **OGA-07 coherence change weakens real broken-binding detection** if `fact: None` ever meant a lost real link rather than producer silence | derive-first rule: if an anchored event exists the binding applies, else Unavailable (halt). Worst case flips Reject→Unavailable — **still halts, never Accept**; whole-place rows keep the hard Reject |
| **Loop/path-sensitivity in any new analysis** | no new fixpoint is introduced for NLL; the only derived logic is the unique-match binding over static records (no CFG walk); DBLFREE Model-A discipline is reused only where it already exists |
| **NLL derived-lifetime temptation** | explicitly EXCLUDED; marker-less stays honest Unavailable — a future decision, not this batch |
| **e2e subprocess brittleness** (emoji/locale output) | assert exit codes + stable marker strings or `--verbose` pass names; harness must pre-build `shahin.exe` (existing precedent) |
| **`emit_gap` reachability asymmetry** (`detector_nll.rs:377-389` scans all blocks vs reachable-only coverage :424-443) | NOT touched (NLL excluded); documented here so a future batch fixes it deliberately, not blindly |

## 9. Definition of Done (merged batch)

1. Every UAM/MOVE carrier with `fact: None` resolves to either a gate-owned
   **`Derived-MIR` Satisfied** (anchored event provably exists, unique match) or
   a **labeled EVIDENCE gap (Unavailable)** — **zero blanket false-Move Rejects**
   on arena-silent moves.
2. Projected-borrow channel silence is coherent end-to-end: BORROW Unavailable
   AND OGA-07 grades it Unavailable (no masking into Reject); whole-place rows
   stay false-record / OGA-07 HARD REJECT — byte-equal preservation tests.
3. Provenance labels distinguish **Canonical** vs **Derived-MIR** in every
   place-verdict diagnostic/report.
4. Invariant battery green: derived ≠ canonical; no fabricated verdict; **no
   Accept without concrete evidence**.
5. e2e battery green: real `.sha` → Reject **exit 1**, Unavailable **exit 2**,
   Accept **exit 0**; `4c️⃣`/`6️⃣` and `--verbose` optimization lines ABSENT on
   un-forced Reject/Unavailable and PRESENT under `--force` (with override
   label); captured in the evidence report.
6. Frozen set untouched; BATCH-1 projection semantics untouched; NLL
   derived-lifetime explicitly out-of-scope.
7. Full lib suite (1787+n) and gate suite (84+n) green, zero warnings in
   touched files, evidence report + closure package submitted.
8. **STOP — AWAITING LEAD AUTHORIZATION** (no commits).

---

## STOP — AWAITING LEAD AUTHORIZATION

Read-only consolidation review complete. Nothing else was run; no gate was
opened; no file changed beyond this document. The recommendation is
**YES, merge BATCH-2 + the enforcement slice of BATCH-3** into one bounded WP,
with explicit boundaries: B2 = the five items (derived/gap split for
`fact: None`, OGA-07 projected coherence, NLL labeling-only, provenance labels,
battery); B3 = the subprocess e2e halt evidence ONLY.