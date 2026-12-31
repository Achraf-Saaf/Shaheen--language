# OWNERSHIP SOUNDNESS CORRECTION FORENSICS R0

**Status:** AUTHORIZED — READ-ONLY / REPRODUCTION / FORENSICS  
**Date:** 2026-09-22  
**Mode:** No implementation. No source edits. No tests added. No commit.  
**Blocking:** OGA-NLL-R0 implementation is BLOCKED until this forensic package is reviewed.

---

## 1. Executive Findings

| Finding | Classification | Production Reachable | Impact |
|---------|---------------|---------------------|--------|
| **C1** — Borrow not read in UAM | **CONFIRMED BUG** | ✅ Yes | Unsound UAM: `&moved_var` uncaught |
| **C2** — Field borrow → `Constant(0)` | **CONFIRMED BUG** | ✅ Yes | Codegen + ownership broken for `&s.field` |
| **C3** — Field move → `Operand::Copy` | **CONFIRMED BUG** | ✅ Yes | Partial moves invisible, ownership lost |
| **C4** — Unregistered type → silent Copy | **CONFIRMED BUG** | ✅ Yes | Tri-state contract bypassed at producer |
| **H3** — Field read destroys provenance | **CONFIRMED DESIGN LIMITATION** | ✅ Yes | Parent-child Place identity severed |
| **M1** — Call reinit not tracked | **CONFIRMED BUG** | ✅ Yes | False positive UAM after `x = foo()` |

All 6 findings are CONFIRMED and production-reachable. None are false positives, none are outdated. C2, C3, H3 share a single root cause in `arena_to_mir.rs`.

### Root-Cause Graph

Three independent root causes produce all 6 findings:

```
Root Cause A: arena_to_mir.rs only handles Node::Identifier for ownership ops
  ├── C2: ReferenceExpression non-Identifier → Constant(0)
  ├── C3: lower_transfer_operand non-Identifier → stays Copy
  └── H3: FieldAccess lowering → fresh local, no projection

Root Cause B: Producers bypass tri-state via is_type_registered() guard
  ├── C4a: semantic_arena — no MoveFact for unregistered type
  └── C4b: arena_to_mir — no Operand::Move for unregistered type

Root Cause C: Incomplete read/reinit coverage in UAM scanner
  ├── C1: rvalue_read_locals — Rvalue::Borrow => {} (empty)
  └── M1: scan_use_after_move — only Instruction::Assign reinit
```

---

## 2. C1 Analysis — Borrow-as-Read in UAM

### Identity Chain

```
Source:      let y = x; let z = &x;
AST:         ReferenceExpression { target: Identifier("x") }
SemanticArena: BorrowFact created ✅
ArenaToMir:  Rvalue::Borrow(ty, kind, Place{x}) emitted ✅
MIR:         Assign(_z, Rvalue::Borrow(_, _, Place{x}))
Gate UAM:    rvalue_read_locals(Rvalue::Borrow(..)) → {} ← ❌ EMPTY
Result:      UAM scanner never sees the read of x
Verdict:     NOT CAUGHT
```

### Exact Source Evidence

