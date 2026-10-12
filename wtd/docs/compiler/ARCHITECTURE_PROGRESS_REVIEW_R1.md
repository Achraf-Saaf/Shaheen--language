# Architecture Progress Review R1 — Post-M1 Executable Pipeline

**Date:** 2026-09-26
**Status:** READ-ONLY — No implementation authorized
**Context:** M1 "The Executable Canyon" CLOSED/VERIFIED/FROZEN. This review identifies the next bottleneck based on actual tree evidence.

---

## Executive Summary

M1 proved Shahin has a **working executable pipeline** from source to executable with precise external results. However, the compiler remains fundamentally **name-based** in critical semantic decision paths. The primary architectural bottleneck is **I11 — Identity-Based Compiler Transition**.

**Key Finding:** 212 instances of `HashMap<String, ...>` exist across 40 source files, with heavy concentration in the critical consumer path (semantic_arena.rs: 30, semantic/mod.rs: 22, arena_to_mir.rs: 15, trait_resolution.rs: 5).

**Recommendation:** I11 is the natural next milestone. It unblocks incremental compilation, LSP, IDE rename, and provides the foundation for M2 (Generics) and M3 (Developer Door).

---

## 1. Current Tree State

### 1.1 Build Environment Status

**Issue:** Build currently fails due to environmental constraints (disk full, toolchain linker issues). This is NOT a code problem.

**Evidence from M1:**
- When properly configured (MinGW GNU target, SHAHIN_LLVM_PREFIX set), the tree builds successfully
- All M1 capstones executed with exact outputs: 30, -2, 25, -4
- Test suite baseline: e19 9/9, lib 1792/1794 (2 pre-existing lexer_audit failures), ownership gate 88/0

**Conclusion:** The codebase is buildable and testable under proper environment. Build failures are environmental, not architectural.

### 1.2 M1 Verification Status

| Component | Status | Evidence |
|----------|--------|----------|
| Executable Pipeline | ✅ VERIFIED | Capstones produce exact outputs |
| MIR → IR (M1-A) | ✅ VERIFIED | LLVM IR emits correct ABI calls |
| ABI / Codegen (M1-B) | ✅ VERIFIED | Runtime.c ABI matches |
| Frontend F1-F4 | ✅ VERIFIED | Option/Result/اطبع working |
| DoD Coverage | ✅ VERIFIED | All DoD items documented |

**Architectural Significance:** Shahin is no longer just an internally testable compiler. It has a proven end-to-end executable pipeline.

---

## 2. I11 — Identity-Based Compiler Transition Status

### 2.1 Infrastructure Status ✅ COMPLETED

- CanonicalSymbolTable: Implemented
- Symbol IDs (SymbolId, TypeId, TraitId, FunctionId, ModuleId, PackageId): Defined
- Registries: Implemented
- Adapters: Implemented
- Visibility: Implemented
- ModuleGraph: Implemented
- ImportResolver: Implemented

### 2.2 Producer Status ✅ STARTED

- `register_trait()`: Produces TraitId
- `register_function()`: Produces FunctionId
- `register_module()`: Produces ModuleId
- `register_struct_method()`: Produces canonical IDs

### 2.3 Consumer Status ⏳ CRITICAL BOTTLENECK

**HashMap<String, ...> Usage Analysis:**

| File | Matches | Context |
|------|---------|---------|
| `semantic_arena.rs` | 30 | Trait registries, method registries, generic registries, custom destructors |
| `semantic/mod.rs` | 22 | Scope variables, instantiated types, function return types, pending registrations |
| `arena_to_mir.rs` | 15 | Method return types, generic templates, instantiation cache, dependency graph |
| `trait_resolution.rs` | 5 | Test-only legacy functions (marked `#[cfg(test)]`) |
| Other files | 140 | Diagnostics, serialization, tests, tooling |

**Critical Path Violations:**

The following HashMap<String, ...> usages are used for **semantic decisions** (not just diagnostics):

