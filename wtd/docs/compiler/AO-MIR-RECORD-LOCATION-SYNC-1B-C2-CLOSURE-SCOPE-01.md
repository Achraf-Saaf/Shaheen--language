# AO-MIR-RECORD-LOCATION-SYNC-1B - C2 Closure Scope - 01

*Stage:* `AO-MIR-RECORD-LOCATION-SYNC-1B` (record <-> location synchronization).
*Classification:* SCOPE / PROPOSAL (docs-only). No source, test, MIR, gate, or Git change.
*Status:* **APPROVED and EXECUTED (2026-10-17)** - package A-E implemented and verified; closure record at `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-01.md`.
*Prepared:* 2026-10-17.
*Predecessors:* `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-READONLY-REVIEW-01.md`,
`AO-MIR-RECORD-LOCATION-SYNC-1B-C2-MOVE-PATH-SENSITIVITY-01.md`,
`AO-MIR-RECORD-LOCATION-SYNC-1B-C2-E1-ADJUDICATION-01.md` (RATIFIED 2026-10-17).

---

## 1. Objective

Formally close **C2** - the record <-> location maintenance class of the `1B` defect
family ("MIR record <-> location staleness"). This scope:

1. records the read-only finding that C2's *minimal mechanism* is already present in the
   working tree;
2. pins the closure conditions with tests (the parts that are still missing);
3. pins the owner-ratified coupling witnesses;
4. attaches the corpus evidence.

**No production change is expected.** This scope is test-only plus evidence.

---

## 2. Current state (read-only findings, this pass)

All line numbers are from the current working tree (uncommitted 1B work included).

### 2.1 Minimal mechanism - present

| Path (unmaintained at review time) | Status now | Evidence |
|---|---|---|
| P1-P3 lowering `optimize_mir` | maintained | `src/ast_to_mir.rs:6971` calls `optimize_mir_maintaining_records` (`src/mir_optimize.rs:1952`), then `renumber_blocks` (`src/ast_to_mir.rs:6993`) |
| P4 `insert_automatic_drops` | maintained | `src/nll.rs:1497` calls `apply_statement_remap` |
| P5 `elaborate_drops_in_mir` | maintained | `src/drop_elaboration.rs:878` calls `apply_statement_remap` |
| P6 `insert_drop_flag_inits` (prepend) | maintained | `src/drop_elaboration.rs:942` calls `apply_statement_remap` |
| P7-P9 DCE / canonicalize | maintained | `apply_dce_index_shifts` (`src/mir.rs:437`); canonicalize re-anchor/orphan (`src/mir_canonicalize.rs:147`, `:545`) |

Primitives: `apply_dce_index_shifts` (`src/mir.rs:437`), `apply_statement_remap`
(`src/mir.rs:498`).

### 2.2 Orphan reporting (condition C4) - present

`C2-READONLY-REVIEW-01` section 8 item (3) claimed the gate "never references
`ORPHAN_SENTINEL`", so an orphaned move record was silently ignored. **This is now
stale.** The gate:

- skips an orphan in the UAM scan (`src/ownership_gate.rs:1838`) - an orphan is not a
  valid move point;
- **reports** an orphan as an unserved record: `false_move_count += 1` with diagnostic
  `OGA_MOVE_FALSE_MOVE` (`src/ownership_gate.rs:2175-2187`);
- mirrors the same rule for borrow rows (`src/ownership_gate.rs:2519`).

So an orphaned move record is **fail-closed and reported**, not silently ignored.

### 2.3 Canonical witness W1 - false reject fixed

W1 (a dead local removed by the lowering DCE, followed by a move) previously produced
`verdict=Reject` on the default path with a stale record (`C2-READONLY-REVIEW-01`
section 6.1). Current measurement, binary
`A:\opencode_tmp\shahin_t2\debug\shahin.exe`, probe `A:\opencode_tmp\c2probe_c.sha`:

