# E2 References/NLL Hardening — Adversarial Contract (Team 2)

Status: **GREEN** — 21/21 probes, 1667/0 lib regression
Gate: HARNESS-INTEGRITY-1 — OwnershipPass × MIR integration coverage gap (OPEN, defer to later)

## E2 Scope

Not building Polonius. Proving Shahin's Place + Ownership + NLL model is internally consistent with no conflicting authorities.

## Full Chain Under Test

Reference creation → Borrow state → Place → NLL/lifetime reasoning → Ownership state → MIR → LLVM

## Decision Authority Map

Every probe must answer: "Who decides?"

| Layer | Authority |
|---|---|
| Borrow checker (OwnershipPass) | Can borrow? Can move? Is borrow live? |
| Semantic (SemanticArena) | Type compatibility, well-formedness |
| MIR (ArenaToMir) | Does MIR preserve the guarantee? |

Expected outcomes:
- **BLOCKED**: Borrow checker rejects → Semantic confirms → MIR doesn't emit
- **ALLOWED**: Borrow checker permits → Semantic permits → MIR preserves invariant
- **CONFLICT** (bug): Borrow checker says X, Semantic says Y → authority collision

## 8 Adversarial Categories

### C1: Shared Borrow

| # | Probe | Expected |
|---|---|---|
| c1-1 | `let s = "text"; let r = &s; use(r); use(s)` | ALLOWED (shared allows concurrent reads) |
| c1-2 | `let s = "text"; let r1 = &s; let r2 = &s; use(r1); use(r2); use(s)` | ALLOWED |
| c1-3 | `let s = "text"; let r = &s; move(s)` | BLOCKED (shared borrow active → can't move) |

### C2: Mutable Borrow

| # | Probe | Expected |
|---|---|---|
| c2-1 | `let mut s = "text"; let r = &mut s; *r = "new"` | ALLOWED |
| c2-2 | `let mut s = "text"; let r = &mut s; use(s)` | BLOCKED (use while mut borrow active) |
| c2-3 | `let mut s = "text"; let r = &mut s; s = "new"` | BLOCKED (write while mut borrow active) |

### C3: Borrow → Move

| # | Probe | Expected |
|---|---|---|
| c3-1 | `let s = "text"; let r = &s; move(s)` | BLOCKED (move during active borrow) |
| c3-2 | `let s = "text"; let r = &s; drop(r); move(s)` | ALLOWED (borrow ended before move) |
| c3-3 | `let s = "text"; let r = &s; move(r)` | BLOCKED (moving a reference = invalid) |

### C4: Mutable Aliasing

| # | Probe | Expected |
|---|---|---|
| c4-1 | `let mut s = "text"; let r1 = &mut s; let r2 = &mut s` | BLOCKED (two active mut borrows) |
| c4-2 | `let mut s = "text"; { let r1 = &mut s; } let r2 = &mut s` | ALLOWED (first borrow ended by scope) |

### C5: Shared + Mutable Conflict

| # | Probe | Expected |
|---|---|---|
| c5-1 | `let mut s = "text"; let r1 = &s; let r2 = &mut s` | BLOCKED (shared active → can't get mut) |
| c5-2 | `let mut s = "text"; let r1 = &mut s; let r2 = &s` | BLOCKED (mut active → can't get shared) |
| c5-3 | `let mut s = "text"; { let r1 = &s; } let r2 = &mut s` | ALLOWED (shared ended → mut allowed) |

### C6: Lifetime Across Branches

| # | Probe | Expected |
|---|---|---|
| c6-1 | `let mut s = "text"; if true { let r = &mut s; } use(s)` | ALLOWED (borrow scoped to branch) |
| c6-2 | `let mut s = "text"; let r = &mut s; if true { use(s) }` | BLOCKED (use during active borrow) |
| c6-3 | `let mut s = "text"; if true { let r = &s } else { let r2 = &mut s }` | ALLOWED (branches exclusive) |

### C7: Loop Lifetime

| # | Probe | Expected |
|---|---|---|
| c7-1 | `let mut s = "text"; while true { let r = &s; break }` | ALLOWED (borrow scoped inside loop) |
| c7-2 | `let mut s = "text"; let r = &mut s; while true { break }` | ALLOWED (borrow not invalidated) |
| c7-3 | `let mut s = "text"; while true { let r = &mut s; break }` | ALLOWED (borrow inside loop body, break exits) |

### C8: Partial Borrows (Struct Fields) — SKIP if struct syntax unconfirmed
| # | Probe | Expected |
|---|---|---|
| c8-1 | Struct with fields a,b; borrow field a, move field b | ALLOWED (independent places) |
| c8-2 | Struct with fields a; borrow field a, borrow field a (mut) | BLOCKED (same place, conflicting borrows) |

## Implementation Plan

1. Write `tests/sh_audit_e2_nll.rs` with all probes
2. Use full pipeline harness (Parser → Semantic → OwnershipPass → MIR)
3. Run and classify: each failure → Bug/Harness/Expected/Arch gap
4. For each ACCEPT_INVALID or REJECT_VALID: trace through decision chain
5. Document "who decides" for each probe
6. Regression gate: existing suites must stay green

## Exit Criteria

```
SH-AUDIT-E2:     all probes green (or classified as known gaps)
Regression:      1667/0 lib + existing adversarial suites green
HARNESS-INTEGRITY-1: documented but not blocking E2 closure
```
