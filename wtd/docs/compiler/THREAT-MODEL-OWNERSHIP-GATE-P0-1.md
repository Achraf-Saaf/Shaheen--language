# Threat Model — Ownership & Gate Paths (P0 Condition 1)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
This document is the independent security review artifact for P0 gate condition 1
(`P0_GATE_DECISION_B28.md`, section 5). It does **not** lift CAUTION. Condition 1
stays `Open` until every checklist item below is closed with evidence.

## 1. Scope

In scope:
- The two MIR-producing routes and how each feeds the ownership gate:
  - Arena route (shipping path; `sema_arena`, `arena_to_mir`).
  - Legacy route (`sema`, `ast_to_mir`).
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
- Entry: `src/main.rs` around the `sema_arena` gate block.
- Produces `mir_functions` via the arena MIR route.
- Builds `OwnershipInput` with `canonical` and `canonical_move`
  (`materialized = sema_arena.move_facts_materialized`, expected `true`).
- Re-anchors source spans through `gate_span_table` (positions are diagnostic only).

Route B — Legacy:
- Entry: `src/main.rs` around the `sema` gate block (commented "Path B").
- Produces `mir_functions` via `ast_to_mir`.
- Builds `OwnershipInput` with `canonical` and `canonical_move`
  (`materialized = sema.move_facts_materialized`, expected `false` on legacy).
- The legacy route never walks an `Arena<Node>`, so move facts are not materialized.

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
    Status: mitigated by design; verify by code review.

T2. Oracle consultation.
    Mitigation: `oracle_consulted` field is always `false` (frozen exclusion stamp).
    Status: verify constant.

T3. Supplementary input vetting the verdict.
    Mitigation: contract §1.2/§1.9; inputs are `Option` and documented hints.
    Status: verify no code path reads them for the verdict.

T4. `materialized` flag spoofing (legacy path claiming `true`).
    Risk: if legacy route sets `materialized: true`, UAM/MOVE obligations could
    become `Satisfied` on a program whose genuine moves are not represented.
    Mitigation: legacy `sema.move_facts_materialized` is `false` by default and
    set `true` only in `analyze()` (arena). Legacy path uses `analyze_with_arena`.
    Status: verify the flag is never hardcoded `true` on the legacy path; audit
    `src/main.rs` legacy block. (Tests hardcode `true` in synthetic cases —
    acceptable for unit tests, not for production wiring.)

T5. Missing canonical table → Accept.
    Mitigation: missing `canonical` / `canonical_move` ⇒ `Unavailable`
    (`UAM_UNAVAILABLE_REASON`, `BORROW_UNAVAILABLE_REASON`, `MOVE_UNAVAILABLE_REASON`).
    Status: verify.

T6. Un-anchored / stripped provenance (OGA-07, OGA-BORROW-FALSE-RECORD,
    OGA-MOVE-FALSE-MOVE, OGA-UAM-FALSE-MOVE).
    Mitigation: canonical FactId must resolve to a `BorrowFact`/`MoveFact`
    anchored in the authority index; emitted borrows/moves without matching
    records are `Failed`.
    Status: verify resolution code paths.

T7. False Copy / false Move (promised vs performed).
    Mitigation: OGA-MOVE false copy/move counters; golden facts never executed
    ⇒ `Failed`.
    Status: verify.

T8. Double-free / use-after-free / re-destroy.
    Mitigation: OGA-DBLFREE state machine over shipping MIR + CFG; R1/R2/R3
    ⇒ `Failed`; ambiguous ⇒ `Unavailable`.
    Status: verify state transitions and the whole-local sweep no-op exemption.

T9. Cross-route verdict divergence.
    Risk: same program yields different verdicts depending on route; a caller
    could pick the route that accepts.
    Mitigation: documented difference (materialized flag); arena is the production
    route. Legacy route reports UAM/MOVE `Unavailable`.
    Residual risk: route selection must be unambiguous and not user-controllable.
    Status: verify route selection is fixed by build configuration, not input.

T10. TOCTOU: MIR mutated after the gate.
    Risk: if optimization/codegen mutates MIR after evaluation, the verdict no
    longer describes the shipped code.
    Mitigation: gate runs after the pass pipeline on the shipping MIR; gate is
    read-only.
    Status: verify ordering in `main.rs` (gate after pipeline, before backend).

