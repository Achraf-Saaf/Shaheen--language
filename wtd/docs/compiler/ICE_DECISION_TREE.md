# ICE Decision Tree

This document defines the decision tree for classifying unwrap() calls and determining whether they represent User Errors (Diagnostics) or Compiler Bugs (Invariant violations).

## Decision Tree

```
unwrap() / expect() / panic()
        ↓
Is this in Production Compilation Path?
        ↓
        No → Acceptable (tests, build scripts, benchmarks)
        ↓
        Yes
        ↓
Can User Reach This Code?
        ↓
        No → Developer Assertion (P4 - Acceptable)
        ↓
        Yes
        ↓
Can Valid User Program Trigger This?
        ↓
        Yes → Compiler Bug (P0/P1 - Must Fix Design)
        ↓
        No → Diagnostic (Should be proper error message)
```

## Production Compilation Path

**Included:**
- Lexer
- Parser
- Semantic Analysis
- MIR Generation
- LLVM Backend
- Runtime (if applicable)

**Excluded:**
- Unit tests
- Integration tests
- Build scripts
- Benchmarks
- Development tools
- Documentation generation

## Classification Examples

### Example 1: User Error (Should be Diagnostic)

**Code:**
```rust
let value = map.get(&key).unwrap();
```

**Analysis:**
- User can reach: Yes
- Valid program can trigger: Yes (user provides non-existent key)
- **Classification:** Should be Diagnostic (SHA-S001: Undefined variable)
- **Fix:** Replace with proper error handling and user-facing error message

### Example 2: Compiler Bug (Invariant Violation)

**Code:**
```rust
if map.contains_key(&key) {
    let value = map.get(&key).unwrap();  // INV-S1 violation
}
```

**Analysis:**
- User can reach: Yes
- Valid program can trigger: No (key should exist if contains_key returned true)
- **Classification:** Compiler Bug (State Inconsistency / Broken Invariant)
- **Fix:** Redesign to eliminate check-then-act pattern, or add proper invariant validation

### Example 3: Developer Assertion (Acceptable)

**Code:**
```rust
let config = load_config().expect("Config file must exist");
```

**Analysis:**
- User can reach: No (build-time or initialization)
- **Classification:** Developer Assertion (P4)
- **Fix:** None required (acceptable in non-production code)

## Precise Terminology

**Avoid:**
- "Race condition" (has specific meaning in concurrent programming)
- "Bug" (too generic)
- "Error" (ambiguous)

**Use:**
- "State Inconsistency" - Internal state doesn't match expected state
- "Broken Invariant" - INV-XXX violation
- "Lookup Assumption" - Assumed key exists without verification
- "Check-Then-Act Anti-pattern" - Unsafe pattern of check then unwrap
- "User Error" - User's mistake (should produce Diagnostic)
- "Compiler Bug" - Compiler's mistake (should be fixed)
- "Developer Assertion" - Internal assumption (acceptable in non-user code)

## ICE Classification Matrix

| User Reachable | Valid Program Trigger | Classification | Severity | Action |
|----------------|----------------------|----------------|----------|--------|
| No | N/A | Developer Assertion | P4 | Acceptable |
| Yes | Yes | Compiler Bug | P0/P1 | Fix Design |
| Yes | No | Diagnostic | P2/P3 | Add Error Message |

## Work Unit: ICE

**Incorrect Work Unit:**
- File: semantic.rs
- Line: 1983
- Action: Remove unwrap()

**Correct Work Unit:**
- ICE: ICE-001
- Title: Struct Type Resolution State Inconsistency
- Status: Open
- Severity: P0 (Reachable)
- Category: A (UserReachable)
- Layer: Semantic
- Root Cause: Check-Then-Act Anti-pattern
- Invariant: INV-S1 (Every expression has exactly one type)
- Decision Tree Result: Compiler Bug (requires design fix)
- Regression Test: ICE001_struct_resolution.sha
- Certification: Pending

## ICE Process Flow

```
ICE Registry
        ↓
Select ICE
        ↓
Trace Program Journey (Lexer→Parser→Semantic→MIR→LLVM)
        ↓
Apply Decision Tree
        ↓
Root Cause Analysis (with RC-XXX code)
        ↓
Failure Pattern Classification (FP-XXX)
        ↓
Proof (Hypothesis → Evidence)
        ↓
Design Decision (Single accepted fix with rejected alternatives)
        ↓
Regression Test
        ↓
Implementation
        ↓
Certification
        ↓
Preventive Action (Clippy Rule, Guideline, API, Helper)
        ↓
Close ICE
```

## ICE Closure Rules

Every ICE closure must satisfy:
- **ICE Count:** -1 (one ICE removed)
- **Regression:** +1 (one regression test added)
- **Invariant:** +0 or +1 (invariant maintained or strengthened)
- **Specification:** Unchanged (no spec changes)
- **Certification:** Not decreased (certification level maintained)
- **Confidence:** Not decreased (Confidence Index maintained or increased)

**Failure Conditions:**
- ICE count increases → Closure rejected
- Certification decreases → Closure rejected
- Confidence decreases → Closure rejected
- No regression test → Closure rejected
- No preventive action → Closure rejected

## Sprint Planning

**Sprint 1: Reachable P0 ICE**
- Goal: 0 Reachable P0 ICE
- For each ICE:
  - Apply Decision Tree
  - Document Root Cause
  - Identify Invariant Violation
  - Design Fix (not just unwrap removal)
  - Add Regression Test
  - Certification
  - Update Reliability Budget

**Sprint 2: Reachable P1 ICE**
- Goal: 0 Reachable P1 ICE
- Review all expect() in Production Path
- Same process as Sprint 1

**Sprint 3: High-Priority Internal ICE**
- Goal: Reduce Internal ICE count
- Focus on high-severity internal bugs
- Same process as Sprint 1

## Reliability Budget Tracking

**Weekly Metrics:**
- Compiler Crash: 0 (budget)
- Wrong LLVM: 0 (budget)
- Wrong Diagnostic: 0 (budget)
- Regression: 0 (budget)
- ICE: 46 → target 0
- Reachable ICE: 11 → target 0
- P0 ICE: 8 → target 0

**KPI:** Compiler Bug Eliminated (not just unwrap removed)

## Version History

- v1.0 (2026-07-19): Initial decision tree and methodology
