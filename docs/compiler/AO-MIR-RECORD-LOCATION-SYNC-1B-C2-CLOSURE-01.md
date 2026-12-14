# AO-MIR-RECORD-LOCATION-SYNC-1B - C2 Closure - 01

*Stage:* `AO-MIR-RECORD-LOCATION-SYNC-1B` (record <-> location synchronization).
*Classification:* CLOSURE RECORD (docs-only; the code artifacts are the tests and
fixtures listed in section 6).
*Status:* **CLOSED with evidence** - owner-authorized package A-E (2026-10-17).
*Scope:* `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-SCOPE-01.md`.
*Predecessors:* `...-C2-READONLY-REVIEW-01.md`, `...-C2-MOVE-PATH-SENSITIVITY-01.md`,
`...-C2-E1-ADJUDICATION-01.md` (RATIFIED).

---

## 1. What C2 is, and the outcome

C2 is the **record <-> location maintenance class** of the `1B` defect family: every
location-keyed `move`/`drop`/`borrow` record must point at the exact `(block, statement)`
of its serving instruction in the shipping MIR, or be explicitly orphaned
(`ORPHAN_SENTINEL`) - never left stale.

**Outcome.** The minimal record-maintenance mechanism is already present in the working
tree (P1-P6 maintained; orphans reported), the canonical false-reject witness W1 accepts
on both the default and the `SHAHIN_NO_MIR_OPT` path, and the owner-ratified coupling is
satisfied. This closure pins those properties with tests and records the evidence.
**No production (`src/`) change was needed.**

## 2. Closure conditions (from `C2-READONLY-REVIEW-01` section 8) - all MET

| Condition | Status | Evidence |
|---|---|---|
| **(C1)** a regression test reproducing W1 exists and is green | **MET** | `tests/cli_1b_c2_record_sync.rs::c2_w1_dead_local_then_move_accepts` (green) |
| **(C2)** the A/B lever `SHAHIN_NO_MIR_OPT` no longer changes W1's verdict | **MET** | `...::c2_w1_ab_lever_does_not_change_verdict` (green; identical `[GATE-STATS]`) |
| **(C3)** in-range checker over corpus + witness set with `stale = 0`, coverage extended | **MET** | section 3 |
| **(C4)** orphaned move records are reported | **MET** | `ownership_gate::tests::stage1a_move_record_with_no_serving_instruction_is_orphan_reject` (green) |
| **Coupling** (owner ruling `C2-E1`, RATIFIED) | **MET** | `...::c2_coupling_witnesses_reject_via_genuine_uam` (green) |

The mechanism itself (P1-P6 maintained, `ORPHAN_SENTINEL` consumed by the gate) was
established read-only in `...-C2-CLOSURE-SCOPE-01.md` sections 2.1-2.2.

## 3. C3 evidence (in-range checker, `A:\opencode_tmp\c2_move_inrange.ps1`)

| Run | Result |
|---|---|
| repository corpus `A:\wtd\wtd`, **before** this package | `files_with_move_records=2 checks=2 (nonterminal=0 terminal=2) STALE=0 OOR=0` |
| repository corpus `A:\wtd\wtd`, **after** this package | `files_with_move_records=5 checks=6 (nonterminal=4 terminal=2) STALE=0 OOR=0` |
| witness set `A:\opencode_tmp\c2scope` (U3/U2/C2/E1) | `files_with_move_records=4 checks=5 (nonterminal=4 terminal=1) STALE=0 OOR=0` |

=> `stale = 0` and `oor = 0` hold, and the corpus now carries **4 non-terminal move
records** (up from 0), so the check is no longer vacuous.

## 4. Executed evidence (commands and results)

- `cargo test --test cli_1b_c2_record_sync` -> **3 passed / 0 failed**.
- `cargo test --lib stage1a_move_record_with_no_serving_instruction_is_orphan_reject`
  -> **1 passed / 0 failed**.
- In-range checker runs as in section 3.
- Binary: `A:\opencode_tmp\shahin_t2\debug\shahin.exe`
  (`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`).

## 5. Findings / observations (recorded, not changed here)

1. **Pre-existing constant-move/drop interaction.** A single function holding two
   independent string moves (`mc_two_moves`'s first shape) is rejected with `E40001`
   ("use after delete" / "uninitialised") before the gate report is produced. This
   matches `C2-E1-ADJUDICATION-01` section 4 (`V3`/`V4`: "a pre-existing constant-move/
   drop interaction"). Out of scope; not changed. The coverage fixture was reshaped to
   avoid it (two single-move functions).
2. **Intrinsic corpus coverage limit.** Most move-bearing repository fixtures are
   rejected by the front-end (for example `[errorE30003]`) **before** the gate runs, so
   they emit no move records. This is why the pre-package corpus showed almost no move
   coverage; it is a property of the fixture set, not of the record mechanism.
3. **Diagnostics quality (unchanged, out of scope).** The "use after delete /
   uninitialised" diagnostics are reported as `E40001`; the mapping to an `E30003`-class
   code with a real span/name remains a separate, not-yet-authorized item.

## 6. Files touched by this package

- **NEW** `tests/cli_1b_c2_record_sync.rs` (3 tests; ASCII-only sources via `\u{...}`).
- **NEW** `tests/ownership/move/mc_two_moves.sha`, `mc_param_move.sha`,
  `mc_conditional_move.sha` (accepting move-bearing coverage fixtures).
- **NEW** `docs/compiler/AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-SCOPE-01.md` and this
  file.
- Trackers: `AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md`;
  `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-READONLY-REVIEW-01.md` (section 8 update note).
- **No `src/` change.**

## 7. Non-goals (reaffirmed)

Identity retirement (`MoveId` + `retired`); C1-4 (statement half); the diagnostics-quality
item; `--arena`; any Git mutation. None were touched.

## 8. Conclusion

All closure conditions for **C2** are met and evidenced. The record <-> location
maintenance mechanism is complete for the analysed paths, with the canonical false
reject fixed and the ratified coupling preserved (no fail-open hole). **C2 is CLOSED.**

Residual follow-ups (separate authorizations): the pre-existing constant-move/drop
interaction (section 5.1); the diagnostics-quality item (section 5.3); C1-4.
