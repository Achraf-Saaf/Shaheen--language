# OGA-DBLFREE — LEAD CONTRACT APPROVAL DECISION: APPROVED / RATIFIED / FROZEN 🔒 (contract only; no implementation window)

Date: 2026-09-23 — Authority: Lead Architectural Review / Approval Decision (final, binding).

## Decision

**OGA-DBLFREE Contract WP = APPROVED / RATIFIED / FROZEN 🔒**, based on:

1. `docs/compiler/DBLFREE_IMPLEMENTATION_CONTRACT_WP.md` — Contract Work Package (Authority Chain → Invariants → Dependencies → OAD-B Re-scoring → Evidence → Exclusions → Acceptance Criteria → Implementation Boundary → Approval). Delivered per the command `AUTHORIZE — OGA-DBLFREE CONTRACT REACTIVATION / SCOPE RECONFIRMATION` (README-only phase).
2. This Lead decision, reviewed against the current architectural state, with special attention to the **OGA-DROP-I → DBLFREE transition** (OGA-DROP-I = CLOSED / VERIFIED / FROZEN 🔒, 2026-09-23).

**The WP succeeded on the decisive point:** DBLFREE is no longer built on the premise that the drop-schedule channel is missing. After OGA-DROP-I the channel exists and is frozen; whether that evidence *suffices* for an exactly-once-destruction proof remains an implementation-phase question. **This separation is architecturally correct.**

**Scope of the approval:** the *contract and its ratified resolutions only.* It does **NOT** open any implementation window. **OGA-DBLFREE implementation stays LOCKED 🔒 — ❌ NOT AUTHORIZED.** No source change, no tests, no Cargo, no commits, no implementation start.

## Ratifications (binding)

### 1. Authority Chain — RATIFIED ✅

```
SemanticArena
    ↓
ArenaToMir
    ↓
MIR Move + Drop evidence
    ↓
Ownership Gate
    ↓
OGA-DROP
    ↓
OGA-DBLFREE
    ↓
single Accept / Reject verdict
```

DBLFREE is **not** a new Authority, **not** a second gate, **not** a second MIR. This becomes the official contract.

### 2. DROP → DBLFREE — RATIFIED ✅ (evidence availability ≠ evidence sufficiency)

Currently true (frozen): `MirDropRecord` exists; `MirFunction.drop_records` exists; the carrier is frozen; `evaluate_drop` consumes the channel; move truth exists; CFG exists; `need_drop` is presence-aware. **The dependency is therefore actually available.** Not yet proven: that this evidence suffices for exactly-once across branches/merges/returns. **This is exactly where an implementation must begin.**

### 3. The three levels — RATIFIED ✅

```
Level 1: DROP scheduling integrity      → OGA-DROP
Level 2: Exactly-once destruction       → OGA-DBLFREE
Level 3: Runtime free safety            → codegen/runtime defense
```

Therefore, binding and never to be broken later:
```
NULL guard ≠ double-free proof
runtime free() behavior ≠ Ownership Gate evidence
OGA-DROP correctness ≠ DBLFREE correctness
```

### 4. Legal Evidence Model — RATIFIED ✅ with one binding addition

Model `E-2 ∧ E-4 ∧ E-5 ∧ E-1` is accepted as the evidence boundary. **Binding addition:** exactly-once is **not** proven from the schedule alone. The detector must run a **state-transition model** of the representation:

```
Uninitialized
      ↓ initialize
Initialized
      ↓ move
Consumed
      ↓ reinitialize
Initialized
      ↓ drop
Destroyed
```

Illegal transitions the detector must catch (at minimum):
```
Destroyed → Drop        = double destruction
Consumed → Drop         = moved-out destruction
Uninitialized → Drop    = invalid destruction
```
Legal: `Consumed → Initialized → Drop`. (This is consistent with B-3(c) still needing initialization admission.)

### 5. OAD-B — Lead adjudication (re-scoring of the WP Sec. 7 proposal where differing)

| OAD | Lead decision |
|---|---|
| B-1 | **OPEN** — non-blocking |
| B-2 | **PROVEN / CLOSED as NON-AUTHORITATIVE FENCE** (reclassified from UNAVAILABLE) — `security_validator.rs` INV-SEC-12 is a known stub and the contract forces it to be non-authoritative; this is not "evidence unavailable" but a known, forbidden component. Rationale: prevents `Unavailable` from becoming a mixture of "missing evidence" and "known-and-forbidden component". |
| B-3(a) | **PROVEN boundary / implementation extension required** |
| B-3(b) | **PROVEN-definable** |
| B-3(c) | **OPEN** |
| B-3(d) | **OPEN** (hard pre-implementation gate via B-4) |
| B-4 | **OPEN — must resolve before implementation** |
| B-5 | **PROVEN / CLOSED** |

