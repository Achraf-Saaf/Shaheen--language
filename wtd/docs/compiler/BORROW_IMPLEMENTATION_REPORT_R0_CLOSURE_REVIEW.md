# OGA-BORROW Implementation WP R0 — Team 1 Closure Review

Date: 2026-09-21 — **STATUS: CLOSURE REVIEW PASS (one coverage finding — lead decides)**

---

## Basis

Lead Closure Review Authorization (2026-09-21): source frozen, Team 1 reviews 9 areas,
issues finding verdict, lead issues final closure verdict. No edits, no tests, no commits
during review.

---

## Evidence (re-verified on frozen tree)

| Evidence | Result |
|---|---|
| `cargo check` | EXIT 0 |
| `cargo test --lib ownership_gate` | **49 passed, 0 failed** |
| `cargo test --lib` (full) | **1730 passed, 0 failed, 7 ignored** |
| `cargo test --bin shahin` | 6 passed |

---

## Area-by-Area Review

### 1. Authority ✅ PASS

The authority chain is the sole chain. No second provenance source enters verdict arithmetic.

| Link | Evidence |
|---|---|
| `SemanticArena::BorrowFact` (golden, writer) | semantic_arena.rs:295–306 (`record_borrow_fact`), written only from `visit_reference_expression` (:5799) for `Node::Identifier` targets on the reference creation host; registered type, `!is_copy` path — the same structural constraint as `MoveFact`. |
| `ArenaToMir` carrier (emitter) | arena_to_mir.rs:2680–2722 (authority emitter :2692; `region: 0` at :2708; bare `_ =>` fallback emits Constant(0) at :2720). |
| `BorrowData.fact` (canonical provenance on the record) | mir.rs:283–298 (`BorrowData` struct with `fact: Option<FactId>`); arena_to_mir.rs:2705 attaches the FactId at record creation. |
| `evaluate_borrow` (detector) | ownership_gate.rs:1089–1295: reads only `self.input.canonical` (the `CanonicalBorrowTable` already transported in `main.rs:822–825`); never imports or calls `borrow_check`, `polonius`, or any oracle module — confirmed by grep (zero `use crate::borrow_check` / `use crate::polonius` in the file; three doc-comment-only mentions stating `borrow_check.rs` is "detector material ONLY"). |
| `oracle_consulted` field | ownership_gate.rs:311–313 (struct field) — set `false` in both `GateReport` constructors (:1324, :1579); asserted by `oracle_never_consulted_for_verdict` test (:2107–2118). |

### 2. Event-side correctness ✅ PASS

Every emitted `Rvalue::Borrow` is accepted ONLY when ALL of the following hold (ownership_gate.rs:1115–1214):

| Check | Condition | On failure |
|---|---|---|
| Projection guard | `place.projection().is_empty()` | `OGA-BORROW-UNRESOLVED` (evidence gap) |
| Record exists | `func.borrows.iter().find(bd.location==loc && bd.place==*place && bd.kind==*kind)` | `OGA-BORROW-FALSE-RECORD` |
| FactId present | `bd.fact.is_some()` | FALSE-RECORD |
| FactId resolvable | `canonical.borrow_facts.get(fid.0)` | FALSE-RECORD |
| FactId anchored | `canonical_ids.contains(&fid)` | FALSE-RECORD |
| Golden-kind identity | `fact.kind == *kind` | `OGA-BORROW-FALSE-IDENTITY` |

All six checks pass → `borrows_classified += 1` (true borrow). All codes are contract-specific (`OGA-BORROW-FALSE-RECORD/IDENTITY/UNRESOLVED`); none used as heuristic substitutes.

**AC coverage**: AC-BORROW-2 (missing FactId → FALSE-RECORD), AC-BORROW-3 (invalid FactId → FALSE-RECORD), AC-BORROW-4 (unanchored → FALSE-RECORD), AC-BORROW-5 (no matching record → FALSE-RECORD), AC-BORROW-6 (kind mismatch → FALSE-IDENTITY), AC-BORROW-7 (projection → UNRESOLVED). All exercised; all assert verdict + diagnostic + counters.

### 3. Promise-side correctness ✅ PASS (code) — ⚠️ ONE COVERAGE FINDING (tests)

Promise side (ownership_gate.rs:1220–1266):

| Check | Condition | Counted as | Verdict link |
|---|---|---|---|
| Index entry not resolving | `canonical.borrow_facts.get(fid.0) == None` | `unresolved_count` | Unavailable (never Reject/Accept) |
| Unmaterialized promise | `served == 0` AND fact resolves | `false_promise_count` | Failed |
| 1:1 violated | `served > 1` AND fact resolves | `false_identity_count` | Failed |
| Served exactly once | `served == 1` | — | no violation |