| mode | verdict | false_move | uam_checked | moves_classified |
|---|---|---|---|---|
| default | **Accept** | 0 | 1 | 1 |
| `SHAHIN_NO_MIR_OPT=1` | **Accept** | 0 | 1 | 1 |

=> the false reject is gone, no stale record is emitted, and the A/B lever no longer
changes the verdict (condition C2). **But there is no regression test in `tests/` that
reproduces W1** (condition C1 is not yet formally met - see section 3).

### 2.4 Coupling (owner ruling C2-E1, RATIFIED) - satisfied

`C2-E1-ADJUDICATION-01` section 5 showed that all three witnesses were rejected only by a
spurious `FALSE-MOVE` (`uam_checked=0`, sole failing obligation `OGA-MOVE`), i.e. a sound
verdict on unsound evidence, and that removing that signal without fixing UAM would be
**fail-open** (false `Accept`). Current measurement of the same four witnesses:

| witness | verdict | failing obligation | `uam_checked` | `false_move` | `OGA-MOVE` |
|---|---|---|---|---|---|
| U3 | Reject | **OGA-UAM** | 1 | 0 | Satisfied |
| U2 | Reject | **OGA-UAM** | 1 | 0 | Satisfied |
| C2 | Reject | **OGA-UAM** | 2 | 0 | Satisfied |
| E1 | Reject | **OGA-UAM** | 1 | 0 | Satisfied |

=> the rejects are now carried by the **genuine** UAM obligation (canonical-coordinate
UAM, clause (i)), and the move is preserved across constant folding (clause (ii); E1
still rejects even though it reports `0 true Move(s)`). **The ratified coupling is
satisfied.** This corroborates that there is no residual fail-open hole.

