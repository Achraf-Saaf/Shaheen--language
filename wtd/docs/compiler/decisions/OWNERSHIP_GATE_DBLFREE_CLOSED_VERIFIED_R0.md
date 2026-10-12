# OGA-DBLFREE (R0) — LEAD FINAL CLOSURE DECISION: CLOSED / VERIFIED 🔒

Date: 2026-09-22 — Authority: Lead Closure Decision (final, binding).

## Decision

**OGA-DBLFREE-R0 = CLOSED / VERIFIED 🔒** — effective immediately, pursuant to:

1. `docs/compiler/DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT.md` — Contract + Evidence report (15 required sections, AC-DBLFREE-1..12, OAD-B-1..5 over carried OAD-D-1..7) delivered per the OGA-DBLFREE-R0 work authorization.
2. `docs/compiler/DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md` — Team-1 role Closure Review: **PASS** kept as-is (Lead directive), after read-only re-verification of every load-bearing citation against the frozen working tree (zero citation corrections, zero source edits).
3. This Lead decision: **no Correction WP is opened and DBLFREE implementation stays LOCKED.** The decisive reason is NOT that a double-free detector is now implemented — it is the opposite: R0 proved the current authority boundary, the honest `Unavailable`, and prevented any claim of exactly-once/double-free evidence that does not exist.

## Basis (accepted by Lead as final)

- **No canonical double-free detection authority — proven.** The only *concrete* double-free prevention on the shipping path is the codegen null-discipline + NULL-guarded runtime free, which is **runtime mitigation, not a proof and not an Ownership Gate input**: `mir_to_ir.rs:1098-1114` (Drop dispatch), `:1220-1229` (null-guarded field free + `store null`), `:1316-1334` (null-guarded pointer free + `store null`), `:1354-1420` (`null_moved_place`/`null_owned_value`; projection early-return `:1356`), `runtime.c:800-805` (`shahin_free` NULL-guard only, **no freed-set**).
- **`security_validator` INV-SEC-12 "No Double Free" is a stub — proven.** `security_validator.rs:155-160` returns `Ok(())` with no body; declared, not implemented, never authority.
- **Canonical exactly-once / double-free evidence channel: NOT PRESENT — proven.** No `DropFact`/`drop_facts`/`drop_fact_ids`/`drop_records`, no freed-set/counter, no canonical drop-table slot in `OwnershipInput` (`ownership_gate.rs:200-227`; `main.rs:822-829`); zero `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records` in `src/`.
- **OGA-DBLFREE today = `Unavailable` — proven.** `ownership_gate.rs:37` (table), `:141-142` (reason verbatim: "double-free detector NOT IMPLEMENTED — no drop-fact + CFG exactly-once-drop evidence"), `:637` (obligation surface), `:1336` (no-verdict path), `:1398` (`evaluate` has no `evaluate_dblfree`/drop branch); gate test asserts the honest NOT IMPLEMENTED state (`:2016-2026`).
- **Exactly-once seed is legacy, non-escalating, gate-disconnected — proven.** `move_tracking.rs:157-169` records `Instruction::Drop` as a consuming `MoveOut` + `is_moved = true` (a second drop yields a duplicate `MoveOut`, in-principle detectable) but never errors and never reaches the gate; `StorageDead` also marks moved (`:171-178`). Leg-only.
- **Legacy double-drop machines are outside authority — proven.** `ownership.rs` AST-only double-drop rejection (`can_drop_variable` `:2070-2128`; `drop_variable` `:2131-2148`; silent skips `:1162-1176,:3192-3198`; `is_dropped` `:2335-2337`); `ownership_pass.rs:497`/`ownership_context.rs:233-239` (advisory oracle); `def_use.rs:213-220` (drop records); `polonius.rs:1111-1134` (set-based — **cannot detect a double-drop**); `nll.rs:1411-1455` legacy `insert_automatic_drops` **has no moved-guard** (legacy-side double-drop *source*, neutralized at runtime only by codegen nulling — reached only via `ast_to_mir.rs:584`, never `main.rs`); `drop_elaboration.rs:360,:536-553` (partial-move field skips, legacy-only).
- **DROP → DBLFREE dependency proven — wins the ordering.** The DBLFREE reason requires DROP's "drop-fact + CFG exactly-once-drop evidence" (`ownership_gate.rs:141-142`); OGA-DROP-R0 closed/verified establishes the schedule as the prerequisite. **DBLFREE must not open before a canonical OGA-DROP schedule exists.**
- **One-MIR invariant verified** — `main.rs:865-870` pointer assert; the single gate-judged buffer is the same allocation lowered to null-guarded frees at codegen (`main.rs:1033-1039,:1066,:1074`); DCE never removes a `Drop` (`mir_optimize.rs:89-94`).
- **The decisive point (Lead):** the absence of a canonical double-free authority **is NOT a failure of R0** — it is among the most important outputs of the contract. The Gate must never claim exactly-once/double-free evidence that does not exist; therefore **OGA-DBLFREE = Unavailable is the correct behavior today**, and the codegen/runtime null-guard, however effective, is runtime mitigation — not proof — and must not be treated as gate-visible evidence.

