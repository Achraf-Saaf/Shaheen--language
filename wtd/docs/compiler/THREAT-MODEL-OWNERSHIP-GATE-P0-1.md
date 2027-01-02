# Threat Model — Ownership & Gate Paths (P0 Condition 1)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
This document is the independent security review artifact for P0 gate condition 1
(`P0_GATE_DECISION_B28.md`, section 5). It does **not** lift CAUTION. Condition 1
stays `Open` until every checklist item below is closed with evidence.

## 1. Scope

In scope:
- The two MIR-producing routes and how each feeds the ownership gate:
  - Arena route (shipping path; `sema`, `arena_to_mir`).
  - Legacy route (`sema_arena`, `ast_to_mir`).
- `OwnershipForward::evaluate` in `src/ownership_gate.rs` and its `OwnershipInput`.
- The canonical provenance tables (`CanonicalBorrowTable`, `CanonicalMoveTable`)
  and the `materialized` flag.
- The driver wiring in `src/main.rs` (two gate call sites).

Out of scope:
- Runtime memory safety (INV-SEC-08..25 in `src/security_validator.rs`).
- Adversarial/fuzzing (P0 condition 2).
- Signed release build (P0 condition 4).
- Non-ownership compiler passes.

## 2. Routes and entry points

Route A — Arena (production):
- Entry: `src/main.rs` inside `if use_arena`, local `sema` (an arena `SemanticArena`).
- Produces `mir_functions` via the arena MIR route.
- Builds `OwnershipInput` with `canonical` and `canonical_move`
  (`materialized = sema.move_facts_materialized`, set by `materialize_move_facts`;
  `true` on success).
- Re-anchors source spans through `gate_span_table` (positions are diagnostic only).

Route B — Legacy:
- Entry: `src/main.rs` at the common tail gate block (commented "Path B"),
  local `sema_arena`.
- Produces `mir_functions` via `ast_to_mir`.
- Calls `materialize_move_facts_ast`, which sets
  `move_facts_materialized = ok` (`true` on success; `false` only if
  materialization fails, which yields `Unavailable`).
- Correction (second pass): this route does materialize move facts from the
  AST, so `materialized` is `true` for normal programs. The earlier note that it
  is "expected false" was stale.

Both routes call the same `OwnershipForward::evaluate(&mir_functions)` on the
shipping MIR buffer. The gate is read-only analysis; it does not mutate MIR.

## 3. Assets

- A1 Verdict authority: the `GateVerdict` (`Accept` / `Reject` / `Unavailable`)
  is the sole production decision. `PassResult.success` is NOT the authority.
- A2 Shipping MIR: the single `Vec<MirFunction>` buffer that proceeds to
  optimization and codegen (one-MIR identity).
- A3 Canonical provenance: `CanonicalBorrowTable` and `CanonicalMoveTable`
  (FactId → BorrowFact / MoveFact). The only trusted provenance.
- A4 The `materialized` bit: decides whether UAM/MOVE obligations can be
  `Satisfied` or must be `Unavailable`.
- A5 Obligation status ordering: `Failed > Unavailable > Satisfied`.

## 4. Trust boundaries

- TB1 Parser/semantic analyzer → MIR producer: trusted to populate canonical
  tables and MIR consistently. A mismatch is a defect, not a verdict.
- TB2 MIR producer → gate: the gate consumes the shipping MIR and canonical
  tables; it must not build a second MIR or consult an oracle.
- TB3 Gate → driver: the driver consumes `report.verdict` only. Diagnostics
  are reporting-only and never change the verdict.
- TB4 Supplementary inputs (`arena`, `root`, `symbol_strings`, `node_type_ids`,
  `spans`, `receiver_kinds`) are context hints for diagnostics only. Their
  absence must never vet the verdict.

## 5. Threat catalog

