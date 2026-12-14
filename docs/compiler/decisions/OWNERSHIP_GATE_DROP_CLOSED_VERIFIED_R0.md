# OGA-DROP (R0) — LEAD FINAL CLOSURE DECISION: CLOSED / VERIFIED 🔒

Date: 2026-09-22 — Authority: Lead Closure Decision (final, binding).

## Decision

**OGA-DROP-R0 = CLOSED / VERIFIED 🔒** — effective immediately, pursuant to:

1. `docs/compiler/DROP_R0_CONTRACT_AND_EVIDENCE_REPORT.md` — Contract + Evidence report (15 required sections, AC-DROP-1..12) delivered per the OGA-DROP-R0 work authorization.
2. `docs/compiler/DROP_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md` — Team-1 role Closure Review: PASS, after read-only re-verification of every load-bearing citation against the frozen working tree (3 citation line-refreshes: `build_cfg` gate site `ownership_gate.rs:552`→`:565`; zero source edits).
3. This Lead decision: **no Correction WP is opened.** The decisive reason is NOT that a drop detector is now implemented — it is the opposite: R0 proved the current authority boundary, the honest `Unavailable`, and prevented any claim of drop evidence that does not exist.

## Basis (accepted by Lead as final)

- **`Canonical DropFact` / drop transport: NOT PRESENT — proven.** No `DropFact`/`drop_facts`/`drop_fact_ids`/`drop_records`, no canonical drop-table slot in `OwnershipInput` (`ownership_gate.rs:200-227`; `main.rs:814-830`), zero `CanonicalDropTable|MirDropRecord|DropNote|drop_table` in `src/`.
- **OGA-DROP today = `Unavailable` — proven.** `ownership_gate.rs:36` (table), `:139-140` (reason: "no drop-schedule evidence source — drop correctness not gate-checkable today"), `:636` (obligation surface), `:1335` (no-verdict path).
- **Shipping drop semantics = static LIFO scope-exit only — proven.** `drop_all_active_locals` `arena_to_mir.rs:685-711` (unconditional `Instruction::Drop` `:705` + `StorageDead` `:708`, static `type_needs_drop_static` `:713-726`; call sites `:1179,:2094,:2178,:2300,:3632`).
- **Legacy conditional/partial/drop machinery is outside shipping authority — proven.** `drop_elaboration.rs` (flags/partial-move `:28-98,:478-568`, entry `:656-660` legacy-only `ast_to_mir.rs:587,:619`; `borrow_check.rs:890`); `nll.rs` drop helpers `:1287,:1372,:1411,:1533`; `liveness_advanced::compute_drop_tracking` `:274` (zero shipping callers); `polonius` UAD/dangling `:1111,:1255`; `move_tracking.rs:104,:157-169`.
- **One-MIR invariant verified** — `main.rs:865-870` pointer assert; gate judges the pristine buffer whose drops were born in the single shipping `ArenaToMir` lowering.
- **MOVE → DROP dependency proven** — a `Drop` is a consuming event in move-data semantics (`move_tracking.rs:157-169`); drop correctness is defined against the canonical move schedule.
- **DROP → DBLFREE dependency proven** — the DBLFREE reason requires "drop-fact + CFG exactly-once-drop evidence" (`ownership_gate.rs:141-142`); DBLFREE is a successor obligation.
- **The decisive point (Lead):** the absence of a canonical drop authority is **NOT a failure of R0** — it is among the most important outputs of the contract. The Gate must never claim drop evidence that does not exist; therefore **OGA-DROP = Unavailable is the correct behavior today**.
- **No closure-blocking issue remains** for closing R0.

## Closure ruling (per obligation item)

| Item | Ruling |
|---|---|
| Canonical DropFact / drop transport | ❌ Not present — **proven** |
| OGA-DROP current verdict | `Unavailable` — **proven** |
| Shipping drop semantics | Static LIFO scope-exit only — **proven** |
| Legacy conditional/partial/drop machinery | Outside shipping authority — **proven** |
| One-MIR invariant | ✅ proven |
| MOVE → DROP dependency | ✅ proven |
| DROP → DBLFREE dependency | ✅ proven |
| DBLFREE | 🔒 **remains LOCKED** |
| OAD-D-1..7 | 🔒 open as **future gates** |
| Implementation | ❌ not opened |
| Test / source modifications | ❌ none |
| **OGA-DROP-R0** | 🔒 **CLOSED / VERIFIED** |

