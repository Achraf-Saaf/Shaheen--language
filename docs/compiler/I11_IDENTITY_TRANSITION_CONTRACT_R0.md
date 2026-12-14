# I11 Identity Transition Contract R0

**Status:** CONTRACT DISCOVERY AUTHORIZED 🔓
**Implementation:** NOT YET AUTHORIZED 🔒
**Date:** 2026-09-26
**Context:** Post-M1 Architecture Progress Review R1 identified I11 as the primary architectural bottleneck. This contract establishes the authority, classification, and dependency analysis before any implementation.

---

## Executive Summary

I11 is the transition from **Name-Based Compiler** to **Identity-Based Compiler**. This is NOT a mechanical refactor of `HashMap<String, T>` → `HashMap<SymbolId, T>`. The goal is to establish **canonical identity as the sole source of semantic truth**, with textual names becoming boundary data (diagnostics, serialization, ABI).

**Key Finding:** 212 instances of `HashMap<String, ...>` exist, but NOT all require conversion. The contract classifies these by semantic role and identifies the critical path violations that block I11 closure.

**Leadership Decision:** I11 is the Next Milestone Candidate 🔓. Implementation authorization requires completion of this contract review.

---

## 1. Identity Authority

### 1.1 Who Creates SymbolId?

**CanonicalSymbolTable** (`src/symbol_identity.rs`) is the **sole authority** for identity creation.

```rust
pub struct CanonicalSymbolTable {
    symbols: Vec<SymbolEntry>,
    lookup: HashMap<SymbolKey, SymbolId>,
    next_id: u32,
}
```

**Registration Methods:**
- `register(name, kind, parent)` → SymbolId (general)
- `register_trait(name)` → TraitId (view over SymbolId)
- `register_function(name)` → FunctionId (view over SymbolId)
- `register_constant(name)` → ConstantId (view over SymbolId)

**Invariant INV-MD9:** Every semantic entity has exactly one canonical identity. Duplicate registration returns the same SymbolId.

### 1.2 Who Owns Identity?

**SymbolId** is the **sole owner** of semantic identity (ADR-024).

- TraitId, TypeId, FunctionId, ConstantId are **newtype wrappers** (views) over SymbolId
- They do NOT own identity — SymbolId is the source of truth
- This ensures unified identity across all compiler stages

### 1.3 Who Performs Name → Identity Resolution?

**NameResolver** (`src/name_resolver.rs`) is the **single point** of String → SymbolId conversion (INV-MD14).

```rust
pub struct ResolvedIdentifier {
    pub name: String,           // For diagnostics only
    pub symbol_id: SymbolId,    // Sole source of truth
    pub kind: SymbolKind,
    pub visibility: Visibility,
}
```

**Scope Hierarchy:**
- Local symbols → Import aliases → Imported symbols → Parent scope
- INV-MD29: Every identifier has exactly one resolution result
- INV-MD31: Import aliases never create new identity

### 1.4 SymbolId Stability Semantics

**Current State:** SymbolId is stable **within a compilation session only**.

- Deterministic allocation: same registration order → same SymbolId
- Parent-child relationships: Package → Module → Symbol
- Cross-session semantics: Reserved via `StableSymbolHash` (placeholder for incremental compilation)

**Future:** StableSymbolHash will enable cross-session identity for incremental compilation and caching.

### 1.5 Relationship to AST / Declaration / Semantic Entity

```
Parser (Text)
    ↓
AST Node (NodeId)
    ↓
NameResolver (String → SymbolId)
    ↓
ResolvedIdentifier (SymbolId + display_name)
    ↓
SemanticArena / Canonical Entity
    ↓
Trait / Generic / MIR Consumers
```

**Key Point:** After NameResolver, all semantic decisions MUST use SymbolId. The `name` field in ResolvedIdentifier is for diagnostics only (INV-MD28).

---

## 2. Classification of 212 HashMap<String, ...> Usages

### 2.1 Classification Scheme

