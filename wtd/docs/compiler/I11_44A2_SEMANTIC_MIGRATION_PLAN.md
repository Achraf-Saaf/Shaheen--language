# I11 Phase 4.4A.2 — semantic/mod.rs Migration Plan

**Status:** IN PROGRESS
**Date:** 2026-09-26
**Context:** I11 Implementation Authorized. Phase 4.4A.1 (trait_resolution.rs) completed. Phase 4.4A.2 (semantic/mod.rs) requires significant refactoring to use canonical identities.

---

## Current State Analysis

### Class A Violations (Semantic Identity Lookup)

1. **Scope.variables: HashMap<String, Variable>** (line 715)
   - **Authority:** SemanticAnalyzer
   - **Role:** Local variable registry in scope
   - **Problem:** String keys for variable lookup after NameResolver
   - **Impact:** HIGH - Core semantic analysis

2. **instantiated_struct_types: HashMap<String, ShahinType>** (line 815)
   - **Authority:** SemanticAnalyzer
   - **Role:** Instantiated generic struct types
   - **Problem:** String keys for type lookup
   - **Impact:** HIGH - Generic instantiation

3. **function_return_types: HashMap<String, ShahinType>** (line 817)
   - **Authority:** SemanticAnalyzer
   - **Role:** Function return type registry
   - **Problem:** String keys for return type lookup
   - **Impact:** HIGH - Function type checking

4. **var_type_overrides: HashMap<String, ShahinType>** (line 823)
   - **Authority:** SemanticAnalyzer
   - **Role:** Type override registry for coercion
   - **Problem:** String keys for override lookup
   - **Impact:** MEDIUM - Type coercion

5. **var_local_ids: HashMap<String, LocalId>** (line 857)
   - **Authority:** SemanticAnalyzer
   - **Role:** Variable → LocalId mapping
   - **Problem:** String keys for LocalId lookup
   - **Impact:** HIGH - Ownership analysis

6. **ref_targets: HashMap<String, String>** (line 862)
   - **Authority:** SemanticAnalyzer
   - **Role:** Reference target tracking (borrowed_var → borrowed_from)
   - **Problem:** String keys for reference tracking
   - **Impact:** HIGH - Ownership analysis

7. **required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>** (line 852)
   - **Authority:** SemanticAnalyzer
   - **Role:** Required monomorphization instantiations
   - **Problem:** String keys for instantiation tracking
   - **Impact:** HIGH - Generic monomorphization

### Class G Violations (Legacy / Duplicate Registration)

8. **pending_struct_methods: HashMap<String, HashMap<String, ...>>** (line 882)
   - **Authority:** SemanticAnalyzer
   - **Role:** Pending struct methods before arena flush
   - **Problem:** Dual registration with SemanticArena
   - **Impact:** HIGH - Duplicate representation

9. **pending_trait_impls: Vec<(String, String, HashMap<String, ...>)>** (line 886)
   - **Authority:** SemanticAnalyzer
   - **Role:** Pending trait implementations before arena flush
   - **Problem:** Dual registration with SemanticArena
   - **Impact:** HIGH - Duplicate representation

10. **pending_generic_structs: Vec<(String, Vec<GenericParamInfo>)>** (line 888)
    - **Authority:** SemanticAnalyzer
    - **Role:** Pending generic structs before arena flush
    - **Problem:** Dual registration with SemanticArena
    - **Impact:** HIGH - Duplicate representation

11. **pending_generic_functions: Vec<(String, Vec<GenericParamInfo>)>** (line 887)
    - **Authority:** SemanticAnalyzer
    - **Role:** Pending generic functions before arena flush
    - **Problem:** Dual registration with SemanticArena
    - **Impact:** HIGH - Duplicate representation

---

## Migration Challenge

**Current Architecture:**
- semantic/mod.rs does NOT use NameResolver or ResolvedIdentifier
- Variables are defined with String names directly from AST
- Scope uses String-based lookup throughout semantic analysis

**Required Architecture:**
- semantic/mod.rs must use SymbolId for variable lookup
- Variables must be defined with SymbolId from NameResolver
- Scope must use SymbolId-based lookup

