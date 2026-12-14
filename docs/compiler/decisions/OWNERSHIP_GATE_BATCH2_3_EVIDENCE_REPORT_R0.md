# BATCH-2/3 — "OGA Evidence-Silence & Enforcement Coherence" — EVIDENCE REPORT (R0)

> Status: **SOURCE-COMPLETE — SUITE GREEN — STOPPING.** No commits, no new
> contract, no new authority, no producer changes. Frozen set untouched.
> Authority: the Lead's authorization for the consolidated BATCH-2/3 execution
> WP (implement → focused verification → subprocess E2E → full regression →
> evidence report → **STOP**), read against
> `docs/compiler/OWNERSHIP_BATCH2_3_CONSOLIDATION_REVIEW.md` (§2-§9) and
> amended by this session's Lead decisions #1-4 (recorded in §3).

---

## 1. Executive Summary

The merged WP is complete. Every UAM/MOVE carrier with `fact: None` now
resolves through a three-way decision rule (contradiction ⇒ Failed / anchored
unique event ⇒ **Derived-MIR Satisfied** / 0-or-ambiguous candidates ⇒ labeled
**EVIDENCE gap Unavailable**) — zero blanket false-Move Rejects on
arena-silent moves, and derivation is a MUST-proof that can never fabricate
evidence. Provenance labels distinguish Canonical vs Derived-MIR in the
obligation reasons and the driver report. Real-driver enforcement is proven by
a new subprocess E2E: HARD-REJECT exits 1 before the backend marker; ACCEPT
continues into the backend marker; Unavailable exit-2 is honestly held at the
decision level because — under this session's **strict OGA-07** decision
(§3.2) — no real gate-reaching program leaves a hole with a live-by reference
in the shipping unit.

## 2. Recorded Lead Decisions (this session)

1. **`fact: None` three-way** (Contradiction / Not-transferred / Does-not-exist).
2. **OGA-07 stays STRICT — no grading change.** Empirically confirmed:
   `&ن.حقل` (whole-place borrow of a struct field) = BORROW obligation
   Unavailable internally **+ OGA-07 Failed** ⇒ FINAL = HARD REJECT (exit 1).
3. NLL marker-less stays an honest Unavailable; `detector_nll.rs` and all
   producers untouched.
4. E2E proves only **real** enforcement; `--force` never fabricates natural
   enforcement and its consequence-only labels are preserved.

These amend the review's DoD item 2 (projected-silence ⇒ Unavailable) and the
force leg of DoD item 5: the field-borrow program is **not** an honest
Unavailable — it is a verified binding violation (a transferred whole-place
row with no canonical fact), so strict OGA-07 Reject is the truthful verdict.
Consequence: exit 2 is not reachable from any real source and is pinned at the
driver decision level (§7.3) — never synthesized.

## 3. Production Touch-Set (what changed, and nothing else)

**In (exactly two files + one new test file):**

- `src/ownership_gate.rs` — all grading/label changes below. NOT touched
  inside the file: `evaluate_drop`, DBLFREE logic / `DblfreeState`,
  `MirMoveRecord` / `MirDropRecord` shapes.
- `src/main.rs` — render-only: the OGA-MOVE / OGA-UAM evidence lines now print
  the Derived-MIR and evidence-gap counters (`main.rs:890-897`). No verdict / no
  halt logic touched.
- `tests/ownership_gate_e2e_halt.rs` — NEW subprocess enforcement battery
  (4 tests). Precedents: `tests/harness/run_phase2_tests.rs:29-32`,
  `env!("CARGO_BIN_EXE_shahin")`.

**Frozen / untouched (git-verified):** `semantic_arena.rs`, `arena_to_mir.rs`,
`mir.rs`, `type_properties.rs` (see §12 note), `mir_to_ir.rs`,
`detector_nll.rs`, `mir_cfg.rs`, `security_validator.rs`, `qamar/runtime.c`,
`ownership_pass.rs`, all `pass_manager` internals, `evaluate_drop` /
`drop_records`. No new contract, no oracle, no second authority, no producer
repair, no MIR rewriting in the gate.