**A — Semantic Identity Lookup (CRITICAL)**
- HashMap<String, ...> used as semantic registry for decisions
- Violates INV-MD35: Universal Semantic Decision Invariant
- Must be converted to canonical identity

**B — Semantic Auxiliary / Name Metadata**
- HashMap<String, ...> used for auxiliary name-based metadata
- May be acceptable if it does not affect semantic decisions
- Requires justification

**C — Diagnostics / Presentation**
- HashMap<String, ...> used for error messages, display, logging
- ACCEPTABLE per INV-MD35 (not semantic decisions)

**D — ABI / External Symbol Boundary**
- HashMap<String, ...> used for external symbol names, export names
- ACCEPTABLE (boundary data, not internal semantic truth)

**E — Serialization / Persistence**
- HashMap<String, ...> used for saving/loading state
- ACCEPTABLE if serialization format requires text keys

**F — Legitimate Textual Lookup**
- HashMap<String, ...> used for user-facing lookup, compatibility
- ACCEPTABLE if justified as boundary layer

**G — Legacy / Duplicate Registration**
- HashMap<String, ...> representing duplicate representation of canonical data
- Must be eliminated (dual registration violates single source of truth)

### 2.2 Critical Path Violations (Class A + G)

#### semantic_arena.rs (30 matches)

**Class A (Semantic Identity Lookup):**
1. `trait_registry: HashMap<String, TraitInfo>` (line 344)
   - **Authority:** SemanticArena
   - **Role:** Trait registry for semantic decisions
   - **Problem:** Uses String keys for trait resolution
   - **Dual:** Parallel canonical registry `symbol_trait_info_registry: HashMap<TraitId, TraitInfo>` exists
   - **Status:** G — Legacy duplicate registration

2. `trait_impls: HashMap<String, HashMap<String, (ImplOrigin, HashMap<String, ...>)>>` (line 353)
   - **Authority:** SemanticArena
   - **Role:** Trait implementation registry
   - **Problem:** Nested String keys for trait → struct → methods
   - **Dual:** Parallel canonical registry `symbol_trait_impls` exists
   - **Status:** G — Legacy duplicate registration

3. `generic_structs: HashMap<String, Vec<GenericParamInfo>>` (line 362)
   - **Authority:** SemanticArena
   - **Role:** Generic struct parameter registry
   - **Problem:** String keys for generic type parameters
   - **Dual:** Parallel canonical registry `canonical_generic_structs: HashMap<TypeId, Vec<GenericParamInfo>>` exists
   - **Status:** G — Legacy duplicate registration

4. `generic_functions: HashMap<String, Vec<GenericParamInfo>>` (line 364)
   - **Authority:** SemanticArena
   - **Role:** Generic function parameter registry
   - **Problem:** String keys for generic function parameters
   - **Dual:** Parallel canonical registry `canonical_generic_functions: HashMap<FunctionId, Vec<GenericParamInfo>>` exists
   - **Status:** G — Legacy duplicate registration

5. `generic_enums: HashMap<String, Vec<GenericParamInfo>>` (line 371)
   - **Authority:** SemanticArena
   - **Role:** Generic enum parameter registry
   - **Problem:** String keys for generic enum parameters
   - **Dual:** Parallel canonical registry `canonical_generic_enums: HashMap<TypeId, Vec<GenericParamInfo>>` exists
   - **Status:** G — Legacy duplicate registration

6. `custom_destructors: HashMap<String, String>` (line 341)
   - **Authority:** SemanticArena
   - **Role:** Custom destructor registry (type → destructor)
   - **Problem:** String keys for destructor lookup
   - **Status:** A — Semantic identity lookup (no canonical parallel found)

7. `struct_methods: HashMap<SymbolId, HashMap<String, FunctionSignature>>` (line 338)
   - **Authority:** SemanticArena
   - **Role:** Struct methods registry
   - **Problem:** Outer key is SymbolId (correct), but inner key is String (method name)
   - **Status:** A — Partial violation (inner map uses String)

