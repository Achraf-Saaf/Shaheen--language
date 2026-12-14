# Failure Patterns

This document defines the standardized failure patterns for Internal Compiler Errors (ICEs). Failure patterns enable systematic identification of recurring issues and batch fixes.

## Failure Pattern Classification

### FP-001: Check-Then-Act
**Description:** Code checks a condition then acts on the assumption it remains true, without atomicity guarantees.

**Symptoms:**
- `if map.contains_key(k) { map.get(k).unwrap() }`
- `if vec.len() > 0 { vec.get(0).unwrap() }`
- `if option.is_some() { option.unwrap() }`

**Root Cause:** RC-003 (Check-Then-Act Anti-pattern)

**Prevention:** Use `if let`, `match`, or atomic operations

**ICE Count:** 18 (highest priority pattern)

---

### FP-002: Lookup Assumption
**Description:** Code assumes a lookup will succeed without proper error handling or validation.

**Symptoms:**
- Direct `unwrap()` on HashMap/Vec access
- No validation of lookup success
- Assumption that key/index exists

**Root Cause:** RC-008 (Invalid Assumption)

**Prevention:** Validate lookups, handle Option/Result properly

**ICE Count:** 8

---

### FP-003: State Inconsistency
**Description:** Internal compiler state is inconsistent across different components or stages.

**Symptoms:**
- TypeMap doesn't match AST
- Symbol table out of sync
- Stage contract violations

**Root Cause:** RC-002 (Broken Invariant), RC-007 (Pipeline Divergence)

**Prevention:** Invariant validation, state consistency checks

**ICE Count:** 12

---

### FP-004: Ownership Escape
**Description:** Owned data escapes its scope or is incorrectly transferred.

**Symptoms:**
- Use after move
- Missing clone
- Reference to stack data returned

**Root Cause:** RC-005 (Ownership Escape)

**Prevention:** Ownership analysis, move semantics validation

**ICE Count:** 3

---

### FP-005: Null State
**Description:** Code assumes non-null state without validation, leading to null/None dereferences.

**Symptoms:**
- `unwrap()` on Option without checking
- Assumption that value is Some
- No default values for missing data

**Root Cause:** RC-008 (Invalid Assumption)

**Prevention:** Validate Option/Result, provide defaults

**ICE Count:** 5

---

### FP-006: Duplicate Source of Truth
**Description:** Multiple independent sources maintain the same information.

**Symptoms:**
- Type info in AST and separate map
- Symbol table duplicated
- Configuration in multiple locations

**Root Cause:** RC-001 (Duplicate Source of Truth)

**Prevention:** Single Source of Truth principle

**ICE Count:** 5

---

### FP-007: Invalid Normalization
**Description:** AST or IR is not fully normalized before processing.

**Symptoms:**
- Sugar syntax not desugared
- Equivalent expressions not canonicalized
- Implicit conversions not explicit

**Root Cause:** RC-006 (Incomplete Normalization)

**Prevention:** Complete normalization pipeline

**ICE Count:** 2

---

### FP-008: Incomplete Lowering
**Description:** High-level constructs are not fully lowered to target representation.

**Symptoms:**
- High-level constructs in LLVM IR
- Missing lowering steps
- Incomplete translation

**Root Cause:** RC-006 (Incomplete Normalization)

**Prevention:** Complete lowering pipeline

**ICE Count:** 1

---

## Failure Pattern Dashboard

| Pattern | Count | Percentage | Root Cause | Priority |
|---------|-------|------------|------------|----------|
| FP-001: Check-Then-Act | 18 | 39% | RC-003 | 🔴 Critical |
| FP-003: State Inconsistency | 12 | 26% | RC-002, RC-007 | 🔴 Critical |
| FP-002: Lookup Assumption | 8 | 17% | RC-008 | 🟡 High |
| FP-005: Null State | 5 | 11% | RC-008 | 🟡 High |
| FP-006: Duplicate Source of Truth | 5 | 11% | RC-001 | 🟡 High |
| FP-004: Ownership Escape | 3 | 7% | RC-005 | 🟢 Medium |
| FP-007: Invalid Normalization | 2 | 4% | RC-006 | 🟢 Medium |
| FP-008: Incomplete Lowering | 1 | 2% | RC-006 | 🟢 Low |

**Total:** 54 pattern assignments (some ICEs have multiple patterns)

## Batch Fix Strategy

### Priority 1: Check-Then-Act (18 ICEs)
**Strategy:** Implement Clippy rule to detect check-then-unwrap pattern
**Impact:** Eliminates 39% of ICEs in single systematic fix
**Timeline:** Sprint 1

### Priority 2: State Inconsistency (12 ICEs)
**Strategy:** Add invariant validation at stage boundaries
**Impact:** Eliminates 26% of ICEs
**Timeline:** Sprint 2

### Priority 3: Lookup Assumption + Null State (13 ICEs)
**Strategy:** Implement lookup validation API
**Impact:** Eliminates 28% of ICEs
**Timeline:** Sprint 2

## Pattern Assignment Process

When analyzing an ICE:

1. **Identify the pattern** - Which FP code best describes the failure?
2. **Link to root cause** - Which RC code causes this pattern?
3. **Check for similar ICEs** - Are there other ICEs with the same pattern?
4. **Propose batch fix** - Can we fix this pattern systematically?

## Pattern-Based Prevention

### FP-001 Prevention: Clippy Rule
```rust
// Clippy rule to detect check-then-unwrap
if map.contains_key(&key) {
    let value = map.get(&key).unwrap(); // WARN: Use if let instead
}

// Suggested fix
if let Some(value) = map.get(&key) {
    // use value
}
```

### FP-002 Prevention: Lookup Validation API
```rust
// Internal API for safe lookups
trait SafeLookup<K, V> {
    fn lookup_required(&self, key: &K) -> Result<&V, LookupError>;
    fn lookup_optional(&self, key: &K) -> Option<&V>;
}
```

### FP-003 Prevention: Invariant Validation
```rust
// Invariant validation at stage boundaries
fn validate_semantic_invariants(ast: &Arena) -> Result<(), InvariantError> {
    // INV-S1: Every expression has exactly one type
    for node in ast.iter() {
        if node.is_expression() && !node.has_type() {
            return Err(InvariantError::INV_S1_VIOLATION);
        }
    }
    Ok(())
}
```

## Version History

- v1.0 (2026-07-19): Initial failure pattern classification with 8 patterns