## Closure ruling (per obligation item)

| Item | Ruling |
|---|---|
| Canonical double-free detection authority | ❌ Not present — **proven** |
| INV-SEC-12 "No Double Free" | Stub (`Ok(())`) — **proven**; fenced as declared-but-unimplemented |
| Canonical DropFact / drop / freed evidence channel | ❌ Not present — **proven** |
| OGA-DBLFREE current verdict | `Unavailable` — **proven** |
| Codegen/runtime null-guard | Runtime mitigation only — **proven**; NOT gate evidence |
| Exactly-once seed (MoveData Drop→MoveOut) | Legacy, non-escalating, gate-disconnected — **proven** |
| Legacy double-drop machines | Outside shipping authority — **proven** |
| One-MIR invariant | ✅ proven |
| DROP → DBLFREE dependency | ✅ proven |
| DBLFREE implementation | 🔒 **remains LOCKED** |
| OAD-D-1..7 (carried) + OAD-B-1..5 | 🔒 open as **future gates** |
| Implementation | ❌ not opened |
| Test / source modifications | ❌ none |
| **OGA-DBLFREE-R0** | 🔒 **CLOSED / VERIFIED** |

## Status of OAD-D-1..7 and OAD-B-1..5

**OAD-D-1..7 (carried from OGA-DROP-R0) and OAD-B-1..5 (canonical needs-drop; drop-schedule producer; transport slot; drop semantics; enforcement boundary; destructor representation; DBLFREE/NLL ordering; intermediate observability of the runtime-defense state (B-1); INV-SEC-12 status (B-2); double-free violation set + Place granularity incl. the `:1356` projection corner (B-3); whether the arena path emits projection `Operand::Move` (B-4); DBLFREE-vs-UAD/drop-tracking relationship (B-5)) are NOT reasons to keep R0 open.** They are Architectural Open Decisions to be resolved only when a future DBLFREE-related WP is opened — first by establishing the canonical OGA-DROP schedule. They must not today be converted into implementation, nor into a pseudo-closure. **NLL OAD-1..7 remain future gates** as previously decided; closing DBLFREE-R0 does not auto-open any of them.

```
OGA-DBLFREE-R0
├── Contract                  ✅ CLOSED
├── Evidence                  ✅ VERIFIED
├── Authority boundary        ✅ VERIFIED (no canonical double-free authority — correct state)
├── One-MIR                   ✅ VERIFIED
├── Safety separation         ✅ VERIFIED (codegen/runtime null-guard = mitigation, not proof)
├── Dependency DAG (DROP→DBLFREE, MOVE→DBLFREE, CFG→DBLFREE) ✅ VERIFIED
├── Production double-free authority ❌ NOT CLAIMED
└── Future OAD-D-1..7 + OAD-B-1..5 🔒 OPEN / DEFERRED
```

## Line-index drift classification (Lead ruling — unchanged)