**Class B (Semantic Auxiliary):**
8. `trait_method_typeids: HashMap<String, Vec<ArenaTraitMethodTypeIds>>` (line 351)
   - **Authority:** SemanticArena
   - **Role:** Trait method TypeId registry
   - **Problem:** String keys for trait names
   - **Status:** B — Auxiliary metadata (bridges legacy to canonical)

#### semantic/mod.rs (22 matches)

**Class A (Semantic Identity Lookup):**
1. `Scope.variables: HashMap<String, Variable>` (line 715)
   - **Authority:** SemanticAnalyzer
   - **Role:** Local variable registry in scope
   - **Problem:** String keys for variable lookup
   - **Status:** A — Semantic identity lookup (critical for type checking)

2. `instantiated_struct_types: HashMap<String, ShahinType>` (line 815)
   - **Authority:** SemanticAnalyzer
   - **Role:** Instantiated generic struct types
   - **Problem:** String keys for type lookup
   - **Status:** A — Semantic identity lookup

3. `function_return_types: HashMap<String, ShahinType>` (line 817)
   - **Authority:** SemanticAnalyzer
   - **Role:** Function return type registry
   - **Problem:** String keys for return type lookup
   - **Status:** A — Semantic identity lookup

4. `var_type_overrides: HashMap<String, ShahinType>` (line 823)
   - **Authority:** SemanticAnalyzer
   - **Role:** Type override registry for coercion
   - **Problem:** String keys for override lookup
   - **Status:** A — Semantic identity lookup

5. `var_local_ids: HashMap<String, LocalId>` (line 857)
   - **Authority:** SemanticAnalyzer
   - **Role:** Variable → LocalId mapping
   - **Problem:** String keys for LocalId lookup
   - **Status:** A — Semantic identity lookup

6. `ref_targets: HashMap<String, String>` (line 862)
   - **Authority:** SemanticAnalyzer
   - **Role:** Reference target tracking (borrowed_var → borrowed_from)
   - **Problem:** String keys for reference tracking
   - **Status:** A — Semantic identity lookup (ownership analysis)

**Class G (Legacy / Duplicate Registration):**
7. `pending_struct_methods: HashMap<String, HashMap<String, ...>>` (line 882)
   - **Authority:** SemanticAnalyzer
   - **Role:** Pending struct methods before arena flush
   - **Problem:** Dual registration with SemanticArena
   - **Status:** G — Legacy duplicate registration

8. `pending_trait_impls: Vec<(String, String, HashMap<String, ...>)>` (line 886)
   - **Authority:** SemanticAnalyzer
   - **Role:** Pending trait implementations before arena flush
   - **Problem:** Dual registration with SemanticArena
   - **Status:** G — Legacy duplicate registration

9. `pending_generic_structs: Vec<(String, Vec<GenericParamInfo>)>` (line 888)
   - **Authority:** SemanticAnalyzer
   - **Role:** Pending generic structs before arena flush
   - **Problem:** Dual registration with SemanticArena
   - **Status:** G — Legacy duplicate registration

10. `pending_generic_functions: Vec<(String, Vec<GenericParamInfo>)>` (line 887)
    - **Authority:** SemanticAnalyzer
    - **Role:** Pending generic functions before arena flush
    - **Problem:** Dual registration with SemanticArena
    - **Status:** G — Legacy duplicate registration

#### arena_to_mir.rs (15 matches)

**Class A (Semantic Identity Lookup):**
1. `method_return_types: HashMap<String, TypeId>` (line 295)
   - **Authority:** ArenaToMir
   - **Role:** Method return type registry (mangled name → TypeId)
   - **Problem:** String keys (mangled method names) for return type lookup
   - **Status:** A — Semantic identity lookup

2. `fn_return_types: HashMap<String, TypeId>` (line 299)
   - **Authority:** ArenaToMir
   - **Role:** Function return type registry
   - **Problem:** String keys for return type lookup
   - **Status:** A — Semantic identity lookup

3. `generic_fn_templates: HashMap<String, GenericFnTemplate>` (line 317)
   - **Authority:** ArenaToMir
   - **Role:** Generic function templates for monomorphization
   - **Problem:** String keys for template lookup
   - **Status:** A — Semantic identity lookup

