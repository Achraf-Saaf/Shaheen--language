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

### F10. Second reviewer not yet engaged (Open)
- The threat catalog and findings have not been reviewed by a second reviewer.
- Status: Open (checklist item 12). Requires a reviewer independent of the author.
- Sign-off block: see `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` §7.6 and §5 below.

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
| 9 | Route selection not user-controllable | Done |
| 10 | Unregistered types ⇒ `Unavailable` | Done |
| 11 | Unanchored handles ⇒ coverage only | Done |
| 12 | Second reviewer | Open (F10) |

## 4. Conclusion

The review found the gate paths fail-closed by construction for the checked
items. One item remains open: second reviewer sign-off (F10). CAUTION remains
in force. Condition 1 stays `Open`.

## 5. Second reviewer sign-off (required, not yet completed)

Reviewer must be independent of the author of these documents and the gate
code. Intentionally blank; item 12 stays Open.

- Reviewer name / identity: ______________________________
- Date: ______________________________
- Reviewed: `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` + this file
- Findings / disagreements: ______________________________
- Sign-off: ______________________________