**File:** [ownership_gate.rs:426-457](file:///a:/wtd/wtd/src/ownership_gate.rs#L426-L457)

```rust
fn rvalue_read_locals(rv: &Rvalue) -> Vec<LocalId> {
    let mut out = Vec::new();
    match rv {
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
            if let Some(l) = operand_root_local(op) { out.push(l); }
        }
        // ... other arms extract locals ...
        Rvalue::Borrow(..) => {}   // ← LINE 454: RETURNS EMPTY
    }
    out
}
```

**Call chain:** `scan_use_after_move` (L551) → `instruction_read_locals` (L481) → `rvalue_read_locals` (L426) → for `Rvalue::Borrow`, returns empty → borrow of moved local is invisible.

### Semantic Analysis

`Rvalue::Borrow(_, _, place)` is a **read** of `place`. Taking a reference requires the value to exist. If the value has been moved, `&x` is use-after-move by definition.

**Whole-place borrow** (`&x`): `place.local()` IS the moved local → MUST be caught.
**Projection borrow** (`&x.field`): `place.local()` is still `x` → UAM should detect root read.

### Classification: **CONFIRMED BUG**

**UAM REOPEN REQUIRED** — C1 directly compromises the definition of "use" in use-after-move.

---

## 3. C2 Analysis — Field/Index Borrow Lowering to `Constant(0)`

### Identity Chain

```
Source:      let r = &s.field;
AST:         ReferenceExpression { target: FieldAccess { object: "s", field: "field" } }
SemanticArena: BorrowFact created for node ✅
ArenaToMir:  match arena.get(*target) {
                 Identifier => { proper Rvalue::Borrow }
                 _ => Constant(0)              ← ❌ HITS FALLBACK
             }
MIR:         Assign(_r, Use(_, Constant(0)))
             No Rvalue::Borrow, No BorrowData, No FactId
Gate:        Never sees borrow event
Result:      SILENT LOSS
```

### Exact Source Evidence

**File:** [arena_to_mir.rs:2680-2722](file:///a:/wtd/wtd/src/arena_to_mir.rs#L2680-L2722)

```rust
Node::ReferenceExpression { target, mutable, .. } => {
    match arena.get(*target) {
        Node::Identifier { name, .. } => {
            // ✅ Lines 2683-2715: proper Rvalue::Borrow + BorrowData + FactId
        }
        _ => (Operand::Constant(self.number_type(), Constant::Int(0)), block),
        //   LINE 2720: &s.field → integer literal 0
    }
}
```

### Cases Affected

| Pattern | Target AST | Result |
|---------|-----------|--------|
| `&x` | `Identifier` | ✅ Correct |
| `&s.field` | `FieldAccess` | ❌ `Constant(0)` |
| `&arr[i]` | `IndexExpression` | ❌ `Constant(0)` |
| `&(*ptr)` | `DereferenceExpression` | ❌ `Constant(0)` |
| `&mut s.field` | `FieldAccess` | ❌ `Constant(0)` |

**Dual impact:** Ownership (Gate never sees event) + Codegen (reference is integer 0).

### Classification: **CONFIRMED BUG**

---

## 4. C3 Analysis — Field Move Lowered as Copy

### Identity Chain

```
Source:      let x = s.field;     (field is non-Copy)
AST:         LetStatement { value: FieldAccess { object: "s", field: "field" } }
SemanticArena: maybe_record_move_fact called
               → L3375: Identifier guard fails (it's FieldAccess)
               → returns WITHOUT MoveFact ❌
ArenaToMir:  lower_transfer_operand with value = FieldAccess node
               → L3653: match (&op, arena.get(value))
               → (Copy(..), FieldAccess) ≠ (Copy(..), Identifier)
               → falls to _ => None (L3671)
               → stays Operand::Copy ❌
MIR:         Operand::Copy — no Move, no MirMoveRecord
Gate:        Never sees move event
Result:      SILENT LOSS — partial move not tracked
```

### Exact Source Evidence

**Fact creation guard** — [semantic_arena.rs:3375-3376](file:///a:/wtd/wtd/src/semantic_arena.rs#L3375-L3376):
```rust
let Node::Identifier { name, span, .. } = arena.get(source) else {
    return; // only direct identifier reads are transfer candidates
};
```

**Operand flip guard** — [arena_to_mir.rs:3653-3671](file:///a:/wtd/wtd/src/arena_to_mir.rs#L3653-L3671):
```rust
let note = match (&op, arena.get(value)) {
    (Operand::Copy(ty, place), Node::Identifier { .. }) => { /* proper Move */ }
    _ => None,  // ← FieldAccess falls here
};
```

### Partial-Move Impact

Without field-level `Operand::Move`:
- Parent struct `s` appears fully initialized after `let x = s.field`
- `s` as whole value appears accessible (incorrect — partially moved)
- Future use of `s` is NOT caught

### Classification: **CONFIRMED BUG** — shares Root Cause A with C2 and H3.

---

## 5. C4 Analysis — Unregistered Type → Silent Copy

### Identity Chain

```
Source:      let y = x;     (x has unregistered type)
SemanticArena: maybe_record_move_fact
               → L3381: !is_type_registered(tid) → true
               → RETURNS without MoveFact ❌
ArenaToMir:  lower_transfer_operand
               → L3657-3659: iter().any(|(id,_)| id == tid.0) → false
               → candidate = false → stays Copy ❌
Gate:        Gate's Unresolved handling (L922-926) is CORRECT but NEVER EXERCISED
Result:      SILENT COPY — tri-state bypassed at producer level
```

### The Architecture Error

| Layer | Tri-state | Status |
|-------|-----------|--------|
| `TypePropertyMap.classify()` | Returns `Unresolved` | ✅ Correct |
| `TypePropertyMap.get()` | Returns `unresolved()` (is_copy=false) | ✅ Correct |
| Gate OGA-MOVE detector | Handles `Unresolved` → evidence gap | ✅ Correct |
| **`maybe_record_move_fact`** | `is_type_registered()` returns early | ❌ **Bypasses** |
| **`lower_transfer_operand`** | `iter().any()` presence check → Copy | ❌ **Bypasses** |

The Gate's Unresolved handling is correct. **Producers never send Unresolved evidence to the Gate.** The gate cannot detect what it never receives.

### Is This a Regression?

**Partially.** The `TypePropertyMap` tri-state design was explicitly added to prevent this. The design is correct. But both consumers use a presence-check guard that returns early BEFORE the tri-state can take effect.

The comment at L3355 (*"unregistered TypeId is a presence gap — the carrier must NOT assume Move"*) reveals the intent: absence = no Move. The unintended consequence: absence = no fact = defaults to Copy in MIR.

**Correct behavior should be:**
```
Unregistered type → create evidence-gap marker → Gate → classify() → Unresolved → Unavailable
```
**Actual behavior:**
```
Unregistered type → no fact, no carrier → Gate never sees event → silent Copy
```

### Classification: **CONFIRMED BUG**

---

## 6. H3 Analysis — Field-Read Provenance Destruction

### Identity Chain

```
Source:      let x = s.field;
ArenaToMir:  lower_expression → FieldAccess handler
             → L2855: fresh_local_typed → new LocalId
             → L2860: dest = Place::Local { local: NEW, projection: vec![] }
             → L2876: returns Operand::Copy(ty, dest)
MIR:         _tmp = FieldAccess(s, "field")   // _tmp has NO projection
             use(_tmp)                         // downstream sees _tmp, not s.field
Gate/NLL:    _tmp appears as independent local, NOT s.field
```

### Source Evidence — [arena_to_mir.rs:2855-2876](file:///a:/wtd/wtd/src/arena_to_mir.rs#L2855-L2876):
```rust
let local_id = self.fresh_local_typed(mir, ty);
let dest = Place::Local { local: local_id, projection: vec![] };  // EMPTY projection
// ...
(Operand::Copy(result_ty, dest), blk)
```

MIR's `Place` struct supports `Vec<Projection>` — the model is adequate. The lowering just doesn't use it for reads.

### Why This Blocks NLL

NLL needs overlapping-place analysis: `&mut s.a` and `&s.b` are disjoint (safe). If field reads create fresh locals, NLL cannot determine place relationships.

### Relationship to C2/C3

H3 is the **root cause** of C3. Because FieldAccess creates a fresh local, `lower_transfer_operand` sees `Node::FieldAccess` (not `Node::Identifier`), triggering the fallback.

### Classification: **CONFIRMED DESIGN LIMITATION**

---

## 7. M1 Analysis — Call Terminator Reinitialization

### Identity Chain

```
Source:      let y = x; x = foo(); use(x);
MIR:         block0: _y = Move(_x)
             block0: Terminator::Call { dest: Some((Place{_x}, block1)) }
             block1: use(Copy(_x))
Gate UAM:    scan_use_after_move at Move(_x)
             → L572: only Instruction::Assign checked for reinit
             → Call destination NOT checked → reinit stays false
             → enters block1 → sees use(_x) → REPORTS UAM ← FALSE POSITIVE
```

### Source Evidence — [ownership_gate.rs:572-576](file:///a:/wtd/wtd/src/ownership_gate.rs#L572-L576):
```rust
if let Instruction::Assign(dest, _) = instr {
    if dest.is_simple() && dest.local() == moved_local {
        reinit = true;
    }
}
// Terminator::Call { destination: Some((Place, BlockId)) } NOT checked
```

`Terminator::Call.destination` ([mir.rs:396](file:///a:/wtd/wtd/src/mir.rs#L396)) writes return value to a Place — semantically equivalent to Assign.

### Classification: **CONFIRMED BUG**

---

## 8. Impact on Closed Detectors

### OGA-UAM: REOPEN REQUIRED

C1 directly invalidates the completeness of "use" detection. M1 causes false positives. Both are within the original UAM scope.

### OGA-MOVE: DO NOT REOPEN

C3+C4 are outside the original contract scope (whole-variable transfers). Closure remains historically valid. Issue **scope extension amendment** after P0-C and P1-A are resolved.

### OGA-BORROW: DO NOT REOPEN

D-1 decision already classified field borrows as evidence gap. C2 confirms the gap is worse than expected, but the closure correctly classified it as out-of-scope.

---

## 9. Required Corrections (Pre-NLL)

| Priority | Fix | Root Cause | Lines | Risk |
|----------|-----|------------|-------|------|
| **P0-A** | C1: `Rvalue::Borrow(_, _, p) => out.push(p.local())` | C | ~5 | Low |
| **P0-B** | M1: Check `Terminator::Call.destination` for reinit | C | ~10 | Low |
| **P0-C** | C4: Use `classify()` in producers instead of `is_type_registered()` | B | ~20 | Medium |
| **P1-A** | C2+C3+H3: Projection-aware lowering for structural patterns | A | ~150 | High |

### Ordering

```
P0-A + P0-B → UAM REOPEN + RE-CLOSE
P0-C → Tri-state producer alignment
P1-A → MIR lowering fidelity (BLOCKS NLL/DROP)
```

---

## 10. NLL Fence

OGA-NLL implementation remains **BLOCKED** until:
- P0-A, P0-B applied (UAM reopened and re-closed)
- P0-C applied (tri-state producer alignment verified)
- P1-A applied (structural access lowering verified)

No `evaluate_nll`, NLL detector, NLL carrier, region/lifetime implementation until this forensic package is reviewed and corrections are approved.

---

## 11. Explicit Non-Scope

| Item | Reason |
|------|--------|
| H1 (Unidirectional carrier) | Trusted producer boundary; no forgery path in production |
| H2 (`--force`) | By design: consequence override, not verdict override |
| NLL/DROP/DBLFREE implementation | BLOCKED |
| Source code modifications | Forensic phase only |
| Legacy `ownership.rs` / `borrow_check.rs` | Deferred |
| `ast_to_mir.rs` isolation | Confirmed not on production path |