4. `generic_method_templates: HashMap<String, GenericMethodTemplate>` (line 321)
   - **Authority:** ArenaToMir
   - **Role:** Generic method templates for monomorphization
   - **Problem:** String keys for template lookup
   - **Status:** A — Semantic identity lookup

5. `instantiation_cache: HashMap<String, usize>` (line 331)
   - **Authority:** ArenaToMir
   - **Role:** Generic instantiation cache
   - **Problem:** String keys for cache lookup
   - **Status:** A — Semantic identity lookup

6. `default_trait_mirs: HashMap<String, MirFunction>` (line 369)
   - **Authority:** ArenaToMir
   - **Role:** Default trait method MIR implementations
   - **Problem:** String keys ("TraitName@method") for MIR lookup
   - **Status:** A — Semantic identity lookup

**Class B (Semantic Auxiliary):**
7. `edges: HashMap<String, Vec<String>>` (line 129)
   - **Authority:** DependencyGraph
   - **Role:** Generic instantiation dependency graph
   - **Problem:** String keys for dependency tracking
   - **Status:** B — Auxiliary metadata (dependency tracking)

#### trait_resolution.rs (5 matches)

**Class C (Diagnostics / Tests):**
1-5. All HashMap<String, ...> usages are marked `#[cfg(test)]`
   - **Authority:** trait_resolution.rs (test-only)
   - **Role:** Test-only legacy functions
   - **Status:** C — Acceptable (test-only, not production path)

### 2.3 Summary by Classification

| Class | Count | Files | Status |
|-------|-------|-------|--------|
| A — Semantic Identity Lookup | ~15 | semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs | 🔴 CRITICAL |
| B — Semantic Auxiliary | ~3 | semantic_arena.rs, arena_to_mir.rs | 🟡 REVIEW REQUIRED |
| C — Diagnostics / Tests | ~5 | trait_resolution.rs, others | 🟢 ACCEPTABLE |
| D — ABI / External | ~0 | - | N/A |
| E — Serialization | ~0 | - | N/A |
| F — Legitimate Textual | ~0 | - | N/A |
| G — Legacy / Duplicate | ~10 | semantic_arena.rs, semantic/mod.rs | 🔴 CRITICAL |
| Other (tooling, etc.) | ~179 | lsp, xtask, diagnostics, etc. | 🟢 ACCEPTABLE |

**Critical Path:** 25 Class A + G violations in semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs.

---

## 3. Canonical Identity Flow

### 3.1 Intended Chain

```
Parser Name (Text)
    ↓
NameResolver
    ↓
CanonicalSymbolTable.register()
    ↓
SymbolId
    ↓
SemanticArena / Canonical Entity
    ↓
Trait / Generic / MIR Consumers
```

### 3.2 Current Violations

**Violation 1: Scope.variables (semantic/mod.rs:715)**
- Current: `HashMap<String, Variable>`
- Should be: `HashMap<SymbolId, Variable>` or `HashMap<LocalId, Variable>`
- Problem: Variable lookup uses String keys after NameResolver

**Violation 2: Trait registries (semantic_arena.rs:344, 353)**
- Current: `HashMap<String, TraitInfo>`, `HashMap<String, HashMap<String, ...>>`
- Should be: `HashMap<TraitId, TraitInfo>`, `HashMap<TraitId, HashMap<TypeId, ...>>`
- Problem: Trait resolution uses String keys after canonical registration

**Violation 3: Generic registries (semantic_arena.rs:362, 364, 371)**
- Current: `HashMap<String, Vec<GenericParamInfo>>`
- Should be: `HashMap<TypeId, Vec<GenericParamInfo>>`, `HashMap<FunctionId, ...>`
- Problem: Generic parameter lookup uses String keys
- Note: Canonical parallel registries exist but are not populated (TODO comments)

