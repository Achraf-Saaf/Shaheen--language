# Architecture Cause Taxonomy

This document defines the standardized taxonomy for architectural causes of compiler issues. Architecture Causes (AC) represent the highest level of causality, indicating fundamental design or structural issues that lead to Root Causes (RC), Failure Patterns (FP), and ultimately Internal Compiler Errors (ICE).

## Multi-Layer Causality Model

```
Architecture Cause (AC)
        ↓
Invariant (INV)
        ↓
Root Cause (RC)
        ↓
Failure Pattern (FP)
        ↓
ICE
```

**Example:**
```
AC-001: Duplicate Source of Truth
        ↓
INV-S1: TypeMap must be complete
        ↓
RC-003: Check-Then-Act Anti-pattern
        ↓
FP-001: Check-Then-Act
        ↓
ICE-001: Struct type resolution panic
```

**Rationale:** Invariant represents what was broken (the law), while Failure Pattern represents how it failed (the mechanism). This aligns with engineering thinking: identify the violated invariant first, then understand the pattern that caused the violation.

## Architecture Cause Codes

### AC-001: Duplicate Source of Truth
**Description:** Multiple independent components maintain the same information without a single authoritative source, leading to inconsistency when one is updated without the others.

**Symptoms:**
- Type information stored in both AST and separate type map
- Symbol table duplicated across multiple modules
- Configuration stored in multiple locations
- State synchronization issues between components

**Leads to:**
- RC-001: Duplicate Source of Truth
- RC-002: Broken Invariant
- RC-007: Pipeline Divergence

**Examples:**
- Struct definitions in AST + TypeMap
- Function signatures in multiple symbol tables
- Import state duplicated across modules

**Prevention:** Single Source of Truth principle, centralized data structures, state synchronization protocols

---

### AC-002: State Ownership Undefined
**Description:** Ownership of compiler state is unclear or shared across components without clear responsibility boundaries, leading to race conditions, state corruption, or inconsistent updates.

**Symptoms:**
- Global mutable state accessed from multiple components
- Unclear who owns specific data structures
- Shared state without synchronization
- State modified in unexpected places

**Leads to:**
- RC-002: Broken Invariant
- RC-008: Invalid Assumption
- RC-010: Concurrency Bug

**Examples:**
- Global symbol table modified by multiple phases
- Type cache shared without ownership rules
- Scope stack accessed from multiple analyzers

**Prevention:** Clear ownership boundaries, encapsulation, state ownership protocols, immutable data structures where possible

---

### AC-003: Pipeline Coupling
**Description:** Compiler stages are tightly coupled, making it difficult to modify one stage without affecting others, leading to fragile design and hidden dependencies.

**Symptoms:**
- Stage A directly accesses Stage B's internal state
- Circular dependencies between stages
- Stage order assumptions hard-coded
- Difficult to add/remove stages

**Leads to:**
- RC-007: Pipeline Divergence
- RC-002: Broken Invariant
- RC-006: Incomplete Normalization

**Examples:**
- Semantic analysis directly accessing parser state
- MIR generation depending on specific AST structure
- LLVM backend assuming MIR layout

**Prevention:** Stage contracts, clear interfaces, data flow architecture, decoupled stages

---

### AC-004: Hidden Global State
**Description:** Global state exists but is not explicitly tracked or documented, leading to unexpected behavior and difficult debugging.

**Symptoms:**
- Implicit global variables
- Static mutable state
- Hidden configuration
- Undocumented side effects

**Leads to:**
- RC-002: Broken Invariant
- RC-008: Invalid Assumption
- RC-010: Concurrency Bug

**Examples:**
- Global compilation context
- Static error collection
- Hidden configuration flags
- Implicit current scope

**Prevention:** Explicit state passing, dependency injection, no hidden globals, documented side effects

---

### AC-005: Invalid Responsibility Split
**Description:** Responsibilities are split incorrectly across components, leading to duplication, missing functionality, or unclear accountability.

**Symptoms:**
- Same responsibility in multiple components
- No clear owner for critical functionality
- Responsibility gaps
- Overlapping responsibilities

**Leads to:**
- RC-001: Duplicate Source of Truth
- RC-006: Incomplete Normalization
- RC-008: Invalid Assumption

**Examples:**
- Type resolution split between parser and semantic
- Error handling scattered across components
- Name resolution in multiple places

**Prevention:** Clear responsibility assignment, single responsibility principle, component ownership

---

### AC-006: Incomplete Abstraction
**Description:** Abstractions are leaky or incomplete, requiring clients to know implementation details, leading to fragility and maintenance issues.

**Symptoms:**
- Leaky abstractions
- Implementation details exposed
- Clients must know internal structure
- Abstraction violations

**Leads to:**
- RC-008: Invalid Assumption
- RC-006: Incomplete Normalization
- RC-003: Check-Then-Act

**Examples:**
- Arena indices exposed to clients
- Internal node structure assumptions
- Type representation details leaked

**Prevention:** Complete abstractions, encapsulation, well-defined interfaces

---

### AC-007: Missing Validation Layer
**Description:** No systematic validation of invariants or constraints at component boundaries, allowing invalid state to propagate.

**Symptoms:**
- No invariant checking at stage boundaries
- Invalid state passes between components
- Missing validation for critical operations
- No assertion of preconditions/postconditions