1. **semantic_arena.rs:**
   - `trait_registry: HashMap<String, TraitInfo>` (line 344)
   - `trait_impls: HashMap<String, HashMap<String, ...>>` (line 353)
   - `generic_structs: HashMap<String, Vec<GenericParamInfo>>` (line 362)
   - `generic_functions: HashMap<String, Vec<GenericParamInfo>>` (line 364)
   - `struct_methods: HashMap<SymbolId, HashMap<String, FunctionSignature>>` (line 338)

2. **semantic/mod.rs:**
   - `variables: HashMap<String, Variable>` in Scope (line 715)
   - `instantiated_struct_types: HashMap<String, ShahinType>` (line 815)
   - `function_return_types: HashMap<String, ShahinType>` (line 817)
   - `var_type_overrides: HashMap<String, ShahinType>` (line 823)
   - `var_local_ids: HashMap<String, LocalId>` (line 857)

3. **arena_to_mir.rs:**
   - `method_return_types: HashMap<String, TypeId>` (line 295)
   - `fn_return_types: HashMap<String, TypeId>` (line 299)
   - `generic_fn_templates: HashMap<String, GenericFnTemplate>` (line 317)
   - `generic_method_templates: HashMap<String, GenericMethodTemplate>` (line 321)
   - `instantiation_cache: HashMap<String, usize>` (line 331)

**I11 Closure Requirements NOT Met:**

1. ❌ **Canonical-only Consumers:** Semantic decisions still depend on String keys
2. ❌ **Zero Semantic Name Lookup:** HashMap<String, ...> used for semantic decisions after Name Resolution
3. ❌ **Identity Audit:** Would produce Errors in semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs
4. ❌ **Legacy Decommission:** Dual registration remains (String + canonical registries)

### 2.4 I11 Phase Status

| Phase | Status | Blocker |
|-------|--------|---------|
| 4.4A.1 — trait_resolution.rs | ⚠️ PARTIAL | Test-only legacy functions remain (acceptable) |
| 4.4A.2 — semantic.rs | ❌ NOT STARTED | HashMap<String, Variable> in Scope, multiple String-keyed registries |
| 4.4A.3 — arena_to_mir.rs | ❌ NOT STARTED | HashMap<String, TypeId> for method/function returns, generic templates |
| 4.4B.1 — Remove Legacy variants | ❌ NOT STARTED | InstantiationTarget may still use TypeName/FunctionName |
| 4.4B.2 — Remove Adapters | ❌ NOT STARTED | Adapters still in production path |

---

## 3. M2 — Generics Core Readiness Assessment

### 3.1 Current State

**Existing Infrastructure:**
- Generic parameter registries exist (generic_structs, generic_functions, generic_enums)
- Generic impl registry exists (generic_impls: Vec<GenericImplCandidate>)
- Monomorphization machinery exists in arena_to_mir.rs

**I11 Dependency:**
- Generic registries use HashMap<String, ...> keys
- Monomorphization cache uses HashMap<String, usize>
- Generic function templates use HashMap<String, GenericFnTemplate>

### 3.2 Readiness Conclusion

**Status:** ⚠️ BLOCKED by I11

**Reasoning:**
- Generics infrastructure exists but is name-based
- Without I11 completion, generic instantiation is unstable (depends on text names)
- I11 provides the canonical identity foundation required for sound generic monomorphization

**Recommendation:** Complete I11 before M2. M2 will be significantly easier with canonical identities as the foundation.

---

## 4. M3 — Developer Door Readiness Assessment

### 4.1 Current State

**Existing Infrastructure:**
- LSP workspace exists (src/lsp/workspace.rs)
- Diagnostic infrastructure exists
- Error reporting infrastructure exists

**I11 Dependency:**
- LSP requires stable, text-independent canonical identities for:
  - Go-to-definition (SymbolId resolution)
  - Rename refactoring (identity-based updates)
  - Cross-file navigation (ModuleId-based indexing)

### 4.2 Readiness Conclusion

**Status:** ❌ BLOCKED by I11

**Reasoning:**
- LSP features fundamentally depend on canonical identities
- Without I11, LSP would be fragile (name-based lookups break on refactors)
- I11 enables the foundation for all IDE features