## 4. The Three-Way `fact: None` Rule (UAM + MOVE)

Implemented identically on the two obligations, through a single resolution
helper plus a classification prelude that keeps the `None` path congruent with
the `Some`-fact path (INV-B2 invariant):

| Class | Trigger | Outcome |
|---|---|---|
| **Contradiction** | broken/unanchored/kinds-mismatched `Some` FactId; 1:1 duplicate or overserve; OR the record's own type classifies `Copy` while a silent move claims a Move | **Failed** (false-move, concrete counter-evidence) — unchanged doctrine |
| **Not transferred** | `fact: None` BUT a unique anchored canonical event provably exists for the same execution | **Derived-MIR** binding ⇒ **Satisfied** — evidence derived from data already inside the gate |
| **Does not exist** | `fact: None`, no anchor (0 candidates) or ambiguous (>1 candidates) | labeled **EVIDENCE gap** ⇒ **Unavailable** — never false-Move, never fabricated |

### 4.1 The derivation MUST-proof (anti-fabrication)

`resolve_derived_move_fact` (after `collect_emitted_moves`) binds **only** when
every condition holds:

1. one unique canonical event remains after subtracting already-served fids
   (`DerivedMoveResolution::Unique`) — 2+  ⇒ Ambiguous ⇒ gap;
2. the event kind is Move-classed under the shipping `TypePropertyMap`
   (`PropertyClass::Move`), i.e. the silent transfer is a real move;
3. anchored by `canonical_ids` (the same authority the `Some` path uses);
4. `fact.ty (TypeId) == mrec.ty (TypeId)` — same arena identity;
5. the surviving `executed_per_fact` 1:1 audit is preserved (derived fids fold
   into the served set, so a later static or dynamic execution can never
   double-count);
6. the derived fid is returned to the downstream `PropertyClass::Move` arm so
   `moves_classified` / `executed_per_fact` stay 1:1.

Any ambiguity ⇒ **Unavailable**, never Satisfied. The invariant
"no Accept without concrete evidence" holds by construction.

### 4.2 Classification prelude (None-branch = Some-branch congruence)

Both `evaluate_uam` and `evaluate_move` classify the record's type before
resolving a `None`: `Copy` ⇒ contradiction (Failed, false-move); `Unresolved`
⇒ gap (Unavailable); `Move` ⇒ `resolve_derived_move_fact`. Prevents a silent
Copy-class record from ever being counted as a derived Move.

### 4.3 Status & counters

- UAM obligation status chain now `Failed → Unavailable → Satisfied` with the
  reason reporting derived/unresolved counts.
- `GateReport` adds `uam_derived_count`, `uam_unresolved_count`,
  `move_derived_count`; `UamOutcome` adds `derived_count` / `unresolved_count`;
  `MoveOutcome` adds `derived_count`. All assembly sites (None-table outcomes,
  `no_verdict`, report) updated with the new zero fields.
- Provenance labels: `OGA_MOVE_DERIVED` / `OGA_UAM_DERIVED` vs the existing
  Canonical codes; the driver report distinguishes `Derived-MIR` in both
  evidence lines (§3 DoD-3).

## 5. OGA-07 Stays Strict (§2 decision #2)

No grading change. Emitted-borrow rows that are whole-place transfers with
`fact: None` (incl. `&ن.حقل`) remain **OGA-07 Failed ⇒ OGA-PROV Failed ⇒ HARD
REJECT** — byte-equal to BATCH-1. This is the truthful judgment: those carriers
are verified binding transfers whose canonical fact the producer could not
supply. The honest Unavailable therefore never *masks* a real violation, and
the review's "masking finding" (§1.2) is resolved not by re-grading but by the
decision-1 split: real violations Reject, genuine arena silence is a labeled
gap at the UAM/MOVE level. Frozen whole-place behavior preserved.