**Leads to:**
- RC-002: Broken Invariant
- RC-008: Invalid Assumption
- RC-009: Memory Corruption

**Examples:**
- No validation of AST before semantic analysis
- No MIR invariant checking before LLVM
- Missing type consistency checks

**Prevention:** Invariant validation at boundaries, precondition/postcondition checking, validation layers

---

### AC-008: Inadequate Error Propagation
**Description:** Errors are not properly propagated or handled through the pipeline, leading to lost context, incorrect error messages, or silent failures.

**Symptoms:**
- Errors swallowed or ignored
- Lost error context
- Incorrect error messages
- Silent failures

**Leads to:**
- RC-002: Broken Invariant
- RC-008: Invalid Assumption
- Wrong diagnostics

**Examples:**
- unwrap() instead of proper error handling
- Errors converted to panics
- Lost span information
- Generic error messages

**Prevention:** Structured error types, error propagation protocols, context preservation

---

## Architecture Cause Dashboard

| Architecture Cause | Count | Percentage | Leads to | Priority |
|---------------------|-------|------------|----------|----------|
| AC-001: Duplicate Source of Truth | 5 | 11% | RC-001, RC-002, RC-007 | 🟡 High |
| AC-002: State Ownership Undefined | 8 | 17% | RC-002, RC-008, RC-010 | 🔴 Critical |
| AC-003: Pipeline Coupling | 7 | 15% | RC-007, RC-002, RC-006 | 🔴 Critical |
| AC-004: Hidden Global State | 4 | 9% | RC-002, RC-008, RC-010 | 🟡 High |
| AC-005: Invalid Responsibility Split | 6 | 13% | RC-001, RC-006, RC-008 | 🟡 High |
| AC-006: Incomplete Abstraction | 3 | 6% | RC-008, RC-006, RC-003 | 🟢 Medium |
| AC-007: Missing Validation Layer | 9 | 19% | RC-002, RC-008, RC-009 | 🔴 Critical |
| AC-008: Inadequate Error Propagation | 4 | 9% | RC-002, RC-008 | 🟡 High |

**Total:** 46 architecture cause assignments (some ICEs have multiple AC codes)

## Causality Chain Examples

### Example 1: ICE-001 (Struct Type Resolution)
```
AC-001: Duplicate Source of Truth (TypeMap + AST)
        ↓
INV-S1: TypeMap must be complete
        ↓
RC-003: Check-Then-Act Anti-pattern
        ↓
FP-001: Check-Then-Act
        ↓
ICE-001: Struct type resolution panic
```

### Example 2: ICE-019 (Scope Stack Panic)
```
AC-002: State Ownership Undefined (Global scope stack)
        ↓
INV-S2: Scope stack must be consistent
        ↓
RC-008: Invalid Assumption (Scope always exists)
        ↓
FP-002: Lookup Assumption
        ↓
ICE-019: Scope stack unwrap panic
```

### Example 3: ICE-031 (MIR Invariant Violation)
```
AC-003: Pipeline Coupling (MIR depends on AST structure)
        ↓
INV-M1: Every Place references valid Local
        ↓
RC-007: Pipeline Divergence
        ↓
FP-003: State Inconsistency
        ↓
ICE-031: MIR invariant violation
```

## Architecture Cause Assignment Process

When analyzing an ICE:

1. **Identify the pattern** - Which FP code describes the failure?
2. **Trace the root cause** - Which RC code caused the pattern?
3. **Identify the architectural issue** - Which AC code enabled the root cause?
4. **Check for systemic issues** - Are there other ICEs with the same AC code?
5. **Propose architectural fix** - Can we fix the architecture to prevent this AC code entirely?

## Systemic Architectural Fixes

### Priority 1: AC-007 (Missing Validation Layer) - 9 ICEs (19%)
**Strategy:** Add invariant validation at all stage boundaries
**Impact:** Prevents 19% of ICEs through systematic validation
**Timeline:** Sprint 1

### Priority 2: AC-002 (State Ownership Undefined) - 8 ICEs (17%)
**Strategy:** Define clear ownership boundaries for all compiler state
**Impact:** Prevents 17% of ICEs through ownership clarity
**Timeline:** Sprint 2

### Priority 3: AC-003 (Pipeline Coupling) - 7 ICEs (15%)
**Strategy:** Strengthen stage contracts, decouple stages
**Impact:** Prevents 15% of ICEs through architectural decoupling
**Timeline:** Sprint 2

## Architecture-Driven Prevention

### AC-001 Prevention: Single Source of Truth
```rust
// Instead of duplicate type storage
struct TypeMap {
    types: HashMap<TypeId, Type>,
}

// Single authoritative source
type TypeMap = HashMap<TypeId, Type>;
```

### AC-002 Prevention: State Ownership
```rust
// Clear ownership with encapsulation
struct SemanticAnalyzer {
    state: SemanticState, // Owned exclusively
}

// No shared global state
```

### AC-003 Prevention: Stage Contracts
```rust
// Clear interface between stages
trait Stage<Input, Output> {
    fn process(&mut self, input: Input) -> Result<Output, StageError>;
}
```

## Version History

- v1.0 (2026-07-19): Initial architecture cause taxonomy with 8 codes
