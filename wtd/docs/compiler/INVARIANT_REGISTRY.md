# Invariant Registry

This document defines the Invariant Registry, where each compiler invariant is tracked as a living entity with full metadata, relationships, and status.

## Invariant Card Structure

Each invariant has a comprehensive card containing:

### INV-S1: Type Resolution

**Description:** Every expression must have exactly one resolved type before reaching MIR generation.

**Owner:** Semantic Team

**Layer:** Semantic Analysis

**Depends On:**
- INV-L1: Valid UTF-8 input
- INV-P1: Well-formed AST structure
- INV-P3: AST structure is well-formed

**Protects:**
- INV-M1: Every Place references an existing Local
- INV-M3: SSA form is maintained
- SPEC-003: Type System
- SPEC-009: Generic Types
- SPEC-010: Trait Bounds

**Related SPEC:**
- SPEC-003: Type System
- SPEC-009: Generic Types
- SPEC-010: Trait Bounds

**Related Tests:**
- test_type_resolution_basic
- test_type_resolution_generic
- test_type_resolution_trait_bounds
- ICE001_struct_resolution
- ICE001_enum_resolution

**Related ICE:**
- ICE-001: Struct type resolution panic
- ICE-019: Type lookup failure
- ICE-031: Generic type resolution

**Status:** Warning

**Confidence:** 76%

**Certification:** 85%

**Violations:** 3

**Last Failure:** 2026-07-18

**Affected Features:**
- Generic types
- Trait bounds
- Struct resolution

---

### INV-S2: Scope Consistency

**Description:** All variable references must be in scope at the point of use.

**Owner:** Semantic Team

**Layer:** Semantic Analysis

**Depends On:**
- INV-P1: Well-formed AST structure
- INV-P2: Parser never assumes token exists

**Protects:**
- INV-M1: Every Place references an existing Local
- SPEC-004: Variable Scoping
- SPEC-005: Closure Capture

**Related SPEC:**
- SPEC-004: Variable Scoping
- SPEC-005: Closure Capture

**Related Tests:**
- test_scope_basic
- test_scope_nested
- test_scope_closure
- ICE019_scope_stack

**Related ICE:**
- ICE-019: Scope stack panic
- ICE-026: Variable out of scope

**Status:** Critical

**Confidence:** 65%

**Certification:** 70%

**Violations:** 5

**Last Failure:** 2026-07-17

**Affected Features:**
- Variable scoping
- Closure capture
- Nested scopes

---

### INV-M1: Place Validity

**Description:** Every MIR Place must reference a valid Local in the LocalDecls.

**Owner:** MIR Team

**Layer:** MIR Generation

**Depends On:**
- INV-S1: Type Resolution
- INV-S2: Scope Consistency

**Protects:**
- INV-L1: LLVM type correctness
- SPEC-006: MIR Structure
- SPEC-007: Lowering

**Related SPEC:**
- SPEC-006: MIR Structure
- SPEC-007: Lowering

**Related Tests:**
- test_mir_place_validity
- test_mir_local_decls
- ICE031_mir_projection

**Related ICE:**
- ICE-031: Invalid MIR projection
- ICE-042: Invalid local reference

**Status:** Healthy

**Confidence:** 91%

**Certification:** 95%

**Violations:** 0

**Last Failure:** None

**Affected Features:**
- MIR generation
- Lowering
- LLVM backend

---

### INV-L1: UTF-8 Validity

**Description:** All input source code must be valid UTF-8.

**Owner:** Lexer Team

**Layer:** Lexer

**Depends On:** None (input invariant)

**Protects:**
- INV-P1: Well-formed AST structure
- INV-S1: Type Resolution
- All downstream invariants

**Related SPEC:**
- SPEC-001: Source Encoding
- SPEC-002: Arabic Support

**Related Tests:**
- test_utf8_valid
- test_arabic_characters
- test_invalid_utf8

**Related ICE:** None (lexer handles invalid UTF-8 with proper errors)

**Status:** Healthy

**Confidence:** 100%

**Certification:** 100%

**Violations:** 0

**Last Failure:** None

**Affected Features:**
- Source encoding
- Arabic support
- All language features

---

## Invariant Dependency Graph

```
INV-L1 (UTF-8 Validity)
        ↓
INV-P1 (Well-formed AST)
        ↓
INV-P3 (AST Well-formed)
        ↓
INV-S1 (Type Resolution)
        ↓
INV-M1 (Place Validity)
        ↓
INV-I1 (LLVM Type Correctness)
```

**Dependency Rules:**
- If INV-L1 fails: All downstream invariants at risk
- If INV-P1 fails: INV-S1, INV-M1, INV-I1 at risk
- If INV-P3 fails: INV-S1, INV-M1, INV-I1 at risk
- If INV-S1 fails: INV-M1, INV-I1 at risk
- If INV-M1 fails: INV-I1 at risk

**Impact Analysis:**
When an invariant fails, the dependency graph shows which invariants are at risk:

```rust
fn get_dependency_impact(invariant: &str) -> Vec<String> {
    match invariant {
        "INV-L1" => vec!["INV-P1", "INV-P3", "INV-S1", "INV-M1", "INV-I1"],
        "INV-P1" => vec!["INV-S1", "INV-M1", "INV-I1"],
        "INV-P3" => vec!["INV-S1", "INV-M1", "INV-I1"],
        "INV-S1" => vec!["INV-M1", "INV-I1"],
        "INV-M1" => vec!["INV-I1"],
        "INV-I1" => vec![],
        _ => vec![],
    }
}
```