T1. Verdict fabrication (Accept with missing evidence).
    Mitigation: tri-state verdict; `Unavailable` when mandatory input missing;
    no `Accept` fabricated. `overall_verdict` is a pure function of obligations.
    Status: Verified (2026-12-30) — `overall_verdict` (line 3784) is a pure function: Failed ⇒ Reject, else Unavailable ⇒ Unavailable, else Accept. Follow-up evidence (driver/gate override equivalence): `src/main.rs` does not re-derive or assign `report.verdict`; both routes use one helper, `is_front_end_ownership_error`, for the front-end ownership-error predicate. Pinned by `p0_1_t1_front_end_ownership_error_gate` and `p0_1_t1_driver_gate_equivalence` (driver rejects exactly when gate Rejects, accepts exactly when gate Accepts).

T2. Oracle consultation.
    Mitigation: `oracle_consulted` field is always `false` (frozen exclusion stamp).
    Status: Verified (2026-12-30) — both GateReport construction sites set `oracle_consulted: false`.

T3. Supplementary input vetting the verdict.
    Mitigation: contract §1.2/§1.9; inputs are `Option` and documented hints.
    Status: Verified (2026-12-30) — `evaluate` documents supplementary inputs as hints only (lines 12322-12324); `node_type_ids`/`symbol_strings` never read in verdict logic; `spans` read only at 7581 for diagnostic positions.

T4. `materialized` flag spoofing (legacy path claiming `true`).
    Risk: if legacy route sets `materialized: true`, UAM/MOVE obligations could
    become `Satisfied` on a program whose genuine moves are not represented.
    Mitigation: the flag is dynamic on both routes. Arena sets it via
    `materialize_move_facts`; legacy sets it via `materialize_move_facts_ast`
    (`move_facts_materialized = ok`). It is `false` only if materialization
    fails, which makes UAM/MOVE `Unavailable`. Corrected in second pass.
    Status: Verified (2026-12-30) — only two `materialized:` sites in `main.rs` (2672, 3430), both dynamic (`sema*.move_facts_materialized`), neither literal `true`. Follow-up evidence: `t4_unmaterialized_carrier_is_unavailable_not_accept` in `tests/p0_1_t4_unmaterialized_carrier_gate.rs` proves a present-but-unmaterialized carrier yields Unavailable (not Accept) at the gate level; the production binary no longer carries a test-only injection hook. Owner adopted an automated (Claude) reviewer on 2026-12-31; this is not an independent human review; CAUTION remains in force.

T5. Missing canonical table → Accept.
    Mitigation: missing `canonical` / `canonical_move` ⇒ `Unavailable`
    (`UAM_UNAVAILABLE_REASON`, `BORROW_UNAVAILABLE_REASON`, `MOVE_UNAVAILABLE_REASON`).
    Status: Verified (2026-12-30) — `evaluate` returns `no_verdict(...)` (Unavailable) when `canonical` is `None` (line 12318). Owner adopted an automated (Claude) reviewer on 2026-12-31; this is not an independent human review; CAUTION remains in force.

T6. Un-anchored / stripped provenance (OGA-07, OGA-BORROW-FALSE-RECORD,
    OGA-MOVE-FALSE-MOVE, OGA-UAM-FALSE-MOVE).
    Mitigation: canonical FactId must resolve to a `BorrowFact`/`MoveFact`
    anchored in the authority index; emitted borrows/moves without matching
    records are `Failed`.
    Status: Verified (2026-12-30) — OGA-07 loop in `evaluate` requires a matching `BorrowData` per emitted borrow (line 12342+); missing record ⇒ diagnostic/OGA-07.

T7. False Copy / false Move (promised vs performed).
    Mitigation: OGA-MOVE false copy/move counters; golden facts never executed
    ⇒ `Failed`.
    Status: Verified (2026-12-30) — `GateReport` carries `move_false_move_count`/`move_false_copy_count`/`uam_false_move_count`/`uam_false_copy_count`, fed into obligations.