**Violation 4: Method/Function return types (arena_to_mir.rs:295, 299)**
- Current: `HashMap<String, TypeId>`
- Should be: `HashMap<FunctionId, TypeId>`
- Problem: Return type lookup uses mangled String keys

**Violation 5: InstantiationTarget (semantic_arena.rs:198)**
- Current: `InstantiationTarget::Type(CanonicalTypeId)`, `InstantiationTarget::Function(CanonicalFunctionId)`
- Status: ✅ CORRECT (already canonical)
- Note: Legacy string variants were removed (E1-INST-3)

### 3.3 Acceptable Textual Usage

**Diagnostics:**
- Error messages, warnings, debug output
- Example: `ResolvedIdentifier.name` for error reporting

**ABI / External:**
- Export names, external symbol names
- Example: LLVM IR function names (must be text)

**Serialization:**
- Saving/loading compiler state
- Example: Cache files, incremental compilation metadata

**Tooling:**
- LSP, IDE integration
- Example: `lsp::adapter` converts compiler types to LSP types

---

## 4. Dual Registration Evidence

### 4.1 Legacy vs Canonical Registries

| Entity | Legacy Registry | Canonical Registry | Status |
|--------|----------------|-------------------|--------|
| Traits | `trait_registry: HashMap<String, TraitInfo>` | `symbol_trait_info_registry: HashMap<TraitId, TraitInfo>` | Dual active |
| Trait Impls | `trait_impls: HashMap<String, HashMap<String, ...>>` | `symbol_trait_impls: HashMap<TraitId, HashMap<TypeId, ...>>` | Dual active |
| Generic Structs | `generic_structs: HashMap<String, Vec<...>>` | `canonical_generic_structs: HashMap<TypeId, Vec<...>>` | Legacy only (canonical empty) |
| Generic Functions | `generic_functions: HashMap<String, Vec<...>>` | `canonical_generic_functions: HashMap<FunctionId, Vec<...>>` | Legacy only (canonical empty) |
| Generic Enums | `generic_enums: HashMap<String, Vec<...>>` | `canonical_generic_enums: HashMap<TypeId, Vec<...>>` | Legacy only (canonical empty) |

### 4.2 Write-Through Pattern

**Example: register_trait_legacy (semantic_arena.rs:1829)**
```rust
pub fn register_trait_legacy(&mut self, name: &str, info: TraitInfo) {
    // Store ShahinType version for legacy consumers
    self.trait_registry.insert(name.to_string(), info.clone());
    // I11.0.5 CRITICAL: Write-through to canonical registry when TraitId is available
    if let Some(trait_id) = info.trait_id {
        self.symbol_trait_info_registry.insert(trait_id, info.clone());
    }
}
```

**Problem:** Dual registration creates two sources of truth. Consumers may read from either registry.

**Test Evidence:** `test_trait_resolution_works_without_legacy_trait_registry` (semantic_arena.rs:8234) proves canonical registry works independently, but production code still uses legacy registry.

### 4.3 Pending Buffers (semantic/mod.rs)

**Dual Registration Pattern:**
- SemanticAnalyzer maintains `pending_*` buffers (Vec, HashMap)
- On arena flush, buffers are written to SemanticArena
- Problem: Duplicate representation of same data

**Buffers:**
- `pending_struct_methods: HashMap<String, HashMap<String, ...>>`
- `pending_trait_impls: Vec<(String, String, HashMap<String, ...>)>`
- `pending_generic_structs: Vec<(String, Vec<GenericParamInfo>)>`
- `pending_generic_functions: Vec<(String, Vec<GenericParamInfo>)>`

### 4.4 Source of Truth Violation

**Current State:** No single source of truth.

- Legacy registries: String keys, ShahinType values
- Canonical registries: ID keys, same values
- Pending buffers: Temporary storage before flush

**I11 Goal:** Canonical registries become the sole source of truth. Legacy registries and pending buffers are eliminated.

---

## 5. M2 Dependency Analysis

### 5.1 Generic Declaration → Type Parameter Identity

**Current State:** Generic parameters use String-based identity.