## Status of OAD-D-1..7 (and NLL OAD-1..7)

**OAD-D-1..7 are NOT reasons to keep R0 open.** They are Architectural Open Decisions to be resolved when a future DROP-related WP is opened. They must not today be converted into implementation, nor into a pseudo-closure. Likewise **NLL OAD-1..7 remain future gates** as previously decided; closing DROP-R0 does not auto-open any of them.

```
OGA-DROP-R0
├── Contract                  ✅ CLOSED
├── Evidence                  ✅ VERIFIED
├── Authority boundary        ✅ VERIFIED (no canonical drop authority — correct state)
├── One-MIR                   ✅ VERIFIED
├── Safety separation         ✅ VERIFIED
├── Dependency DAG (MOVE→DROP→DBLFREE) ✅ VERIFIED
├── Production drop authority ❌ NOT CLAIMED
└── Future OAD-D-1..7         🔒 OPEN / DEFERRED
```

## Line-index drift classification (Lead ruling)

The ownership_gate.rs line-index drift noted in the DROP report §14 is **documentation maintenance only, not an architecture correction, and not a reason to keep R0 open**:

- `ownership_gate.rs` line numbers have moved (documented current state this session, e.g. `owned_obligations :620-639`, `no_verdict :1320-1350`, `overall_verdict :645-659`, pass identity `:1648-1653`, `build_cfg :565`).
- `main.rs` is stable (re-read end-to-end this session; matches the NLL-R0 citation set).
- The NLL deliverable is unchanged.

**Recorded as:** `NLL R0 source-index restamp = documentation maintenance only; not a reopening of the NLL contract or implementation.` No reopening of NLL and no code modification is required. Per protocol the closed NLL deliverable is **not modified now**; the restamp (if ever executed) is a read-only documentation-maintenance task subject to explicit authorization.

## Global ownership-gate state

| Obligation | Status |
|---|---|
| OGA-UAM | CLOSED / VERIFIED 🔒 |
| OGA-MOVE | CLOSED / VERIFIED 🔒 |
| OGA-BORROW | CLOSED / VERIFIED 🔒 |
| OGA-NLL | **R0 Contract+Evidence CLOSED / VERIFIED 🔒** (production engine NOT claimed; OAD-1..7 open as future gates) |
| OGA-DROP | **LOCKED 🔒 — R0 Contract+Evidence CLOSED / VERIFIED** (now) |
| OGA-DBLFREE | LOCKED 🔒 |

Official status line (Lead):

```
P0          CLOSED / VERIFIED 🔒
P1-A        CLOSED / VERIFIED 🔒
P1-B        CONTRACT APPROVED / implementation track
OGA-NLL-R1  CONTRACT DRAFT / design boundary
OGA-DROP-R0 CLOSED / VERIFIED 🔒
DBLFREE     LOCKED 🔒
```

## Operational consequence (binding)

**R0 is officially closed.** There is currently:

- No Correction WP for OGA-DROP-R0
- No implementation WP
- No drop-schedule/detector work
- No canonical drop authority construction
- No modification to `arena_to_mir` drop emission
- No modification to `ownership_gate`
- No modification to MIR
- No team reopening

Reaching a drop-schedule detector later requires an **independent opening decision** built on OAD-D-1..7 (canonical needs-drop classifier; drop-schedule producer; `OwnershipInput` drop transport slot; drop semantics incl. partial-move/conditional handling; enforcement boundary; destructor representation; DBLFREE/NLL ordering).

## Architectural separation (final)

```
MOVE
  │
  ▼
DROP
  │
  ▼
DBLFREE
```

Because DROP has no canonical scheduling authority yet, **OGA-DROP = Unavailable and DBLFREE = LOCKED are the correct outcomes** — there is no justification to jump to detector implementation.

```
R0 = proof of current drop boundaries, the honest Unavailable, and the MOVE→DROP→DBLFREE
     contract ordering — NOT a drop detector implementation.
```

**OGA-DROP-R0: CLOSED / VERIFIED 🔒**

**STOP** — record complete. No commit issued; working tree source unchanged by this phase.