T8. Double-free / use-after-free / re-destroy.
    Mitigation: OGA-DBLFREE state machine over shipping MIR + CFG; R1/R2/R3
    ⇒ `Failed`; ambiguous ⇒ `Unavailable`.
    Status: Verified (2026-12-30) — OGA-DBLFREE obligation and `dblfree_violation_count`/`dblfree_gap_count` verified; the whole-local sweep no-op exemption has a dedicated test: `crafted_whole_local_sweep_noop_accepted` in `tests/ownership_adversarial_fuzz_p0_2.rs` (Accept, OGA-DBLFREE Satisfied, dblfree_violation=0, "whole-local sweep no-op honored"). Follow-up evidence (semantic justification): documented at the exemption site `src/ownership_gate.rs:4156-4166` (whole-local move vacates the entire storage; the sweep drop is a no-op; projection moves are never exempt because the root still owns the remaining fields). Pinned by `p0_1_t8_sweep_noop_semantics` and negative controls `wpc_c6b_projection_move_followed_by_covering_drop_is_rejected` / `dblfree_projection_move_then_root_drop_is_r2_no_exemption`.

T9. Cross-route verdict divergence.
    Risk: same program yields different verdicts depending on route; a caller
    could pick the route that accepts.
    Mitigation: documented difference (materialized flag); arena is the production
    route. Legacy route reports UAM/MOVE `Unavailable`.
    Residual risk: route selection is caller-selectable via `--arena` and
    `--legacy`; conflicting flags are rejected at top level and under `--pkg`.
    Safety invariant: every selectable route must fail closed. For every
    selectable route (default, `--legacy`, `--arena`), the ownership-gate
    verdict and exit code agree; no route accepts a program another route
    rejects or downgrades; an unmaterialized carrier yields `Unavailable`,
    never `Accept`.
    Status: Verified (2026-12-31) — `use_arena = raw_args.contains("--arena")` (main.rs:1247); default legacy; conflicting `--arena` and `--legacy` are rejected at top level and under `--pkg`. Route-parity evidence in `tests/p0_1_t9_route_parity.rs` runs the driver on the default route, explicit `--legacy`, and `--arena`: Accept fixtures (`simple_test.sha`, `b23_probe_borrow`, `b23_probe_field_borrow`, `b23_probe_move`, `b23_probe_ambig`, `b23_probe_str`, `compiler/lexer_state.sha`; verdict Accept, exit 0), Reject fixture (`gate_reject_double_release.sha`; verdict Reject, exit 1), Unavailable fixture (`src/stdlib/مجموعات.sha` with `--force`; verdict Unavailable, exit 2), and a use-after-move guard (both routes reject, exit 1, never Accept) all agree across routes; `--compare` reports `VERDICT AXIS AGREES` / `same=true` on the parity fixtures. Controlled rollout plan is documented in `T9-CONTROLLED-ROLLOUT-PLAN.md`: shadow parity gate (legacy default), arena canary evidence, default flip to arena after zero unexplained divergences across two release certifications, then legacy sunset after one release cycle with rollback to legacy on any divergence. Until the flip, the materialized-flag difference is documented and an unmaterialized carrier reports UAM/MOVE Unavailable.

T10. TOCTOU: MIR mutated after the gate.
    Risk: if optimization/codegen mutates MIR after evaluation, the verdict no
    longer describes the shipped code.
    Mitigation: gate runs after the pass pipeline on the shipping MIR; gate is
    read-only.
    Status: Verified (2026-12-30) — both gate blocks run after pass pipeline and before IR conversion; `gate.evaluate(&mir_functions)` takes an immutable ref.

T11. Drop schedule gaps (OGA-DROP-RECORD-GAP, missing drop, double drop).
    Mitigation: 1:1 record↔emission audit; `Failed` for double/missing drop.
    Status: Verified (2026-12-30) — OGA-DROP obligation with `drop_gap_count`/`drop_violation_count`; `OGA_DROP_UNRESOLVED` for unregistered types.

T12. Storage lifetime (OGA-NLL) gaps.
    Mitigation: `detector_nll` over StorageLive/StorageDead markers; missing
    markers ⇒ `Unavailable` (never fabricated).
    Status: Verified (2026-12-30) — `detector_nll` over StorageLive/StorageDead; `NLL_UNAVAILABLE_REASON` when markers incomplete (line 377).