```rust
pub struct GenericParamInfo {
    pub name: String,
    pub kind: GenericParamKind,
}
```

**I11 Dependency:** Type parameters must use canonical identity (TypeId).

**Impact:** HIGH — Generic substitution requires stable type parameter identity.

### 5.2 Trait Obligation

**Current State:** Trait bounds use String-based trait names.

```rust
type_bounds: HashMap<usize, Vec<String>>
```

**I11 Dependency:** Trait bounds must use TraitId.

**Impact:** HIGH — Trait resolution requires canonical trait identity.

### 5.3 Substitution

**Current State:** Generic substitution uses name-based parameter mapping.

```rust
Vec<(String, String)>  // param_name → concrete_type_name
```

**I11 Dependency:** Substitution must use TypeId-based mapping.

**Impact:** HIGH — Monomorphization requires canonical type identity.

### 5.4 Monomorphization

**Current State:** InstantiationTarget uses canonical identity (CORRECT).

```rust
pub enum InstantiationTarget {
    Type(CanonicalTypeId),
    Function(CanonicalFunctionId),
}
```

**I11 Dependency:** Already satisfied (E1-INST-3 removed string variants).

**Impact:** NONE — This part is already canonical.

### 5.5 Instance Identity

**Current State:** Instantiation cache uses String keys.

```rust
instantiation_cache: HashMap<String, usize>
```

**I11 Dependency:** Cache must use canonical identity (TypeId + substitution).

**Impact:** MEDIUM — Cache keys must be canonical.

### 5.6 M2 Dependency Summary

| M2 Component | I11 Dependency | Impact | Can Proceed Before I11? |
|--------------|----------------|--------|-------------------------|
| Generic Declaration | TypeId for parameters | HIGH | ❌ NO |
| Trait Obligation | TraitId for bounds | HIGH | ❌ NO |
| Substitution | TypeId-based mapping | HIGH | ❌ NO |
| Monomorphization | Already satisfied | NONE | ✅ YES |
| Instance Identity | TypeId cache keys | MEDIUM | ⚠️ PARTIAL |

**Conclusion:** M2 is **BLOCKED** by I11. Generic declaration, trait obligation, and substitution require canonical identity. Monomorphization is already canonical but depends on earlier stages.

---

## 6. M3 Dependency Analysis

### 6.1 Definition → SymbolId

**Current State:** NameResolver produces ResolvedIdentifier with SymbolId (CORRECT).

```rust
pub struct ResolvedIdentifier {
    pub name: String,
    pub symbol_id: SymbolId,
    pub kind: SymbolKind,
    pub visibility: Visibility,
}
```

**I11 Dependency:** Already satisfied.

**Impact:** NONE — This part is already canonical.

### 6.2 Reference

**Current State:** Reference tracking uses String keys.

```rust
ref_targets: HashMap<String, String>  // borrowed_var → borrowed_from
```

**I11 Dependency:** Reference tracking must use SymbolId.

**Impact:** HIGH — LSP reference features require canonical identity.

### 6.3 Go-to-Definition

**Current State:** LSP uses SymbolId for definition lookup (CORRECT).

```rust
// lsp/symbols.rs resolves identifier and returns SymbolId
```

**I11 Dependency:** Already satisfied.

**Impact:** NONE — This part is already canonical.

### 6.4 Rename

**Current State:** Rename requires stable identity across files.

**I11 Dependency:** SymbolId must be stable across compilation sessions (requires StableSymbolHash).

**Impact:** HIGH — Rename requires cross-session identity stability.

### 6.5 Diagnostics

**Current State:** Diagnostics use display names (ACCEPTABLE).

```rust
ResolvedIdentifier.name  // For error messages
```

**I11 Dependency:** None — textual names are acceptable for diagnostics.

**Impact:** NONE — Diagnostics can use textual names.

### 6.6 M3 Dependency Summary