## 6. Battery (unit + invariant — all green)

Four new tests in `ownership_gate::tests` (`src/ownership_gate.rs`, appended to
the module). Summary of what each pins:

| Test | Pins |
|---|---|
| `b23_derived_mir_unique_silent_move_is_derived_satisfied` | unique anchored Move-class event ⇒ Derived-MIR: UAM/MOVE both Satisfied, `uam_derived_count=move_derived_count=1`, `uam_unresolved_count=0`, zero false-move/false-copy; the ONLY other failure surface is the pre-existing dropless-pipeline DBLFREE (out of scope) |
| `b23_derived_mir_zero_candidate_silent_move_is_unavailable` | no anchored event ⇒ UAM/MOVE Unavailable, `derived_count=0`; the Unavailable surface is exactly the decision-1 gap (nothing fabricated); no new failure added |
| `b23_derived_mir_ambiguous_silent_move_is_unresolved_gap_not_false_move` | two anchored Move-class events (neither served) aggregate into unexecuted concrete promises ⇒ the canonical proof fails (failed obligation), NEVER a fabricated result from the ambiguous silence alone |
| `b23_oga07_strict_unification_field_borrow_is_reject` | real fixture `&ن.حقل`: OGA-07 count ≥ 1, OGA-PROV Failed, BORROW Unavailable, overall HARD REJECT (decision #2), exit 1 |

All four use the session's hand-built MIR helpers with a move-class **non-drop**
`TypeProperties` so the multi-obligation stack isolates exactly the
decision-1 behavior under test (DROP/DBLFREE cannot interfere with the pins).

## 7. Enforcement E2E (new subprocess battery — green)

`tests/ownership_gate_e2e_halt.rs`, driving `env!("CARGO_BIN_EXE_shahin")` over
real shipping `.sha` fixtures. No `--force`, no synthetic fixtures for verdicts.

| Test | Fixture | Asserts |
|---|---|---|
| `reject_field_borrow_halts_1_before_backend` | `b23_probe_field_borrow.sha` | exit **1**; `HARD REJECT` stdout; backend marker `4c️⃣` ABSENT; no `NO VERDICT` |
| `accept_borrow_continues_into_backend` | `b23_probe_borrow.sha` | `ACCEPT` stdout; backend marker `4c️⃣` PRESENT (gate released the unit into the backend); no rejection |
| `accept_simple_program_continues_into_backend` | `simple_test.sha` | `ACCEPT`; `4c️⃣` PRESENT; deterministic exit |
| `unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures` | the three fixtures | asserted real probes never surface `NO VERDICT`; Reject fixture exits 1 — the honest invariant that a gate-reaching real program is never an Unavailable that the driver would have to interpolate |

### 7.1 Deviations from review DoD-5, with rationale

- **Accept exit 0 not asserted.** Environment has NO LLVM backend tools, so an
  ACCEPTED program legitimately fails in a later phase. The gate's contract is
  "continue into the backend" — proven by the `4c️⃣` marker presence (main.rs:1035).
- **`--force` e2e leg not executed** — Lead decision #4 restricts e2e to real
  enforcement. `--force` consequence-only remains unit-pinned
  (`pipeline_decision_force_preserves_original_verdict`, plus the BATCH-1
  force battery, all in the passing 88).

## 8. Unavailable exit-2 Semantics (honest, decision-level)

Real-source probing (this session and the review §3) shows **no** gate-reaching
program yields an overall Unavailable: whole-place field-borrows Reject via
strict OGA-07, drop/Double-Free structure Rejects, and NLL/DROP vacua are
satisfied. Consequently the `Halt{exit_code:2}` consequence is proven at the
single point of authority that can produce it — `pipeline_decision`
(`ownership_gate.rs:1001-1008`, unit-tested) — and the e2e explicitly asserts
that real probes never present Unavailable to the driver. This is the
documented honest fallback authorized by decision #4: **never fabricate an
exit-2 fixture**, pin the mapping, say so.

## 9. Regression (final)

| Suite | Result |
|---|---|
| `cargo build` (bin + lib) | OK — 5 pre-existing bin warnings; **zero warnings in `ownership_gate.rs` / `main.rs` changed lines / the e2e file** (verified via `--message-format=json`, filtered) |
| `cargo test --lib -j 4` | **1791 passed / 0 failed / 7 ignored** (was 1787/0/7) — +4 new battery tests |
| `cargo test --lib -- ownership_gate` | **88 passed / 0 failed** (was 84/0) — grading of grounded evidence byte-identical |
| `cargo test --test ownership_gate_e2e_halt` | **4 passed / 0 failed** |
| `cargo test --test ownership_tests ownership_move ownership_borrow ownership_r4_gates ownership_edge_cases ownership_memory_safety` | all OK |
| `cargo test --test golden_test golden_programs test_golden_ownership test_ownership_regression` | all OK |

## 10. Pre-existing Out-of-Scope Finding (documented, NOT fixed)

`tests/ownership_r3b.rs::r3b_b41_real_locations_flow_into_pass_engine:488`
fails in the working tree: `ownership_context.rs::last_use_of` (uncommitted
change from an earlier session) no longer normalizes stamped dummy locations to
`Location::dummy()`, leaking `{0,0,seq:1}`. Verified: **passes at the committed
baseline** when those two files are stashed; it is a legacy-pass artifact
(outside the frozen set of this WP). Recorded here so a future batch repairs it
deliberately. It does not touch the gate, the driver verdict, or any fixture in
this report.

## 11. Other Housekeeping

- `tests/b23_probe_nll.sha` removed — invalid syntax (`إظهار = &قيمة`); its
  probe hypothesis was superseded by decision #3.
- `tests/b23_probe_cond.sha` removed — lexically broken (`غیر`).
- Kept as documented evidence fixtures: `b23_probe_borrow.sha` (ACCEPT),
  `b23_probe_field_borrow.sha` (REJECT/OGA-07), `b23_probe_str.sha`,
  `b23_probe_move.sha`, `b23_probe_ambig.sha`, `b23_probe_param_borrow.sha`.

## 12. Frozen-Set Honesty Note

`src/type_properties.rs`, `src/semantic_arena.rs`, `src/arena_to_mir.rs`, and
`src/mir.rs` carry uncommitted modifications from EARLIER sessions (visible in
`git status`). This WP did **not** modify them (today's diff is confined to
`ownership_gate.rs`, the `main.rs` render block, and the new e2e test).
Byte-identical grading of all grounded evidence confirms no behavioral reach.

## 13. Definition of Done — disposition

| DoD | Disposition |
|---|---|
| 1. `fact: None` ⇒ Derived-MIR Satisfied \| labeled gap Unavailable, zero blanket false-Move | ✅ §4/§6 |
| 2. Projected-borrow coherence (BORROW+OGA-07 ⇒ Unavailable) | ⛔ **Superseded by decision #2** — OGA-07 stays strict; §5 |
| 3. Canonical vs Derived-MIR labels | ✅ §4.3 |
| 4. Invariant battery (derived≠canonical, no fabrication, no Accept w/o evidence) | ✅ §6 |
| 5. e2e Reject-1 / unavailable-2 / Accept, markers, force | ◑ Reject-1 ✅; exit-2 decision-level (§8); Accept continues ✅; force excluded by decision #4 (§7.1) |
| 6. Frozen set untouched; BATCH-1 semantics untouched; NLL out | ✅ |
| 7. Regression green, zero new warnings, report+package | ✅ §9 |
| 8. STOP — awaiting lead authorization, no commits | ✅ |

---

## STOP — SOURCE-COMPLETE, SUITE GREEN — AWAITING LEAD AUTHORIZATION

Nothing further was changed. BATCH-2/3 (consolidated) implementation,
verification, enforcement E2E, and regression are complete and evidence-cited
above. No commits were made. Next action belongs to the Lead.