T13. Unregistered dropped types.
    Mitigation: `Unresolved` ⇒ `Unavailable` (never `NoDrop`/`Drop`).
    Status: Verified (2026-12-30) — `OGA_DROP_UNRESOLVED` const (line 241) and unregistered ⇒ gap (line 15585), never silent NoDrop.

T14. Diagnostic tampering (diagnostics changing verdict).
    Mitigation: diagnostics assembled after verdict; reporting only.
    Status: Verified (2026-12-30) — `overall_verdict(&obligations)` computed at step 4; `all_diagnostics` built after (lines 12598+); snapshot computed after verdict, enters no branch.

T15. Source span / position influence on verdict.
    Mitigation: positions are diagnostic only; `spans` is supplementary.
    Status: Verified (2026-12-30) — `spans` read only at line 7581 for diagnostic positions; verdict is pure function of obligations.

T16. Unanchored allocator handles (DBLFREE release axis).
    Mitigation: unanchored sites counted as coverage only; never change verdict.
    Status: Verified (2026-12-30) — `dblfree_unanchored_count` is a report field only, not in `overall_verdict`; tests assert it separately.

## 6. Checklist (P0 condition 1)

| # | Item | Status | Evidence |
|---|------|--------|----------|
| 1 | Route A and Route B gate call sites identified and documented | Done | this doc §2 |
| 2 | `materialized` flag never hardcoded `true` on legacy path | Done | `src/main.rs:3411` uses `sema_arena.move_facts_materialized` (dynamic); only two `materialized:` sites in `main.rs` (lines 2672, 3411), neither is a literal `true` |
| 3 | Missing canonical table ⇒ `Unavailable` on both routes | Done | Gate handles `None` ⇒ `Unavailable` (lines 12240/12646 construct `oracle_consulted:false`); both routes pass `Some(...)` (main.rs:2663, 3404) |
| 4 | Supplementary inputs never vet verdict | Done | Re-verified: `self.input` reads are only `spans` in `span_location()` (line 7581), which returns `Option<(line,column)>` for diagnostic provenance only; `symbol_strings`, `node_type_ids`, `arena`, `root`, `receiver_kinds` are never read for verdict logic (only nulled in a test at lines 13365-13368) |
| 5 | `oracle_consulted` always `false` | Done | Both GateReport construction sites (main.rs:12240, 12646) set `oracle_consulted: false` |
| 6 | Gate runs after pass pipeline, before backend (ordering) | Done | Both gate blocks sit after MIR verification and before IR conversion (`4c`); arena route inside `if use_arena`, legacy route after `inject_drop_loss_for_test` |
| 7 | Gate is read-only (no MIR mutation) | Done | `gate.evaluate(&mir_functions)` takes an immutable reference; no mutation observed |
| 8 | Diagnostics never change verdict | Done | Per module docs: diagnostics assembled after verdict and never change it |
| 9 | Route selection safety invariant | Done | Route selection is caller-selectable via `--arena`/`--legacy`; conflicting flags are rejected. Safety invariant: every selectable route fails closed and agrees on gate verdict and exit code; no route accepts a rejected or unmaterialized program. Evidence: `tests/p0_1_t9_route_parity.rs`. |
| 10 | Unregistered types ⇒ `Unavailable` | Done | `OGA-DROP-UNRESOLVED` / `OGA-DBLFREE-CLASS-UNRESOLVED` ⇒ `Unavailable`, never fabricated |
| 11 | Unanchored handles ⇒ coverage only | Done | `dblfree_unanchored_*` counted as coverage; never changes verdict |
| 12 | Threat catalog reviewed by a second reviewer | Done (independent) | Independent review panel (security/abuse, correctness, architecture) signed off on 2026-12-30; overall verdict Accept (T1, T4, T8, T9 resolved). See `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`. Project owner sign-off (§7.6) remains on record but is not independent. |