**Gap:** semantic/mod.rs is not integrated with NameResolver. The current flow is:
```
AST → String name → Scope.define(name, type)
```

Required flow:
```
AST → NameResolver.resolve(name) → SymbolId → Scope.define(symbol_id, type)
```

---

## Migration Strategy

### Option A: Full NameResolver Integration (COMPLETE)

**Approach:**
1. Integrate NameResolver into SemanticAnalyzer
2. Convert all variable definitions to use SymbolId
3. Convert Scope to use HashMap<SymbolId, Variable>
4. Update all variable lookups to use SymbolId

**Pros:**
- Complete I11 compliance
- Eliminates all String-based semantic decisions
- Aligns with contract requirements

**Cons:**
- Very large refactoring (semantic/mod.rs is 7757 lines)
- High risk of breaking existing functionality
- Requires extensive testing
- May exceed single phase scope

**Estimated Effort:** 3-5 days

### Option B: Hybrid Approach (INCREMENTAL)

**Approach:**
1. Keep Scope.variables as HashMap<String, Variable> for now
2. Add parallel HashMap<SymbolId, Variable> for canonical tracking
3. Migrate consumers gradually to use SymbolId
4. Eliminate String keys after all consumers migrated

**Pros:**
- Lower risk
- Incremental migration
- Can be done in smaller steps

**Cons:**
- Dual registration (violates single source of truth temporarily)
- More complex code
- Longer migration period

**Estimated Effort:** 2-3 days

### Option C: Scope-Only Migration (FOCUSED)

**Approach:**
1. Convert Scope to use HashMap<SymbolId, Variable>
2. Add SymbolId generation at variable definition points
3. Use a simple counter for SymbolId (not CanonicalSymbolTable)
4. Defer full NameResolver integration

**Pros:**
- Focused on critical path (Scope)
- Lower risk than full integration
- Can be done in single phase

**Cons:**
- Not using canonical SymbolId (temporary workaround)
- Requires second migration later
- Doesn't eliminate all String-based decisions

**Estimated Effort:** 1-2 days

---

## Leadership Decision Required

**Question:** Which migration strategy should be used for Phase 4.4A.2?

**Recommendation:** Option C (Scope-Only Migration)

**Rationale:**
1. Scope.variables is the most critical Class A violation
2. Focused migration reduces risk
3. Can be completed in single phase
4. Full NameResolver integration can be deferred to later phase
5. Aligns with leadership constraint: "نبدلو identity representation، موش نوسعو generic language"

**Alternative:** If leadership prefers complete I11 compliance in single phase, Option A is the correct choice.

---

## Proposed Implementation (Option C)

### Step 1: Add LocalId-based Scope

```rust
pub struct Scope {
    variables: HashMap<String, Variable>,  // Keep for now
    variables_by_id: HashMap<LocalId, Variable>,  // New canonical map
    parent: Option<Box<Scope>>,
}
```

### Step 2: Generate LocalId at variable definition

```rust
fn define(&mut self, name: String, var_type: ShahinType) -> Result<LocalId, String> {
    let local_id = self.next_local_id();
    // ... existing logic ...
    self.variables_by_id.insert(local_id, variable);
    Ok(local_id)
}
```

### Step 3: Migrate critical consumers to use LocalId

- var_local_ids: Remove (use LocalId directly)
- ref_targets: Convert to HashMap<LocalId, LocalId>

### Step 4: Eliminate pending_* buffers

- Direct canonical registration to SemanticArena
- Remove dual registration

---

## Acceptance Criteria

- Scope uses LocalId for variable lookup (canonical within compilation session)
- var_local_ids eliminated (LocalId used directly)
- ref_targets uses LocalId keys
- pending_* buffers eliminated
- Build: `cargo test --lib` passes
- Audit: Reduced Errors in semantic/mod.rs (Warnings allowed)
- M1 executable path remains intact

---

## Status

**Awaiting:** Leadership decision on migration strategy (Option A, B, or C)

**Next Step:** Implement chosen strategy and complete Phase 4.4A.2
