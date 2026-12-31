# SH-OWNSEC-GATE-ENFORCEMENT-01 — Read-Only Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests run).

## 2. Compilation routes (source-proven)

### Route A — Default path
CLI → parse/semantic analysis (diagnostics → exit 1 on error) → ast_to_mir (NLL validate_nll per function, emit_diagnostic) → MIR validation (bypassable by --force) → commit_drop_schedule → Ownership Gate evaluate (Reject/Unavailable → exit 1/2) → backend generate_ir_from_mir (Result, Err → exit 1) → llc.

### Route B — Arena path
CLI → parse/semantic → arena_to_mir (lower_errors → exit 1 on non-empty) → (NEW) NLL adapter (clone + insert_automatic_drops + validate_nll, fatal on non-empty) → MIR validation (bypassable by --force) → Ownership Gate evaluate (Reject/Unavailable → exit) → backend (Result) → llc.

### Route C — Tooling (xtask, debug_e16)
Separate binaries; not production compilation paths.

## 3. Gate/NLL/backend order
- NLL (default: during MIR construction; arena: adapter before gate) executes before the gate.
- Gate executes before backend on both paths.
- Backend controlled errors (Result) execute before llc.

## 4. Bypass/override findings
- `--force` bypasses MIR validation errors (has_validation_errors) and pre/post validation, but does NOT bypass semantic diagnostics, the NLL adapter, or the Ownership Gate (Reject/Unavailable always exit 1/2). (PROVEN BY SOURCE.)
- `--dump-gate-report` is observability only; does not alter verdict.
- No flag bypasses the gate. No direct production CLI path skips NLL/gate.
- The arena path previously skipped NLL; now fixed (SH-OWNSEC-NLL-ARENA-03). (PROVEN BY SOURCE.)

## 5. Verdict semantics
- `Accept` → proceeds.
- `Reject` → exit 1.
- `Unavailable` → exit 2.
- `Failed` obligation precedence over `Unavailable` (per ownership_gate docs).

## 6. Existing tests
- `cli_1b_f_move2_drop_insertion.rs`: E40001 before gate → no GATE-REPORT (real CLI).
- `arena_nll_borrow_conflict.rs`: NLL rejection on arena → exit 1, no gate/backend (real CLI).
- `b6_arena_gate_report.rs`: gate report emission, verdict agreement.
- `cli_partial_move_verdict_cells.rs`: gate verdict cells.
- Gap: no single end-to-end test proving a gate-Rejected program never reaches llc/backend on the default path (inferred from exit 1 before backend code).

## 7. Classification
PARTIALLY VERIFIED

Call graph proves no supported production path bypasses NLL or the gate (PROVEN BY SOURCE). Test evidence covers NLL rejection and gate rejection separately, but no single test proves "rejected → backend not reached" end-to-end on both paths. Gate acceptance is not runtime safety.
