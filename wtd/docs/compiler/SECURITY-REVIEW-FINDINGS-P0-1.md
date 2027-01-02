# Security Review Findings — Ownership & Gate Paths (P0 Condition 1)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
This is the findings document for the independent security review of P0 gate
condition 1 (`P0_GATE_DECISION_B28.md`, section 5). Condition 1 stays `Open`
until item 12 (second reviewer) is closed.

## 1. Scope reviewed

- `src/main.rs`: both gate call sites (arena route, legacy route), the
  `OwnershipInput` construction, and route selection (`use_arena`).
- `src/ownership_gate.rs`: `GateVerdict`, `OwnershipInput`, `CanonicalMoveTable`,
  `oracle_consulted`, diagnostics assembly.
- `docs/compiler/THREAT-MODEL-OWNERSHIP-GATE-P0-1.md`: threat catalog and
  checklist.

## 2. Findings

### F1. Verdict authority is sound by construction (Pass)
- `GateVerdict` has exactly three states: `Accept`, `Reject`, `Unavailable`.
- `overall_verdict` is a pure function of obligations; `Failed > Unavailable >
  Satisfied` ordering holds.
- `PassResult.success` is not the authority channel; only `report.verdict` is.
- Evidence: `src/ownership_gate.rs` (GateVerdict enum, ObligationStatus).

### F2. Oracle is never consulted (Pass)
- Both `GateReport` construction sites set `oracle_consulted: false`.
- Evidence: `src/ownership_gate.rs` lines 12240, 12646.

### F3. `materialized` flag is dynamic on both routes (Pass)
- Arena route (main.rs:2672): `materialized: sema.move_facts_materialized`.
- Legacy route (main.rs:3411): `materialized: sema_arena.move_facts_materialized`.
- Neither is a hardcoded `true`. An unmaterialized carrier reports
  `OGA-UAM`/`OGA-MOVE` `Unavailable`, never `Satisfied`.
- Evidence: grep `materialized:` in `src/main.rs` (two sites, both dynamic).

### F4. Missing canonical table ⇒ `Unavailable` (Pass)
- Gate handles `None` canonical/canonical_move by reporting `Unavailable`.
- Both routes pass `Some(...)`, so this path is not exercised in production,
  but the fail-closed behavior exists.
- Evidence: `src/ownership_gate.rs` match arms with `None` branch.

### F5. Gate is read-only and correctly ordered (Pass)
- `gate.evaluate(&mir_functions)` takes an immutable reference; no MIR mutation.
- Both gate blocks run after MIR verification and before IR conversion (4c).
- Evidence: `src/main.rs` gate blocks at ~2633 (arena) and ~3360 (legacy).

### F6. Route selection is explicit, not input-derived (Pass)
- `use_arena = raw_args.contains("--arena")` (main.rs:1247).
- Default is the legacy route. Only the explicit `--arena` flag selects arena.
- Conflicting `--arena`/`--legacy` under `--pkg` is rejected.
- Evidence: main.rs:1247, 277-279.

### F7. Unregistered types and unanchored handles fail closed (Pass)
- Unregistered dropped types ⇒ `OGA-DROP-UNRESOLVED` /
  `OGA-DBLFREE-CLASS-UNRESOLVED` ⇒ `Unavailable`.
- Unanchored allocator handles are counted as coverage only and never change
  the verdict.
- Evidence: `src/ownership_gate.rs` constants and unanchored counting.

### F8. Diagnostics are reporting-only (Pass, by contract)
- Diagnostics are assembled after the verdict and never change it.
- Evidence: module-level docs in `src/ownership_gate.rs`.

### F9. Supplementary inputs are context hints (Pass, closed 2026-12-30)
- Audit of `src/ownership_gate.rs`: zero reads of `self.input.arena`, `root`,
  `symbol_strings`, `node_type_ids`, `receiver_kinds`.
- `self.input.spans` is read only in `span_location()` (line 7581), which
  returns `Option<(line, column)>` and feeds diagnostic `location` fields only.
- Status: Done (checklist item 4).

### F10. Second reviewer sign-off (Closed — Conditional)
- The project owner (user) reviewed the threat catalog and findings personally
  and signed off on 2026-12-30. That sign-off is not independent.
- Independent review panel (security/abuse, correctness, architecture) signed
  off on 2026-12-30. Overall verdict: Conditional. T1, T4, T8, T9 are
  Conditional; all other threats Accepted. See
  `P0-1-INDEPENDENT-REVIEW-RESPONSES.md` and §7.8 of the threat model.
- Status: Closed (checklist item 12, independent review performed).

## 3. Checklist status

| # | Item | Status |
|---|------|--------|
| 1 | Routes identified and documented | Done |
| 2 | `materialized` never hardcoded `true` on legacy path | Done |
| 3 | Missing canonical table ⇒ `Unavailable` | Done |
| 4 | Supplementary inputs never vet verdict | Done (F9) |
| 5 | `oracle_consulted` always `false` | Done |
| 6 | Gate ordering | Done |
| 7 | Gate read-only | Done |
| 8 | Diagnostics reporting-only | Done (by contract) |
| 9 | Route selection caller-selectable; every route fails closed | Done |
| 10 | Unregistered types ⇒ `Unavailable` | Done |
| 11 | Unanchored handles ⇒ coverage only | Done |
| 12 | Second reviewer | Done (F10 closed — independent review panel, overall Conditional) |

## 4. Conclusion

The review found the gate paths fail-closed by construction for the checked
items. The project owner (user) signed off on 2026-12-30 (not independent).
An independent review panel (security/abuse, correctness, architecture)
signed off on 2026-12-30 with overall verdict Conditional (T1, T4, T8, T9
Conditional). `CAUTION` remains in force; no approval sentence was written in
`CAUTION-LIFT-RECORD.md`.

## 5. Second reviewer sign-off (completed 2026-12-30)

- Reviewer name / identity: Project owner (user; GitHub account `Achraf-Saaf`)
- Date: 2026-12-30
- Reviewed: `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` + this file
- Findings / disagreements: Sign-off given. No disagreement recorded.
- Sign-off: Reviewed both documents personally and signed off; date 2026-12-30.

This closes item 12. `CAUTION` remains in force.