Witness sources (verbatim) are in `C2-E1-ADJUDICATION-01` section 7 (U2/U3) and sections
3-4 (C2/E1); the run used copies under `A:\opencode_tmp\c2scope\`.

### 2.5 Identity retirement - not required, not adopted

`C2-READONLY-REVIEW-01` section 8 concludes identity (`MoveId` + `retired`) is **not
required** by any analysed path; it is also deliberately not adopted
(`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` section 2.2). This scope does not revisit
that decision.

---

## 3. Closure conditions (from `C2-READONLY-REVIEW-01` section 8) and status

- **(C1)** a regression test reproducing W1 must exist and be green after the fix.
  **NOT MET** - no such test exists in `tests/` (verified: no test references
  `move_records` / `ORPHAN_SENTINEL` / record staleness).
- **(C2)** the A/B lever (`SHAHIN_NO_MIR_OPT`) must no longer change the verdict for W1.
  **MET** (section 2.3); to be pinned by a test.
- **(C3)** the in-range checker must be run over the full corpus + witness set with
  `stale = 0`, and the corpus extended so meaningful move coverage exists.
  **PARTIALLY MET.** Measured this pass with `A:\opencode_tmp\c2_move_inrange.ps1`:
  - corpus `A:\wtd\wtd` (459 `.sha` files): `files_with_move_records=2 checks=2
    (nonterminal=0 terminal=2) STALE=0 OOR=0` -> **`stale = 0` confirmed, but coverage
    is effectively nil** (2 terminal records only; no non-terminal move record is
    exercised by the repository corpus).
  - witness set `A:\opencode_tmp\c2scope` (U3/U2/C2/E1): `files_with_move_records=4
    checks=5 (nonterminal=4 terminal=1) STALE=0 OOR=0` -> the checker is live and the
    witnesses do carry non-terminal moves, with no staleness.
  => the "`stale = 0`" half of C3 holds; the "meaningful move coverage" half does **not**
  yet hold for the repository corpus and is part of the proposed work (item E).
- **(C4)** orphaned move records must be reported. **MET** (section 2.2); to be pinned by
  a test.

---

## 4. Proposed bounded scope (test-only + evidence)

| # | Item | Kind | Pins condition |
|---|---|---|---|
| A | Regression test reproducing W1: dead local removed by the lowering DCE, then a move -> `Accept` on the default path | test | C1 |
| B | Same shape under `SHAHIN_NO_MIR_OPT=1` -> identical verdict (the A/B lever must not change it) | test | C2 |
| C | Pin the ratified coupling witnesses (U3/U2/C2/E1) -> `Reject`, and assert the failing obligation is `OGA-UAM` and `OGA-MOVE` is `Satisfied` with `false_move = 0` | test | coupling |
| D | Pin orphan reporting: a move record whose serving instruction is gone is reported `OGA_MOVE_FALSE_MOVE` (fail-closed), non-vacuously | test | C4 |
| E | Run `c2_move_inrange.ps1` over the corpus + witnesses; require `stale = 0` and `oor = 0`; confirm non-trivial move coverage | evidence | C3 |

Proposed deliverables: one new integration test file (name to be fixed at authorisation,
e.g. `tests/1b_c2_record_sync.rs`) and a short **closure record** doc
(`...-C2-CLOSURE-01.md`) stating the conditions met and the evidence, plus the tracker
row.

---

## 5. Non-goals / out of scope

- No `src/` (production) change; no change to `Accept`/`Reject`/`Unavailable`, verdict
  precedence, gate obligation/diagnostic formats, or drop semantics.
- No identity retirement (`MoveId` + `retired`).
- No C1-4 statement half (deferred; necessity not proven).
- No diagnostics-quality item (`E40001` -> `E30003` with real span/name) - separate scope.
- No `--arena` changes (arena stays experimental).
- No Git mutation (no `add`/`commit`/`checkout`/`stash`/`reset`/`clean`).

---

## 6. Risks / open questions

1. **A/B lever in a test.** `SHAHIN_NO_MIR_OPT` is read at runtime; a Rust integration
   test must set it per-process (for example via `std::process::Command::env` on a child
   run of the CLI), not via `std::env::set_var` racing other tests in the same binary.
   To be confirmed before coding.
2. **Witness source embedding.** W1 and U2/U3/C2/E1 live outside the repo
   (`A:\opencode_tmp\...`). The tests must embed the sources inline (Arabic via
   `\u{...}` escapes, ASCII-only source files), not depend on the temp dir.
3. **Orphan-pinning (D) level.** Easiest is a unit test constructing an orphaned
   `MirMoveRecord` and asserting the gate reports `OGA_MOVE_FALSE_MOVE`. Confirm the
   gate entry point that is callable from a unit/integration test.
4. **C3 runtime / coverage.** The corpus sweep is O(files x exe); the "meaningful move
   coverage" bar (currently tiny) may require adding move-heavy fixtures. Confirm the
   bar with the owner.

---

## 7. Acceptance criteria

- A/B/C/D tests are green and **non-vacuous** (each asserts the negative side too, for
  example that a stale/orphan case would have failed).
- C3: `stale = 0` and `oor = 0` over the corpus + witness set.
- No verdict change for the existing suite; the 28 pre-existing lib failures are
  untouched.
- No `src/` diff attributable to this scope.

---

## 8. Authorisation request

Owner: **approve**, **decline**, or **amend** the scope above. On approval, execution
proceeds one item at a time (A..E), each with its own evidence, and then a C2 closure
record is issued. No code starts before approval.

---

## 9. Provenance

- Binary: `A:\opencode_tmp\shahin_t2\debug\shahin.exe`
  (`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`).
- W1 probe: `A:\opencode_tmp\c2probe_c.sha`.
- Coupling probes (reconstructed from the predecessor docs):
  `A:\opencode_tmp\c2scope\{U3,U2,C2,E1}.sha`; raw gate output in the same directory.
- In-range checker: `A:\opencode_tmp\c2_move_inrange.ps1`; corpus sweep result
  `A:\opencode_tmp\c2scope\C3_corpus_inrange.txt` (`STALE=0` / `OOR=0`; move coverage
  effectively nil: 2 terminal records in 459 files).
- All measurements in this document are read-only; no repository file was modified to
  produce them.