The NLL report §15 source-index staleness remains a **documentation-only, decoupled matter** — explicitly NOT tied to the DBLFREE closure, and NOT auto-restamped:

- `ownership_gate.rs` line numbers have drifted ≥13 lines (documented current state this session: `owned_obligations :620-639`, `no_verdict :1320-1350`, `overall_verdict :645-659`, pass identity `:1648-1653`, `build_cfg :565`, `DOUBLE_FREE_UNAVAILABLE_REASON :141-142`).
- `main.rs` is stable (re-read end-to-end this session; matches the NLL-R0/DROP-R0 citation sets).
- The NLL deliverable is unchanged and NOT re-opened; **no automatic implementation or restamp is triggered** by this closure.
- Recorded as: `NLL R0 source-index restamp = documentation maintenance only, pending explicit authorization; not a reopening of the NLL contract, not bound to DBLFREE closure.` The restamp (if ever executed) is a read-only documentation-maintenance task subject to explicit Lead authorization.

## Global ownership-gate state

| Obligation | Status |
|---|---|
| OGA-UAM | CLOSED / VERIFIED 🔒 |
| OGA-MOVE | CLOSED / VERIFIED 🔒 |
| OGA-BORROW | CLOSED / VERIFIED 🔒 |
| OGA-NLL | **R0/R1 Contract+Evidence CLOSED / VERIFIED 🔒** (production engine NOT claimed; OAD-1..7 open as future gates) |
| OGA-DROP | **LOCKED 🔒 — R0 Contract+Evidence CLOSED / VERIFIED** |
| OGA-DBLFREE | **LOCKED 🔒 — R0 Contract+Evidence CLOSED / VERIFIED (now)** |

Official status line (Lead):

```
P0                    CLOSED / VERIFIED 🔒
P1-A                  CLOSED / VERIFIED 🔒
P1-B                  CONTRACT APPROVED / implementation track
OGA-NLL-R1            CLOSED / VERIFIED 🔒
OGA-DROP-R0           CLOSED / VERIFIED 🔒
OGA-DBLFREE-R0        CLOSED / VERIFIED 🔒
DBLFREE implementation LOCKED 🔒
```

## Operational consequence (binding)

**R0 is officially closed.** There is currently:

- No Correction WP for OGA-DBLFREE-R0
- No implementation WP
- No double-free detector / `evaluate_dblfree` / `DoubleFreeOutcome` work
- No canonical double-free authority construction
- No modification to codegen null-guard/free discipline (`mir_to_ir`) or runtime (`runtime.c`)
- No modification to `arena_to_mir` drop emission
- No modification to `ownership_gate`
- No modification to MIR
- No modification to P1-B, NLL, or any producers
- No team reopening

Reaching a double-free detector later requires an **independent opening decision** built on the precondition chain: (1) a canonical OGA-DROP schedule exists as gate evidence; (2) OAD-B-3/4 fix the violation set + Place granularity; (3) OAD-B-2 fixes INV-SEC-12 status; (4) a dedicated AC-DBLFREE-I series + non-crash-probe test strategy; (5) OAD-B-1 fixes interim observability. Any subsequent transition must come through an **independent Contract/WP** that determines **Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval**.

## Architectural separation (final)

```
MOVE
  │
  ▼
DROP ──► DBLFREE
        (LOCKED until DROP establishes the canonical schedule)
```

Because DROP has no canonical scheduling authority yet, **OGA-DROP = Unavailable and DBLFREE = LOCKED are the correct outcomes** — there is no justification to jump to detector implementation, and the codegen/runtime null-guard's effectiveness does not substitute for a gate-visible proof.

```
R0 = proof of current double-free boundaries, the honest Unavailable, and the
     DROP→DBLFREE contract ordering — NOT a double-free detector implementation.
```

**OGA-DBLFREE-R0: CLOSED / VERIFIED 🔒**

**STOP** — record complete. No commit issued; working tree source unchanged by this phase. The DBLFREE report status header is stamped; the DBLFREE closure review is preserved as-is (PASS) per Lead directive.