### 6. Acceptance Criteria — RATIFIED ✅

- **AC-DBLFREE-1..12 = RATIFIED AS CONTRACT CRITERIA** (AC-5 and AC-12 stand as superseded/obsolete *wording*; history preserved, nothing silently deleted).
- **AC-DBLFREE-I-1..12 = RATIFIED AS FUTURE IMPLEMENTATION ACCEPTANCE CRITERIA** — applicable only with a future Implementation Authorization; they are **not** implementation now.

## Binding supplementary requirements (conditions for any future implementation)

### R-A — CFG feasibility semantics must be chosen, not assumed

The phrase "every feasible CFG path" is insufficient for an implementation contract. Distinguish:

- **CFG-reachable path** vs **semantically feasible path**.

Without a path-feasibility solver, DBLFREE must not claim semantic feasibility magically. The implementation WP must select exactly one of:

- **Model A — Conservative CFG model:** judges all CFG paths reachable by analysis; or
- **Model B — Feasibility-aware model:** only if a canonical mechanism exists to prove certain paths infeasible.

**No new feasibility analysis may be invented inside DBLFREE without an independent contract.** This point must be resolved in the Implementation Contract before code.

### R-B — Place / projection boundary = hard pre-implementation gate

OAD-B-4 is not resolved by guessing. The implementation must **not** assume whole-local semantics merely because DROP-I was whole-place. It must read the existing truth in:

```
move_records
canonical_move
Place / Projection
```

then formally declare whether the R1/R2 model is **whole-place**, **projection-aware**, or a **defined boundary between the two**. Therefore **B-3(d) + B-4 = hard pre-implementation contract gates.**

## Implementation Boundary — RATIFIED 🔒

- **Permitted touch-set (at implementation time only, after separate authorization):** `src/ownership_gate.rs`; reading `func.drop_records`, `func.move_records`, `func.canonical_move`, `input.type_props.need_drop`, `MirCfg` — read-only evidence.
- **Forbidden touch-set (hard):** `arena_to_mir.rs`, `MirDropRecord`, `drop_records` carrier, `evaluate_drop`, P1-B, OGA-NLL, OGA-DROP-I, `mir_to_ir.rs`, `runtime.c`, `security_validator.rs`.
- This preserves orthogonality and prevents DBLFREE from becoming a remediation of the compiler pipeline.

## Official state

| Obligation | Status |
|---|---|
| P0 | CLOSED / VERIFIED / FROZEN 🔒 |
| P1-A | CLOSED / VERIFIED / FROZEN 🔒 |
| P1-B | CLOSED / VERIFIED / FROZEN 🔒 |
| OGA-NLL-R1 | CLOSED / VERIFIED / FROZEN 🔒 |
| OGA-DROP-R0 | CLOSED / VERIFIED / FROZEN 🔒 |
| OGA-DROP-I | CLOSED / VERIFIED / FROZEN 🔒 |
| **OGA-DBLFREE — Contract** | **APPROVED / RATIFIED / FROZEN 🔒** |
| **OGA-DBLFREE — Implementation** | **LOCKED 🔒 / ❌ NOT AUTHORIZED** |
| Source tree | UNCHANGED |

## Operational consequence (binding)

**The current phase is architecturally closed.** There is currently:

- No `Implementation Authorization` of any kind
- No DBLFREE detector / `evaluate_dblfree` / `DoubleFreeOutcome` work
- No implementation WP
- No modification to `ownership_gate.rs` / MIR / carrier / emitter / codegen / runtime / `security_validator`
- No tests, no Cargo/build/test runs, no commits

A future opening will come only through a **separate and explicit command**:

```
IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE
```

Only then is an Implementation WP written/executed, with **B-3(c), B-3(d), B-4** — specifically **initialization/reinitialization state, Place granularity, CFG feasibility semantics** — resolved **before any code** is permitted, running `Implementation → Evidence Report → Closure Review → CLOSED / VERIFIED → STOP`.

**RECORDED.** OGA-DBLFREE Contract = APPROVED / RATIFIED / FROZEN 🔒. No implementation window is open. 🔴🔒

**STOP** — record complete. The WP header and §11/§13 are stamped; no commit issued; working tree source unchanged by this phase.