| M3 Component | I11 Dependency | Impact | Can Proceed Before I11? |
|--------------|----------------|--------|-------------------------|
| Definition → SymbolId | Already satisfied | NONE | ✅ YES |
| Reference | SymbolId for tracking | HIGH | ❌ NO |
| Go-to-Definition | Already satisfied | NONE | ✅ YES |
| Rename | StableSymbolHash (cross-session) | HIGH | ❌ NO |
| Diagnostics | None (text acceptable) | NONE | ✅ YES |

**Conclusion:** M3 is **PARTIALLY BLOCKED** by I11. Go-to-definition and diagnostics can proceed, but reference and rename require canonical identity and cross-session stability.

---

## 7. Architectural Principles

### 7.1 AP-01: Identity-Based Compilation

All compiler stages after Name Resolution operate on canonical IDs rather than text-based names.

**Current Violation:** Semantic stages (semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs) still use String keys for semantic decisions.

### 7.2 AP-02: Canonical Identity Is the Single Source of Truth

Every semantic decision must be derived from canonical identities. Human-readable names exist solely for parsing, diagnostics, serialization, and developer tooling.

**Current Violation:** Dual registration (legacy + canonical) creates two sources of truth.

### 7.3 FR-01: Canonical Identities Flow Downstream Only

Data flow is always: String → Name Resolution → SymbolId → Semantic → MIR → LLVM IR. No backward arrows allowed.

**Current Violation:** Semantic stages perform backward lookups (semantic → lookup("name")).

### 7.4 INV-MD35: Universal Semantic Decision Invariant

Every semantic decision MUST be derived exclusively from canonical identities or canonical semantic artifacts. Textual names may only be used for parsing, diagnostics, serialization, debugging, and developer tooling.

**Current Violation:** 25 Class A + G violations in critical consumer path.

---

## 8. Implementation Scope (NOT AUTHORIZED YET)

### 8.1 Phase 4.4A.1 — trait_resolution.rs

**Status:** ⚠️ PARTIAL (test-only legacy functions acceptable)

**Action:** Verify no production path uses String-based trait resolution.

**Acceptance Criteria:**
- Build: `cargo test --lib` passes
- Audit: 0 Errors in trait_resolution.rs (Warnings allowed)
- Architecture: All semantic decisions depend on TraitId, TypeId, FunctionId

### 8.2 Phase 4.4A.2 — semantic.rs

**Status:** ❌ NOT STARTED

**Action:** Convert Scope and registries to use SymbolId.

**Critical Changes:**
- `Scope.variables: HashMap<String, Variable>` → `HashMap<SymbolId, Variable>`
- Eliminate `pending_*` buffers (direct canonical registration)
- Convert `instantiated_struct_types`, `function_return_types` to ID-based

**Acceptance Criteria:**
- Build: `cargo test --lib` passes
- Audit: 0 Errors in semantic.rs (Warnings allowed)
- Architecture: All semantic decisions depend on SymbolId or ResolvedIdentifier

### 8.3 Phase 4.4A.3 — arena_to_mir.rs

**Status:** ❌ NOT STARTED

**Action:** Convert MIR lowering registries to use ID-based keys.

**Critical Changes:**
- `method_return_types: HashMap<String, TypeId>` → `HashMap<FunctionId, TypeId>`
- `fn_return_types: HashMap<String, TypeId>` → `HashMap<FunctionId, TypeId>`
- `generic_fn_templates: HashMap<String, GenericFnTemplate>` → `HashMap<FunctionId, GenericFnTemplate>`
- `instantiation_cache: HashMap<String, usize>` → `HashMap<CanonicalKey, usize>`

**Acceptance Criteria:**
- Build: `cargo test --lib` passes
- Audit: 0 Errors in arena_to_mir.rs (Warnings allowed)
- Architecture: All semantic decisions depend on SymbolId or semantic analysis results

### 8.4 Phase 4.4B.1 — Remove Legacy Variants

**Status:** ⚠️ PARTIAL (InstantiationTarget already canonical)

**Action:** Verify no consumer depends on TypeName or FunctionName.

**Evidence:** E1-INST-3 removed string variants from InstantiationTarget.

