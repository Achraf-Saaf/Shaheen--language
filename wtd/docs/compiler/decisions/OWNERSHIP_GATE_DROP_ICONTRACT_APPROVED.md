# OGA-DROP-I — LEAD CONTRACT APPROVAL DECISION: APPROVED 🔒 (contract only; no implementation window)

Date: 2026-09-22 — Authority: Lead Closure/Approval Decision (final, binding).

## Decision

**OGA-DROP-I Contract WP = APPROVED 🔒**, and **OAD-D-1..7 = APPROVED 🔒**, based on:

1. `docs/compiler/DROP_I_CONTRACT_WP.md` — Contract Work Package (Authority → Invariants → Evidence → Exclusions → AC-DROP-I-1..12 → Approval).
2. `docs/compiler/DROP_I_CONTRACT_WP_CLOSURE_REVIEW.md` — Team-1 role Closure Review: PASS (pre-Lead), zero corrections, read-only.
3. This Lead decision, with two **binding explanatory guardrails (قيدان) adopted as architectural interpretation** — NOT an Amendment and NOT a redesign. A separate Amendment was neither requested nor issued.

**Scope of the approval:** the *contract and its recommended resolutions only.* It does **NOT** open any implementation window. **OGA-DROP-I implementation stays LOCKED; DBLFREE stays LOCKED.**

## The two binding guardrails (fixed in the contract, architectural interpretation)

### Guardrail G1 — No re-interpretation of `is_drop` beyond the DROP obligation boundary

The promotion of `TypePropertyMap.is_drop` to a **presence-aware** drop classifier is approved **for the OGA-DROP obligation boundary ONLY**:

```
registered type
    ├─ is_drop = true  → Drop obligation
    └─ is_drop = false → No Drop obligation
unresolved / missing registration
    └─→ Unavailable
```

- Forbidden: `missing registration → is_drop:false → silently accepted` (this would convert absence of knowledge into a negative fact, unacceptable in the Ownership Gate).
- This is **NOT** a general redesign of `TypePropertyMap` (`type_properties.rs`). The scope is exactly: absence of canonical type registration = `Unavailable` **in the DROP obligation**. Any additional semantics beyond that scope require an **independent Contract** before implementation.

### Guardrail G2 — No evidence jump to DBLFREE

`MirDropRecord` / `drop_records` are **canonical scheduling evidence for OGA-DROP ONLY** — they are NOT automatically a proof of exactly-once for DBLFREE. The strict, preserved chain:

```
DROP scheduling evidence
        ↓
      OGA-DROP
        ↓
     [future]
        ↓
     DBLFREE
```

Forbidden: `drop_records ⇒ exactly-once ⇒ DBLFREE`. **DBLFREE remains LOCKED** per the DBLFREE-R0 closure decision; its reason string requires DROP's drop-fact + CFG exactly-once evidence to be established first (`ownership_gate.rs:141-142`). DROP-I must not, in any artifact, claim double-free proof.

## Basis (accepted by Lead as final)

- **OAD-D-1 (canonical needs-drop classifier)** — the presence-aware `is_drop` promotion is approved in full. It is a **correctness precondition, not an optimization**: the current `unresolved()` default has `is_drop:false` (`type_properties.rs:57-68,:106-108`), which would silently classify unknown types as no-drop — converting absence of knowledge into a negative fact. The gate's anti-fabrication ceiling (`ownership_gate.rs:22-27,:39-42`) forbids this. With G1, the promotion stays scoped to the DROP obligation.
- **Carrier architecture (`MirDropRecord`)** — the principle is approved:
  ```
  SemanticArena → ArenaToMir → MirFunction
      ├─ move_records
      └─ drop_records  (future)
              ↓
          Ownership Gate
              ↓
        evaluate_drop
  ```
  Mirrors `MirMoveRecord` (`mir.rs:300-327`; `move_records` `:564`); records are execution/scheduling records, never authority by themselves (mir.rs:302-308). With G2, they are scheduling evidence for OGA-DROP only.
- **No new `OwnershipInput` slot** (`ownership_gate.rs:200-227`; `main.rs:814-829`) — approved: preserves the existing boundary instead of creating a second canonical channel; the schedule rides the gate-visible buffer (`drop_records`), read as `func.move_records` is read today (`ownership_gate.rs:813,:909`).
- **OAD-D-2..7** (carrier producer at the five emission sites; static LIFO emission frozen; Reject on double/moved-drop + missing-drop, UAD excluded; `Drop` = deallocation event without destructor-effect model; DBLFREE ordering) — approved as delivered, under G1/G2.
- **No closure-blocking issue remains** for the contract phase.

## Official state

| Obligation | Status |
|---|---|
| OGA-UAM | CLOSED / VERIFIED 🔒 |
| OGA-MOVE | CLOSED / VERIFIED 🔒 |
| OGA-BORROW | CLOSED / VERIFIED 🔒 |
| OGA-NLL-R1 | CLOSED / VERIFIED 🔒 |
| OGA-DROP-R0 | CLOSED / VERIFIED 🔒 |
| OGA-DBLFREE-R0 | CLOSED / VERIFIED 🔒 |
| **OGA-DROP-I (contract)** | **CONTRACT APPROVED 🔒** |
| **OAD-D-1..7** | **APPROVED 🔒** |
| OGA-DROP-I implementation | LOCKED 🔒 |
| DBLFREE implementation | LOCKED 🔒 |
| Source tree | UNCHANGED |

## Operational consequence (binding)

**This approval is contract-phase only.** There is currently:

- No implementation WP for OGA-DROP-I
- No `evaluate_drop` / `DropOutcome` / detector code
- No modification to `type_properties.rs` (G1: no general redesign — the presence-aware probe is introduced at implementation time, DROP-obligation-scoped)
- No `drop_records` / carrier / emitter change (no write-side change of any kind)
- No DBLFREE opening of any kind (G2)
- No restamp of NLL §15 without explicit authorization (documentation-only standing, unchanged)
- No commit; working-tree source unchanged

A future OGA-DROP-I **implementation** may open only via an **independent Implementation WP** built on this contract, running: `Implementation → Evidence Report → Closure Review → CLOSED / VERIFIED → STOP`, with a dedicated non-fenced-oracle test/regression strategy, and a **separate explicit Lead approval** before any window opens.

**RECORDED.** OGA-DROP-I Contract WP = APPROVED 🔒 with guardrails G1 and G2 fixed in this decision. No implementation window is open. 🔴🔒

**STOP** — record complete.