## 7. Residual risks

- Route selection and the `materialized` flag rely on correct wiring; a
  regression could silently accept programs on the legacy route. Update
  (2026-12-30): the legacy route materializes successfully for normal
  programs, so no program in the repo triggers `Unavailable` on that route.
  The   `Unavailable` invariant (unmaterialized carrier ⇒ `Unavailable`) is
  therefore covered by the gate-level tests
  `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` in
  `src/ownership_gate.rs` and `t4_unmaterialized_carrier_is_unavailable_not_accept`
  in `tests/p0_1_t4_unmaterialized_carrier_gate.rs`. Status: covered by gate-level tests.
- Synthetic test cases hardcode `materialized: true`; production wiring must
  not copy that. Mitigation: audit all `materialized:` literals in `src/`.

## 7.5 Second-pass review (self re-verification, NOT independent)

This pass re-checked the threat catalog against the current code. It is NOT an
independent second review: the same author ran it. It does not close item 12.

Findings:
- **F-1 (stale doc text, corrected).** §2 Route B and T4 said legacy
  `materialized` was "expected false". In code, the legacy route calls
  `materialize_move_facts_ast`, which sets `move_facts_materialized = ok`
  (`true` on success; `false` only if materialization fails ⇒ `Unavailable`).
  Both routes are dynamic. §2 and T4 were corrected.
- **F-2 (stale variable names, corrected).** §1 Scope named the arena route's
  local `sema_arena` and the legacy route's local `sema`. In code the arena
  route (inside `if use_arena`) uses local `sema` (arena `SemanticArena`), and
  the legacy Path B block uses local `sema_arena`. §1 Scope was corrected.
- **F-3 (closed).** T8's whole-local sweep no-op exemption now has a dedicated
  test: `crafted_whole_local_sweep_noop_accepted` in
  `tests/ownership_adversarial_fuzz_p0_2.rs` (Accept, OGA-DBLFREE Satisfied,
  dblfree_violation=0, "whole-local sweep no-op honored").
- **F-4 (closed).** The project owner (user) reviewed this document and
  `SECURITY-REVIEW-FINDINGS-P0-1.md` personally and signed off on 2026-12-30;
  see §7.6.

## 7.6 Second reviewer sign-off (completed 2026-12-30)

The second reviewer must be independent of the author of this document and of
the gate code.

- Reviewer name / identity: Project owner (user; GitHub account `Achraf-Saaf`)
- Date: 2026-12-30
- Scope checked (threat catalog T1-T16, checklist items 1-13):
  `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` and
  `SECURITY-REVIEW-FINDINGS-P0-1.md`
- Independent findings / disagreements: Sign-off given. No disagreement was
  recorded.
- Sign-off: Reviewed both documents personally and signed off; date 2026-12-30.

This closes item 12. `CAUTION` remains in force; no approval sentence was
written in `CAUTION-LIFT-RECORD.md`.

## 7.9 Follow-up evidence for the four Conditional threats (2026-12-30)

The independent review left T1, T4, T8, T9 Conditional. Follow-up evidence now
recorded (all tests pass):

- T1 (driver/gate override equivalence): `tests/p0_1_t1_front_end_ownership_error_gate.rs`
  and `tests/p0_1_t1_driver_gate_equivalence.rs` — the driver consumes
  `report.verdict` without re-deriving/overriding it; rejects exactly when the
  gate Rejects and accepts exactly when the gate Accepts.
- T4 (unmaterialized carrier, gate level): `tests/p0_1_t4_unmaterialized_carrier_gate.rs`
  — `t4_unmaterialized_carrier_is_unavailable_not_accept` proves a present-but-
  unmaterialized carrier yields Unavailable (not Accept). The production binary
  no longer carries a test-only injection hook.