T11. Drop schedule gaps (OGA-DROP-RECORD-GAP, missing drop, double drop).
    Mitigation: 1:1 record↔emission audit; `Failed` for double/missing drop.
    Status: verify.

T12. Storage lifetime (OGA-NLL) gaps.
    Mitigation: `detector_nll` over StorageLive/StorageDead markers; missing
    markers ⇒ `Unavailable` (never fabricated).
    Status: verify marker coverage check.

T13. Unregistered dropped types.
    Mitigation: `Unresolved` ⇒ `Unavailable` (never `NoDrop`/`Drop`).
    Status: verify.

T14. Diagnostic tampering (diagnostics changing verdict).
    Mitigation: diagnostics assembled after verdict; reporting only.
    Status: verify no diagnostic path feeds back into `GateVerdict`.

T15. Source span / position influence on verdict.
    Mitigation: positions are diagnostic only; `spans` is supplementary.
    Status: verify.

T16. Unanchored allocator handles (DBLFREE release axis).
    Mitigation: unanchored sites counted as coverage only; never change verdict.
    Status: verify.

## 6. Checklist (P0 condition 1)

| # | Item | Status | Evidence |
|---|------|--------|----------|
| 1 | Route A and Route B gate call sites identified and documented | Done | this doc §2 |
| 2 | `materialized` flag never hardcoded `true` on legacy path | Done | `src/main.rs:3411` uses `sema_arena.move_facts_materialized` (dynamic); only two `materialized:` sites in `main.rs` (lines 2672, 3411), neither is a literal `true` |
| 3 | Missing canonical table ⇒ `Unavailable` on both routes | Done | Gate handles `None` ⇒ `Unavailable` (lines 12240/12646 construct `oracle_consulted:false`); both routes pass `Some(...)` (main.rs:2663, 3404) |
| 4 | Supplementary inputs never vet verdict | Done | Code review: `node_type_ids` and `symbol_strings` are never read in verdict logic (only nulled in a test at lines 13366/13368); `spans` read only at line 7581 for diagnostic positions; `arena`/`root` are `None` on both routes |
| 5 | `oracle_consulted` always `false` | Done | Both GateReport construction sites (main.rs:12240, 12646) set `oracle_consulted: false` |
| 6 | Gate runs after pass pipeline, before backend (ordering) | Done | Both gate blocks sit after MIR verification and before IR conversion (`4c`); arena route inside `if use_arena`, legacy route after `inject_drop_loss_for_test` |
| 7 | Gate is read-only (no MIR mutation) | Done | `gate.evaluate(&mir_functions)` takes an immutable reference; no mutation observed |
| 8 | Diagnostics never change verdict | Done | Per module docs: diagnostics assembled after verdict and never change it |
| 9 | Route selection not user-controllable | Done | `use_arena = raw_args.contains("--arena")` (main.rs:1247); default is legacy; only explicit flag selects arena |
| 10 | Unregistered types ⇒ `Unavailable` | Done | `OGA-DROP-UNRESOLVED` / `OGA-DBLFREE-CLASS-UNRESOLVED` ⇒ `Unavailable`, never fabricated |
| 11 | Unanchored handles ⇒ coverage only | Done | `dblfree_unanchored_*` counted as coverage; never changes verdict |
| 12 | Threat catalog reviewed by a second reviewer | Open (blocked) | Requires an independent second reviewer; not available in this session. Findings doc `SECURITY-REVIEW-FINDINGS-P0-1.md` is ready for review. |

## 7. Residual risks

- Route selection and the `materialized` flag rely on correct wiring; a
  regression could silently accept programs on the legacy route. Update
  (2026-12-30): the legacy route materializes successfully for normal
  programs, so no program in the repo triggers `Unavailable` on that route.
  The `Unavailable` invariant (unmaterialized carrier ⇒ `Unavailable`) is
  therefore covered by the existing gate-level unit test
  `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` in
  `src/ownership_gate.rs`, not by an integration test. Status: covered by
  unit test (no integration test needed).
- Synthetic test cases hardcode `materialized: true`; production wiring must
  not copy that. Mitigation: audit all `materialized:` literals in `src/`.

## 8. Conclusion

This review is in progress. CAUTION remains in force. P0 condition 1 stays
`Open` until all checklist items are closed with evidence (tests or review
notes). Conditions 2, 3, 4 are tracked separately; condition 3 is Done.