**Acceptance Criteria:**
- Build: `cargo test --lib` passes
- Audit: 0 legacy variant usages
- Architecture: InstantiationTarget uses only Type(TypeId) and Function(FunctionId)

### 8.5 Phase 4.4B.2 — Remove Adapters

**Status:** ❌ NOT STARTED

**Action:** Decommission dual registration, eliminate legacy registries.

**Critical Changes:**
- Eliminate `trait_registry`, keep `symbol_trait_info_registry`
- Eliminate `generic_structs`, populate `canonical_generic_structs`
- Eliminate `trait_impls`, populate `symbol_trait_impls`
- Eliminate `pending_*` buffers in semantic/mod.rs

**Policy:** No Adapter removed before audit proves no production consumer depends on it.

**Acceptance Criteria:**
- Build: `cargo test --lib` passes
- Audit: No production path through adapters
- Architecture: Adapters decommissioned or removed

### 8.6 Crown Test

**Action:** Verify SymbolId stability across file reordering.

**Steps:**
1. Build project
2. Extract all SymbolIds
3. Reorder files
4. Rebuild
5. Compare: SymbolIds, MIR, LLVM IR
6. Must be identical (proves INV-MD6, INV-MD7, INV-MD9, INV-MD10, INV-MD27)

### 8.7 Identity Audit

**Action:** Execute `cargo xtask audit-name-lookups`.

**Classification:**
- Allowed: Diagnostics, parser, serialization, tests
- Warning: String field inside semantic struct
- Error: HashMap<String, ...> used as semantic registry, lookup(name) in semantic paths

**Acceptance Criteria:** 0 Errors in semantic/, trait_resolution/, arena_to_mir/, mir/

---

## 9. Leadership Decision Required

### 9.1 Contract Review Questions

1. **Identity Authority:** Is CanonicalSymbolTable the correct sole authority for identity creation?
2. **Classification:** Are the 25 Class A + G violations correctly identified as critical?
3. **Dual Registration:** Is the write-through pattern acceptable during transition, or must dual registration be eliminated immediately?
4. **M2 Dependency:** Is M2 correctly identified as BLOCKED by I11?
5. **M3 Dependency:** Is M3 correctly identified as PARTIALLY BLOCKED by I11?
6. **Implementation Scope:** Is the Phase 4.4A.1-4.4B.2 scope appropriate, or should it be adjusted?
7. **Acceptance Criteria:** Are the Crown Test and Identity Audit sufficient for I11 closure?

### 9.2 Authorization Decision

**Options:**
- **Option A:** Authorize I11 implementation with Phase 4.4A.1-4.4B.2 scope
- **Option B:** Adjust scope based on contract review findings
- **Option C:** Reject I11 as next milestone, choose alternative direction

**Current Status:**
- I11: CANDIDATE / CONTRACT REVIEW AUTHORIZED 🔓
- I11 Implementation: NOT YET AUTHORIZED 🔒
- M2: NOT OPEN 🔒
- M3: NOT OPEN 🔒

---

## 10. Conclusion

This contract establishes the authority, classification, and dependency analysis for I11 — Identity-Based Compiler Transition.

**Key Findings:**
- Identity Authority: CanonicalSymbolTable is the sole authority (correct)
- Classification: 25 critical violations (Class A + G) in semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs
- Dual Registration: Legacy and canonical registries coexist (violates single source of truth)
- M2 Dependency: BLOCKED by I11 (generic declaration, trait obligation, substitution)
- M3 Dependency: PARTIALLY BLOCKED by I11 (reference, rename require canonical identity)

**Recommendation:** Authorize I11 implementation with Phase 4.4A.1-4.4B.2 scope, subject to leadership review of this contract.

**Status:** This contract is READ-ONLY. No implementation authorized until leadership decision.

---

*Contract based on actual tree evidence as of 2026-09-26. Evidence from ARCHITECTURE_PROGRESS_REVIEW_R1.md, symbol_identity.rs, name_resolver.rs, semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs, trait_resolution.rs.*