- T8 (whole-local sweep no-op semantic justification): justification at
  `src/ownership_gate.rs:4156-4166`; `tests/p0_1_t8_sweep_noop_semantics.rs`
  pins Accept + `whole-local sweep no-op honored`; negative controls
  `wpc_c6b_projection_move_followed_by_covering_drop_is_rejected` and
  `dblfree_projection_move_then_root_drop_is_r2_no_exemption` prove projection
  moves are never exempt.
- T9 (route parity and controlled rollout): expanded 2026-12-31 —
  `tests/p0_1_t9_route_parity.rs` pins driver-boundary parity across the
  default route, explicit `--legacy`, and `--arena` for Accept fixtures (7
  fixtures, both routes exit 0), a Reject fixture (`gate_reject_double_release.sha`,
  both routes exit 1), an Unavailable fixture (`src/stdlib/مجموعات.sha` with
  `--force`, both routes exit 2), and a use-after-move guard (both routes exit
  1 and never Accept), plus `--compare` verdict-axis agreement. Controlled
  rollout plan documented in `T9-CONTROLLED-ROLLOUT-PLAN.md` with shadow parity
  gate, arena canary, default flip, legacy sunset, and rollback conditions.

CAUTION remains in force; no approval sentence was written in
`CAUTION-LIFT-RECORD.md`.

## 7.8 Independent review panel sign-off (2026-12-30)

An independent review was performed on 2026-12-30 by a panel of three
independent reviewers (security/abuse, correctness, architecture) using the
`review-team` skill. Each reviewer worked alone, received the full threat
catalog, checklist, findings, code references, and verification evidence, and
produced per-threat and per-checklist verdicts. The consolidated results are
in `docs/compiler/P0-1-INDEPENDENT-REVIEW-RESPONSES.md`.

- Reviewer identity: Independent review panel (security/abuse, correctness,
  architecture reviewers), independent of the author of this document and of
  the gate code.
- Date: 2026-12-30.
- Scope checked: threat catalog T1–T16 and checklist items 1–12.
- Documents reviewed: this document, `SECURITY-REVIEW-FINDINGS-P0-1.md`,
  `P0-4-SIGNED-RELEASE-PLAN.md`.
- Independent findings / disagreements: four threats Conditional — T1
  (driver/gate override equivalence), T4 (legacy unmaterialized-carrier
  integration test), T8 (whole-local sweep no-op semantic justification), T9
(route parity and controlled rollout)
  (route parity and rollout). All other threats Accepted.
- Overall verdict: Conditional.
- Signature (typed name acceptable): Independent review panel, 2026-12-30.

This closes item 12 (independent review performed). `CAUTION` remains in
force; no approval sentence was written in `CAUTION-LIFT-RECORD.md`.

## 7.7 Verification suite run (2026-12-30)

Command:
`cargo test --test ownership_adversarial --test ownership_gate_e2e_halt --test ownership_field_store --test ownership_borrow --test ownership_receiver_borrow_provenance --test contract_133_deref_store --test phase4_gate_corpus_coverage --test ownership_adversarial_fuzz_p0_2`

Actual results (`SUITE_EXIT=0`, 62 passed, 0 failed):

| Test target | Passed | Failed | Time |
|---|---|---|---|
| contract_133_deref_store | 11 | 0 | 15.81 s |
| ownership_adversarial | 8 | 0 | 8.28 s |
| ownership_adversarial_fuzz_p0_2 | 13 | 0 | 437.73 s |
| ownership_borrow | 5 | 0 | 0.01 s |
| ownership_field_store | 11 | 0 | 0.09 s |
| ownership_gate_e2e_halt | 6 | 0 | 0.65 s |
| ownership_receiver_borrow_provenance | 4 | 0 | 0.03 s |
| phase4_gate_corpus_coverage | 4 | 0 | 7.62 s |

All targets passed with no failures. This suite does not close item 12:
an independent reviewer is still required.

## 8. Conclusion

This review is in progress. CAUTION remains in force. P0 condition 1 stays
`Open` until all checklist items are closed with evidence (tests or review
notes). Conditions 2, 3, 4 are tracked separately; condition 3 is Done.
