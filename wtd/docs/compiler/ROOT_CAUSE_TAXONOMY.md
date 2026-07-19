# Root Cause Taxonomy

This document defines the standardized taxonomy for root causes of Internal Compiler Errors (ICEs). Each root cause is assigned a fixed code (RC-XXX) to enable systematic tracking and pattern analysis.

## Root Cause Codes

### RC-001: Duplicate Source of Truth
**Description:** Multiple independent sources maintain the same information, leading to inconsistency when one is updated without the others.

**Examples:**
- Type information stored in both AST and separate type map
- Symbol table duplicated across multiple modules
- Configuration stored in multiple locations

**Prevention:** Single Source of Truth principle, centralized data structures

---

### RC-002: Broken Invariant
**Description:** A fundamental compiler invariant is violated, indicating a deeper design flaw or state corruption.

**Examples:**
- INV-S1 violated: Expression has no type after semantic analysis
- INV-M1 violated: MIR Place references non-existent Local
- INV-A1 violated: Arena index out of bounds

**Prevention:** Invariant validation, state consistency checks, defensive programming

---

### RC-003: Check-Then-Act Anti-pattern
**Description:** Code checks a condition then acts on the assumption it remains true, without atomicity guarantees.

**Examples:**
- `if map.contains_key(k) { map.get(k).unwrap() }`
- `if vec.len() > 0 { vec.get(0).unwrap() }`
- `if option.is_some() { option.unwrap() }`

**Prevention:** Use `if let`, `match`, or atomic operations; eliminate check-then-unwrap pattern

---

### RC-004: Lifetime Violation
**Description:** Borrow checker or lifetime analysis incorrectly handles reference lifetimes, leading to use-after-free or invalid borrows.

**Examples:**
- Reference used after owner is dropped
- Mutable borrow conflicts with immutable borrow
- Lifetime bounds incorrectly inferred

**Prevention:** Improved lifetime analysis, borrow checker validation, explicit lifetime annotations

---

### RC-005: Ownership Escape
**Description:** Owned data escapes its scope or is incorrectly transferred, leading to use-after-move or double-free.

**Examples:**
- Moved value used after move
- Clone omitted when required
- Reference to stack data returned

**Prevention:** Ownership analysis, move semantics validation, clone insertion

---

### RC-006: Incomplete Normalization
**Description:** AST or IR is not fully normalized before processing, leading to inconsistent handling of equivalent constructs.

**Examples:**
- Sugar syntax not desugared before type checking
- Equivalent expressions not canonicalized
- Implicit conversions not made explicit

**Prevention:** Complete normalization pipeline, canonical forms, explicit conversions

---

### RC-007: Pipeline Divergence
**Description:** Different compiler stages have inconsistent views of the same construct, leading to miscompilation.

**Examples:**
- Parser sees one structure, semantic sees another
- Type information differs between stages
- Optimization changes semantics unexpectedly

**Prevention:** Unified data structures, stage contracts, cross-stage validation

---

### RC-008: Invalid Assumption
**Description:** Code makes an invalid assumption about input, state, or environment that is not guaranteed.

**Examples:**
- Assuming HashMap key exists without verification
- Assuming vector has minimum length
- Assuming external dependency is available

**Prevention:** Defensive programming, assumption validation, error handling

---

### RC-009: Memory Corruption
**Description:** Memory is incorrectly accessed, modified, or freed, leading to undefined behavior.

**Examples:**
- Buffer overflow
- Use-after-free
- Double-free
- Invalid pointer dereference

**Prevention:** Memory safety checks, bounds checking, Rust ownership system

---

### RC-010: Concurrency Bug
**Description:** Incorrect handling of concurrent access to shared state, leading to race conditions or deadlocks.

**Examples:**
- Data race on shared mutable state
- Lock ordering deadlock
- Missing synchronization

**Prevention:** Proper synchronization, lock-free data structures, message passing

---

### RC-011: Incorrect Optimization
**Description:** Compiler optimization incorrectly transforms code, changing semantics or introducing bugs.

**Examples:**
- Loop optimization changes iteration count
- Dead code elimination removes side effects
- Constant folding overflows

**Prevention:** Optimization validation, semantics preservation checks, optimization barriers

---

### RC-012: Type System Bug
**Description:** Type checker incorrectly handles types, leading to type errors or unsoundness.

**Examples:**
- Type inference produces wrong type
- Subtyping incorrectly applied
- Generic type parameter mismatch

**Prevention:** Type system validation, soundness proofs, comprehensive type tests

---

## Root Cause Dashboard

The dashboard tracks root cause distribution to identify systemic issues:

| Root Cause | Count | Percentage | Trend |
|------------|-------|------------|-------|
| RC-003: Check-Then-Act | 18 | 39% | ↗ |
| RC-002: Broken Invariant | 12 | 26% | → |
| RC-007: Pipeline Divergence | 7 | 15% | ↘ |
| RC-001: Duplicate Source of Truth | 5 | 11% | → |
| RC-008: Invalid Assumption | 4 | 9% | ↗ |

**Total:** 46 ICEs

## Pattern Analysis

**High-Priority Patterns:**
1. **Check-Then-Act (39%)** - Indicates widespread anti-pattern usage
2. **Broken Invariant (26%)** - Indicates deeper design issues
3. **Pipeline Divergence (15%)** - Indicates stage contract violations

**Systemic Fixes:**
- RC-003: Implement Clippy rule to detect check-then-unwrap pattern
- RC-002: Add invariant validation at stage boundaries
- RC-007: Strengthen stage contracts and cross-stage validation

## Root Cause Assignment Process

When analyzing an ICE:

1. **Identify the pattern** - Which RC code best describes the root cause?
2. **Document the evidence** - Why is this classification correct?
3. **Check for patterns** - Are there similar ICEs with the same RC code?
4. **Propose systemic fix** - Can we prevent this RC code entirely?

## Version History

- v1.0 (2026-07-19): Initial root cause taxonomy with 12 codes