**Self-Host Readiness:**
The dependency graph is critical for self-host compilation:
- If Lexer (INV-L1) fails during self-host: All downstream stages at risk
- If Parser (INV-P1) fails during self-host: Semantic, MIR, LLVM at risk
- If Semantic (INV-S1) fails during self-host: MIR, LLVM at risk
- If MIR (INV-M1) fails during self-host: LLVM at risk

**Cascade Failure Prevention:**
When an invariant is violated:
1. Check dependency graph for downstream invariants
2. Add validation at stage boundaries
3. Prevent cascade failures
4. Enable graceful degradation

## Invariant Status Levels

**Healthy:** No violations, high confidence (>90%), high certification (>90%)

**Warning:** Minor violations (1-3), moderate confidence (70-90%), moderate certification (70-90%)

**Critical:** Major violations (>3), low confidence (<70%), low certification (<70%)

## Certification Linked to Invariants

**Traditional Certification:**
- SPEC-003: 24/24 tests pass
- Protects: Type System feature
- Focus: Feature correctness

**Invariant-Driven Certification:**
- INV-S1: Protected by SPEC-003, SPEC-009, SPEC-010
- Regression tests: ICE001, ICE019, ICE031
- Certification: 85% (invariant health)
- Focus: Invariant correctness

**Benefits:**
- Tests protect invariants, not just features
- Regression tests linked to invariant violations
- Certification reflects invariant health
- Stronger protection against regressions
- Better understanding of test coverage

**Certification Matrix:**

| Invariant | Related SPEC | Related Tests | Related ICE | Certification | Status |
|-----------|--------------|---------------|------------|----------------|--------|
| INV-S1 | SPEC-003, SPEC-009, SPEC-010 | test_type_resolution, ICE001, ICE019, ICE031 | ICE-001, ICE-019, ICE-031 | 85% | Warning |
| INV-S2 | SPEC-004, SPEC-005 | test_scope, ICE019, ICE026 | ICE-019, ICE-026 | 70% | Critical |
| INV-M1 | SPEC-006, SPEC-007 | test_mir, ICE031, ICE042 | ICE-031, ICE-042 | 95% | Healthy |
| INV-L1 | SPEC-001, SPEC-002 | test_utf8, test_arabic | None | 100% | Healthy |

**Certification Calculation:**
```
Invariant Certification = (SPEC Coverage * 0.4) + (Test Coverage * 0.4) + (ICE Free * 0.2)

Example INV-S1:
SPEC Coverage = 3/3 = 100%
Test Coverage = 5/5 = 100%
ICE Free = 1 - (3/10) = 70%
Certification = (100 * 0.4) + (100 * 0.4) + (70 * 0.2) = 40 + 40 + 14 = 94%
```

**Test Strategy Shift:**

**Before:** Test features
```rust
#[test]
fn test_generic_types() {
    // Test generic type feature
    let result = compile("generic_test.sha");
    assert!(result.is_ok());
}
```

**After:** Test invariants
```rust
#[test]
fn test_inv_s1_type_resolution() {
    // Test INV-S1: Every expression has exactly one type
    let result = compile("type_resolution_test.sha");
    assert!(result.is_ok());
    
    // Verify invariant holds
    let analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&result.ast);
    assert!(analyzer.verify_inv_s1());
}
```

**Regression Test Linking:**

Each ICE closure must add regression tests that protect the violated invariant:

```rust
// ICE-001 closure adds:
#[test]
fn test_inv_s1_ice001_struct_resolution() {
    // Protects INV-S1 from ICE-001 regression
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.structs.insert("Point".to_string(), vec![...]);
    
    let result = analyzer.resolve_type_name("Point");
    assert!(matches!(result, ShahinType::Struct(_, _)));
}
```

## Invariant Registry API

### Add Invariant
```rust
registry.add_invariant(InvariantCard {
    code: "INV-S1".to_string(),
    description: "Every expression must have exactly one type".to_string(),
    owner: "Semantic Team".to_string(),
    layer: "Semantic Analysis".to_string(),
    depends_on: vec!["INV-L1".to_string(), "INV-P1".to_string()],
    protects: vec!["INV-M1".to_string()],
    related_spec: vec!["SPEC-003".to_string()],
    related_tests: vec!["test_type_resolution".to_string()],
    related_ice: vec!["ICE-001".to_string()],
    status: InvariantStatus::Warning,
    confidence: 76.0,
    certification: 85.0,
    violations: 3,
    last_failure: Some("2026-07-18".to_string()),
    affected_features: vec!["Generic Types".to_string()],
});
```

### Get Invariant Detail
```rust
let invariant = registry.get_invariant("INV-S1");
// Returns full InvariantCard with all metadata
```

### Update Invariant Status
```rust
registry.update_status("INV-S1", InvariantStatus::Healthy);
registry.add_violation("INV-S1", "ICE-001");
```

### Get Dependency Impact
```rust
let impact = registry.get_dependency_impact("INV-S1");
// Returns all invariants that depend on INV-S1
```

## Invariant Health Calculation

**Overall Invariant Health:** Weighted average of all invariant health scores

**Individual Invariant Health:**
```
Health = (Confidence * 0.5) + (Certification * 0.3) + (100 - Violations * 10) * 0.2
```

**Example INV-S1:**
```
Health = (76 * 0.5) + (85 * 0.3) + (100 - 3 * 10) * 0.2
Health = 38 + 25.5 + 14
Health = 77.5%
```

## Version History

- v1.0 (2026-07-19): Initial Invariant Registry with INV-S1, INV-S2, INV-M1, INV-L1