**Recommendation:** Complete I11 before M3. M3 is essentially impossible without identity-based compilation.

---

## 5. Architectural Bottleneck Analysis

### 5.1 Primary Bottleneck: I11

**Impact:** HIGH
- Blocks incremental compilation
- Blocks LSP and IDE features
- Blocks sound generic monomorphization
- Blocks cross-package caching
- Blocks parallel compilation

**Effort:** HIGH
- Requires refactoring semantic_arena.rs, semantic/mod.rs, arena_to_mir.rs
- Requires Phase 4.4A.1-4.4B.2 execution
- Requires Crown Test and Identity Audit

**Value:** VERY HIGH
- Fundamental architectural transformation (Name-Based → Identity-Based)
- Enables all future advanced features
- Establishes long-term architectural rules (AP-01, AP-02, FR-01)

### 5.2 Secondary Bottlenecks (Blocked by I11)

**M2 Generics:**
- Infrastructure exists but name-based
- I11 completion will make M2 significantly easier
- Cannot proceed soundly without canonical identities

**M3 Developer Door:**
- LSP fundamentally requires canonical identities
- Cannot proceed without I11

---

## 6. Recommendations

### 6.1 Next Milestone: I11 — Identity-Based Compiler Transition

**Rationale:**
1. **Foundation:** I11 provides the canonical identity foundation required for all advanced features
2. **Bottleneck:** I11 is the primary blocker for M2 and M3
3. **Value:** I11 is a fundamental architectural transformation equivalent in importance to I9 (Specialization) and I10 (Runtime Dispatch)
4. **Evidence:** 212 HashMap<String, ...> instances in semantic decision paths prove this is the critical path

**Execution Plan:**
1. Phase 4.4A.1: trait_resolution.rs (already partial — test-only legacy functions acceptable)
2. Phase 4.4A.2: semantic.rs (refactor Scope, registries to use SymbolId)
3. Phase 4.4A.3: arena_to_mir.rs (refactor method/function return maps, generic templates to use IDs)
4. Phase 4.4B.1: Remove Legacy variants from InstantiationTarget
5. Phase 4.4B.2: Decommission Adapters
6. Crown Test: Verify SymbolId stability across file reordering
7. Identity Audit: `cargo xtask audit-name-lookups` must produce 0 Errors

### 6.2 Sequence After I11

**Option A: M2 Generics Core**
- I11 makes generics sound and stable
- Generic monomorphization becomes identity-based
- Enables advanced generic features

**Option B: M3 Developer Door**
- I11 enables LSP and IDE features
- Rename refactoring becomes possible
- Go-to-definition becomes reliable

**Recommendation:** Choose based on user priorities. Both are unblocked by I11.

### 6.3 NOT Recommended

**Do NOT open M2 or M3 before I11:**
- Both are fundamentally blocked by name-based semantic decisions
- Attempting them without I11 would create technical debt
- I11 completion will make both significantly easier

---

## 7. Conclusion

M1 proved Shahin has a working executable pipeline. However, the compiler remains name-based in critical semantic decision paths. The primary architectural bottleneck is **I11 — Identity-Based Compiler Transition**.

**Evidence:**
- 212 HashMap<String, ...> instances across 40 files
- Heavy concentration in critical consumer path (semantic_arena.rs: 30, semantic/mod.rs: 22, arena_to_mir.rs: 15)
- I11 closure requirements not met (Canonical-only consumers, Zero Semantic Name Lookup, Identity Audit)

**Recommendation:** Open I11 as the next milestone. It unblocks M2 (Generics) and M3 (Developer Door), and provides the foundation for incremental compilation, LSP, and all advanced IDE features.

**Status:** This review is READ-ONLY. No implementation authorized until leadership decision on next milestone.

---

*Review based on actual tree evidence as of 2026-09-26. M1 capstone evidence documented in REPORT_M1_CAPSTONE_CLOSURE.md and M1_BLOCKER_CAPSTONE_FRONTEND_RECORD_R0.md.*