Code review confirms evidence gap (`None` branch) never falls through to `Failed` — the `unresolved_count` path correctly produces `Unavailable`. The `Some(_) if served > 1` arm correctly maps to `false_identity_count` (Failed), matching contract C-B5.

**⚠️ Coverage finding**: Two promise-side branches are implemented correctly by inspection but lack a direct AC-BORROW test:

1. **`borrow_facts.get(fid.0) == None` (index entry out of range — C1-mirror)**: Code at :1228–1238 is structurally correct (mirrors MOVE's C1 path at :957–968). AC-BORROW-3 tests an out-of-range `BorrowData.fact` on the event side, but no test inserts an out-of-range entry into `borrow_fact_ids` itself to exercise the promise-side `None` arm directly.

2. **`served > 1` (1:1 violation — multiple service)**: Code at :1252–1263 is structurally correct (mirrors MOVE's duplicate-execution path at :917–929). AC-BORROW-8 asserts `false_identity_count == 0` when two facts serve one record each (negative evidence), but no test duplicates a record for the same golden FactId to assert the positive `false_identity_count >= 1` path.

**Severity**: Medium (coverage gap, not code defect). The code paths are correct-by-inspection, and both analogous paths are directly tested on the MOVE side (`ac_move_out_of_range_move_fact_ids_fact_is_evidence_gap_unavailable`, `ac_move_duplicate_fact_service_is_false_move_reject`). Team 1 does NOT fix this during the review. Lead decides: require the two mirror tests under a follow-up work order, or accept as-is given the established MOVE-side coverage and structural correctness-by-inspection.

### 4. Partial / field borrows (D-1) ✅ PASS

AC-BORROW-7 (ownership_gate.rs:2944–2997) injects a projection borrow (`Projection::Field(0)`) with a well-formed, validly-anchored `BorrowData` so that OGA-07 still passes. The BORROW detector short-circuits at :1123 (`!place.projection().is_empty()`) → `unresolved_count += 1`, returning `Unavailable`. No fabricated Accept, no fabricated violation. `BorrowFact` has no projector field — the absence is structural (semantic_arena.rs:233–247), not a decision gap.

### 5. Tri-state integration ✅ PASS

| Obligation | Source of verdict | Can override UAM/MOVE? |
|---|---|---|
| OGA-UAM | `evaluate_uam` (:1497–1513) | — (frozen) |
| OGA-MOVE | `evaluate_move` (:1514–1513) | No (Amendment order, no reverse coupling) |
| OGA-BORROW | `evaluate_borrow` (:1515–1537) | No (independent obligation verdict; only merged by `overall_verdict`) |

`overall_verdict` (:622–636): Failed → Reject; Unavailable → Unavailable; Satisfied → Accept. BORROW Satisfied alone never caps the verdict (NLL/DROP/DBLFREE are Unavailable → overall Unavailable). BORROW Failed alone never cancels a Satisfied UAM/MOVE — the per-obligation verdict is pure, and `overall_verdict` resolves from the merged set.

**AC coverage**: AC-BORROW-10 (BORROW Satisfied + UAM Failed → verdict Reject from UAM only), AC-BORROW-11 (BORROW Satisfied + MOVE Satisfied + UAM Failed → Reject from UAM only).

### 6. One-MIR ✅ PASS

- `evaluate()` receives `mir_functions: &[MirFunction]` — the `PassContext.mir_functions` slice (main.rs:1303).
- Driver assertion at main.rs:866–870: `assert_eq!(pm_ctx.mir_functions.as_slice().as_ptr(), shipping_mir_ptr, "one-MIR identity violated")` — the Gate judges the shipping buffer.
- Gate runs before canonicalization/optimization (main.rs:943 "Run the MIR canonicalizer" follows the Gate block).
- No second MIR constructed; no Oracle path.

### 7. --force ✅ PASS

`pipeline_decision` (ownership_gate.rs:657–666) is unchanged. `Halt { exit_code: 2 }` for Unavailable without force; `ContinueForce { label: "CONTINUE-BY-FORCE" }` with force. Label is never "ACCEPT". main.rs:929–935 handles the Unavailable case identically to prior obligations. Verdict is never rewritten.

**AC coverage**: AC-BORROW-12 asserts `Halt{2}` + `ContinueForce{CONTINUE-BY-FORCE}` and zero BORROW counter-evidence fabrication under `--force`.

### 8. Tests ✅ PASS (AC-1..12 all assert verdict + diagnostic + counters)

Every AC-BORROW test asserts at minimum: `ObligationStatus` of the OGA-BORROW obligation, the relevant `GateVerdict`, diagnostic presence (`OGA-BORROW-FALSE-*` / `OGA-BORROW-UNRESOLVED`), and the relevant counter (`borrows_classified` / `*_count` fields). No test asserts only compilation. Coverage mapping:

| AC | Tested branch | Asserts |
|---|---|---|
| AC-BORROW-1 | Clean canonical borrow | Satisfied, borrows_classified ≥ 1, zero failure/unresolved, Verdict Unavailable |
| AC-BORROW-2 | fact: None → FALSE-RECORD | Failed, Reject, OGA-BORROW-FALSE-RECORD |
| AC-BORROW-3 | invalid FactId → FALSE-RECORD | Failed, Reject, OGA-BORROW-FALSE-RECORD |
| AC-BORROW-4 | unanchored → FALSE-RECORD | Failed, Reject, OGA-BORROW-FALSE-RECORD |
| AC-BORROW-5 | unserved golden → FALSE-PROMISE + FALSE-RECORD | Failed, Reject, both diagnostics |
| AC-BORROW-6 | kind mismatch → FALSE-IDENTITY | Failed, Reject, OGA-BORROW-FALSE-IDENTITY |
| AC-BORROW-7 | projection → UNRESOLVED | Unavailable, OGA-BORROW-UNRESOLVED, zero false counts |
| AC-BORROW-8 | multiple borrows, each 1:1 | Satisfied, borrows_classified ≥ 2, zero failures |
| AC-BORROW-9 | borrow + move interplay | BORROW Satisfied, MOVE Satisfied, no cross-fabrication |
| AC-BORROW-10 | never reverses UAM verdict | UAM Failed, BORROW Satisfied, Reject from UAM |
| AC-BORROW-11 | never reverses MOVE verdict | MOVE Satisfied, no OGA-BORROW-FALSE-*, Reject from UAM |
| AC-BORROW-12 | --force consequence-only | Halt{2}, ContinueForce{CONTINUE-BY-FORCE}, no fabrication |

Legacy tests updated correctly: `contract_12` loop narrowed `[3..]→[4..]`, new BORROW assertions added (Satisfied, borrows_classified ≥ 1, zero counters); `pristine_fixture_never_fabricates_accept` count 4→3 with BORROW Satisfied assert added. Both changes tighten the gate contract, not loosen it.

### 9. Regression boundaries ✅ PASS

- **UAM**: zero changes to `evaluate_uam` body or UAM outcome fields; existing 24 UAM tests unchanged and pass.
- **MOVE**: zero changes to `evaluate_move` body or MOVE outcome fields; existing 12+ MOVE tests unchanged and pass.
- **NLL**: `unavailable_obligation(OGA_NLL, …)` unchanged at :612; no detector added.
- **DROP**: `unavailable_obligation(OGA_DROP, …)` unchanged at :613.
- **DBLFREE**: `unavailable_obligation(OGA_DBLFREE, …)` unchanged at :614.
- **Test count**: full lib 1730 = 1718 (pre-MOVE baseline) + 12 (AC-BORROW) = net addition only. Zero deletions. All prior tests pass identically.
- **contract_12 / pristine updates**: both assert STRICTER conditions post-implementation (new Satisfied + counter asserts); no obligation weakened.

---

## Findings Summary

| # | Area | Status | Finding |
|---|---|---|---|
| 1 | Authority | ✅ PASS | Sole chain; no borrow_check/oracle in verdict arithmetic |
| 2 | Event-side | ✅ PASS | All six acceptance gates tested; codes used per contract |
| 3 | Promise-side | ⚠️ PASS (code) | Two branches correct-by-inspection, no direct AC test: (a) C1-mirror index entry unresolved (:1228), (b) 1:1 multi-service (:1252). **Lead decides: require mirror tests or accept as-is.** |
| 4 | Partial/field (D-1) | ✅ PASS | Projection borrow → evidence gap; no fabricated identity |
| 5 | Tri-state | ✅ PASS | BORROW cannot override UAM/MOVE; precedence intact |
| 6 | One-MIR | ✅ PASS | Driver assert intact; no second MIR or Oracle path |
| 7 | --force | ✅ PASS | Consequence-only; CONTINUE-BY-FORCE label; verdict untouched |
| 8 | Tests | ✅ PASS | AC-1–12 all assert verdict + diagnostic + counters; no compilation-only tests |
| 9 | Regression | ✅ PASS | UAM/MOVE/NLL/DROP/DBLFREE untouched; +12 net tests; stricter legacy updates |

---

## Team 1 Verdict

**CLOSURE REVIEW PASS (one coverage finding under #3 — lead decides closure).**

Team 1 confirms all 9 review areas are satisfied or pass by inspection. Finding #3
(two untested promise-side branches) is a coverage gap, not a code defect: both paths are
structurally correct, and the analogous paths are directly exercised on the MOVE side.

Per protocol, Team 1 does not fix this during Closure Review. The Lead issues the final
closure verdict (CLOSED/VERIFIED or reopen with required correction).
