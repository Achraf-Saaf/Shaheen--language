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

### INV-05: SemanticArena is the Single Channel for Semantic Knowledge

**Description:** No consumer (new or existing) may read semantic program knowledge directly from SemanticAnalyzer. All reads of semantic knowledge must go through SemanticArena or its official API surfaces. "Semantic knowledge" includes: struct definitions, enum definitions, function signatures, type information, trait definitions, and any other program fact produced during semantic analysis. Transient analysis state (scopes, type variables in progress) is excluded.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- Campaign 1 (Semantic Ownership) — complete
- Campaign 2 (Canonical Type System) — complete (Architecture Freeze v1.0)

**Protects:**
- INV-S1: Type Resolution — ensures type resolution uses a single source of truth
- Single Source of Truth principle — prevents creation of secondary truth sources

**Related Tests:**
- Runtime KPI measured by Architecture CI

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0 — all consumers read from Arena or its official API

**Last Failure:** None (new invariant)

**Affected Features:**
- All — architecture-wide

---

### INV-06: Semantic Knowledge is Append/Replace Only

**Description:** Once semantic knowledge is registered in SemanticArena, no consumer may modify it directly. Any update must go through SemanticArena's official API surfaces. Direct access to internal storage structures (HashMap, Vec fields) for mutation is forbidden. This prevents unintended side-effect modifications and maintains the Single Source of Truth principle.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- Campaign 1 (Semantic Ownership) — complete
- Campaign 2 (Canonical Type System) — complete (Architecture Freeze v1.0)
- INV-05 — SemanticArena is the Single Channel for Semantic Knowledge

**Protects:**
- Single Source of Truth principle — prevents backdoor mutations
- INV-05 — ensures all semantic knowledge flows through official API

**Related Tests:**
- Static audit verified — zero violations found

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0 — audit clean

**Last Failure:** None (new invariant)

**Affected Features:**
- All — architecture-wide

---

### INV-07: Semantic Knowledge Must Not Be Mutated Outside Arena API

**Description:** No code outside `semantic_arena.rs` may directly mutate (insert, remove, modify) the internal storage fields of `SemanticArena` (`function_registry`, `struct_methods`, `types`, `named_types`, `node_types`, `node_type_ids`, etc.). All mutations must go through `SemanticArena`'s public API methods. Reading fields via public API or read-only iteration is permitted.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-06 — Semantic Knowledge is Append/Replace Only
- INV-05 — SemanticArena is the Single Channel

**Protects:**
- Single Source of Truth principle — prevents backdoor mutations
- INV-06 — ensures append/replace discipline
- Campaign 1 — prevents regression of ownership migration

**Related Tests:**
- Static audit verified — zero violations found

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0 — audit clean

**Last Failure:** None (new invariant, audit clean)

**Affected Features:**
- All — architecture-wide

---

### INV-08: Semantic Knowledge Must Never Expose Storage Representation

**Description:** No code outside `semantic_arena.rs` may directly access (read or write) the internal storage fields of `SemanticArena` (`function_registry`, `struct_methods`, `types`, `named_types`, `node_types`, `node_type_ids`, etc.). All access must go through `SemanticArena`'s public API methods (`lookup_*`, `register_*`, `has_*`, `iter_*`, `type_of()`, etc.). This ensures the storage representation (HashMap, Vec, Arena, Index, BTree, DenseVec, Database) can be changed without affecting any consumer.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-07 — No mutation outside Arena API
- INV-06 — Append/Replace Only
- INV-05 — Single Channel

**Protects:**
- Storage encapsulation — allows internal reimplementation
- Future migration to DenseVec, Index, or database-backed storage
- IDE / LSP / Incremental compilation — snapshot isolation

**Related Tests:**
- `inv08_no_direct_node_types_access` — scans for `.node_type_ids.` access from outside `semantic_arena.rs`

**Related ICE:** None

**Status:** Active — Enforced (0 violations)

**Confidence:** 100%

**Certification:** Enforced (Architecture CI)

**Violations:** 0 — all migrated (2026-07-23)
- `arena_to_mir.rs` → `semantic.type_of(node)` API
- `main.rs` → `semantic.iter_node_type_ids()` API
- `ownership_pass.rs` false positive eliminated (field renamed to `type_id_map`)

**Last Failure:** None (INV-08 migration complete)

**Affected Features:**
- All — architecture-wide

**Last Failure:** None (new invariant, audit clean)

**Affected Features:**
- All — architecture-wide

---

### INV-09: Canonical Representation

**Description:** Each semantic concept must have exactly one canonical in-memory representation. Any alternative representation must be explicitly a View, Adapter, or Cache — never a second source of truth.

| Concept | Canonical Representation | Status |
|---------|------------------------|--------|
| Function | `FunctionSignature` (TypeId-based) | ✅ Canonical |
| Struct | `ArenaTypeKind::Struct` | ✅ Canonical |
| Enum | `ArenaTypeKind::Enum` | ✅ Canonical |
| Type | `TypeId` (`semantic_arena::TypeId`) | ✅ Canonical |
| Symbol | `SymbolId` | ✅ Canonical |
| Struct Method | `struct_methods` (TypeId-based) | ✅ Canonical |
| Destructor | `custom_destructors` (legacy String) | ⚠️ Transitional |
| **ShahinType** | **Legacy fallback only** | **⚠️ Transitional (C5 deletion target)** |

**Campaign 2 Status:** Major progress. TypeInterner deleted (A2.4). `ShahinType` retained as legacy fallback in TypeContext (`legacy_types` Vec) until C5 (old pipeline deletion). ArenaToMir uses only `TypeId` — zero `intern_type()` calls. `struct_methods` migrated to TypeId-based (PR-1).

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-05 — Single Channel (ensures only one path for knowledge)
- INV-08 — Storage encapsulation (makes changing representation possible)

**Protects:**
- Future feature development (Traits, Generics, Associated Types, Specialization)
- IDE / LSP integration (single type representation)
- Incremental compilation (snapshot isolation)
- Elimination of legacy type adapter

**Related Tests:**
- `canonical_type_flow_kpi` — scans ArenaToMir for forbidden patterns
- `a236_zero_allocation_proof` — asserts 0 intern_type() in canonical path

**Related ICE:** None

**Status:** Active — Transitional

**Confidence:** 90% (TypeInterner deleted, ShahinType remains as legacy fallback only)

**Certification:** In Progress

**Violations:**
- ShahinType exists as legacy fallback in `type_context.rs` — **acceptable** (C5 deletion target)

**Last Failure:** None (Campaign 2 Architecture Freeze v1.0)

**Affected Features:**
- Legacy adapter (`ast_to_mir.rs` — C5 deletion target)
- `TypeContext::lookup()` returns ShahinType (deprecated)

---

### INV-10: Canonical Type Identity — Single Allocation

**Description:** Canonical type identities (TypeId) are allocated exactly once by SemanticArena. No subsystem may allocate, synthesize, or persist canonical type identities independently.

**Campaign 2 Status:** A2.3.6 Zero Allocation Proof achieved. ArenaToMir has 0 `intern_type()` calls. `mir_type_id_of()` is now an identity function (`sem_tid` returned directly). `ref_type_owner()` uses `find_type_id_by_kind()` from SemanticArena. TypeInterner struct deleted (A2.4). `TypeContext::intern_type()` remains as deprecated legacy fallback for old pipeline only.

**Forbidden operations in canonical pipeline:**
- `String → TypeId` — constructing TypeId from type name strings
- `ShahinType → TypeId` — deriving a new TypeId from ShahinType
- `mir::TypeId::new()` or `TypeId(n)` — direct construction
- `intern_type()` — creating a new interned type identity

**Permitted operations:**
- `SemanticArena::intern_type(ArenaTypeKind) → TypeId` — the only canonical path
- `SemanticArena::find_type_id_by_kind()` — identity resolution
- Reading TypeId from existing `node_type_ids`, `named_types`, or `function_registry`

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- ADR-013 — Canonical Type Identity
- ADR-016 — Canonical Type System
- INV-09 — Canonical Representation

**Protects:**
- Single Source of Truth — prevents competing identity systems
- Traceability — TypeId means the same thing across all compiler phases
- Future features (Traits, Generics, Incremental Compilation) — all built on stable identity

**Related Tests:**
- `a22_type_allocation_instrumentation` — allocation counter
- `a236_zero_allocation_proof` — asserts canonical path has 0 allocations

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 95% (canonical path verified, legacy fallback remains for old pipeline)

**Certification:** Enforced (Architecture CI)

**Violations:** 0 in canonical path. Legacy `TypeContext::intern_type()` exists but only used by old pipeline (C5 deletion target).

**Last Failure:** None (Campaign 2 Architecture Freeze v1.0)

**Affected Features:**
- All type system features
- MIR lowering pipeline

---

### INV-11: Semantic Knowledge May Be Queried But Never Reconstructed

**Description:** Semantic knowledge (type properties, struct fields, function signatures) may be read from SemanticArena but never reconstructed from alternative representations. Specifically, the following chain is **forbidden**:

```
SemanticArena  ← source of truth
    ↓ lookup()
    ShahinType
    ↓ intern()
    mir::TypeId  ← NEW identity! ❌ VIOLATION
```

**Campaign 2 Status:** A2.3.6 Zero Allocation Proof achieved. The forbidden `intern_type()` chain is eliminated from the canonical pipeline. `mir_type_id_of()` is now an identity function. `ref_type_owner()` uses `find_type_id_by_kind()`. `map_semantic_type()` still exists for name mangling but no longer calls `intern_type()`.

**The rule:** If you have access to a TypeId from SemanticArena, use it directly. Never drop it, convert to ShahinType, and re-intern to get a "different" TypeId. The TypeId is the canonical identity — keep it, don't recreate it.

**Testable rules:**
- No `ShahinType → intern_type() → TypeId` chain in the Arena pipeline
- No `lookup(TypeId) → ShahinType → intern_type(ShahinType) → TypeId` pattern
- All type queries in Arena pipeline start from a `sem_arena::TypeId`, not from a ShahinType

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-10 — Canonical Type Identity
- ADR-013 — Canonical Type Identity
- ADR-016 — Canonical Type System

**Protects:**
- Identity stability — no loss/recreation of type identity across phases
- Elimination of TypeContext as Registry
- Clear Phase boundaries — SemanticArena owns, MIR consumes

**Related Tests:**
- `canonical_type_flow_kpi` — scans ArenaToMir for forbidden patterns
- `a236_zero_allocation_proof` — asserts 0 allocations

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 95% (canonical path verified, `map_semantic_type` allowed for name mangling only)

**Certification:** Enforced (Architecture CI)

**Violations:** 0 in canonical path. `map_semantic_type()` exists but no longer calls `intern_type()` (name mangling only).

**Last Failure:** None (Campaign 2 Architecture Freeze v1.0)

**Affected Features:**
- MIR lowering (`arena_to_mir.rs`)
- TypeContext role (legacy fallback only)

---

### INV-12: Registration Queues Are Transient

**Description:** Registration queues (pending_structs, pending_functions, pending_enums, pending_traits, pending_trait_impls, pending_generic_structs, pending_generic_functions, pending_generic_enums) are transient buffers between Producer (SemanticAnalyzer) and Owner (SemanticArena). After `flush_pending_to_arena()` completes, all queues must be empty and never read from again. A debug_assert ensures `pending_structs.is_empty()` holds after flush.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-05 — SemanticArena is the Single Channel
- ADR-015 — Campaign 2-B Migration Trigger Rule

**Protects:**
- Single Source of Truth — prevents stale data in transient buffers
- Producer/Owner separation — queues are one-shot transport

**Related Tests:**
- `inv12_pending_structs_flushed` — runtime: verify queues empty after flush
- `inv12_complex_program_flushes_all_buffers` — runtime: all 8 queues flushed

**Related ICE:** None

**Status:** Active — Enforced (Runtime)

**Confidence:** 100% (design invariant, verified at runtime)

**Certification:** Enforced (Architecture CI)

**Violations:** 0

**Last Failure:** None

**Affected Features:**
- Semantic analysis pipeline
- Registration queue lifecycle

---

### INV-13: Ephemeral Queues Are Never Persistent

**Description:** Ephemeral registration queues must not persist across compilation phases. They are created in `SemanticAnalyzer::new()`, filled during analysis, and flushed to SemanticArena in `analyze_with_arena()`. After flush, they are empty and never accessed again.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- INV-12 — Registration queues are transient

**Protects:**
- Memory safety — prevents stale data from persisting
- Correctness — ensures data flows through canonical path

**Related Tests:**
- `inv13_registration_queues_are_ephemeral` — runtime: queues are empty after construction/flush

**Related ICE:** None

**Status:** Active — Enforced (Runtime)

**Confidence:** 100% (design invariant)

**Certification:** Enforced (Architecture CI)

**Violations:** 0

**Last Failure:** None

**Affected Features:**
- Semantic analysis pipeline

---

### INV-14: Canonical Public Type Identity

**Description:** No public API may expose implementation-specific TypeId types (`semantic_arena::TypeId` or `mir::TypeId`). All inter-module communication must use `CompilerTypeId` (defined in `type_id.rs` as `= crate::semantic_arena::TypeId`). Allowed files: `type_id.rs`, `semantic_arena.rs`, `mir.rs` (`pub(crate)` re-export), `type_context.rs`. `mir::TypeId` re-export must be `pub(crate)`, not `pub`.

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- ADR-013 — Canonical Type Identity

**Protects:**
- API stability — consumers use a single public type identity
- Encapsulation — implementation details hidden behind `CompilerTypeId`

**Related Tests:**
- `inv14_canonical_public_type_identity` — scans source for forbidden raw TypeId in public APIs
- `inv14_mir_typeid_not_pub` — verifies mir::TypeId re-export is `pub(crate)`

**Related ICE:** None

**Status:** Active — Enforced (Static)

**Confidence:** 100% (statically verified by Architecture CI)

**Certification:** Enforced (Architecture CI)

**Violations:** 0

**Last Failure:** None

**Affected Features:**
- All inter-module type identity communication

---

### INV-15: TypeInterner Is Deleted

**Description:** `TypeInterner` struct no longer exists in `type_context.rs`. All type identity flows from SemanticArena. The canonical path (ArenaToMir) uses `semantic_arena::TypeId` directly via `mir_type_id_of()` (identity function) and `find_type_id_by_kind()`. `TypeContext` retains `intern_type()` as deprecated legacy fallback only for old pipeline (C5 deletion target).

**Owner:** Architecture Team

**Layer:** Architecture

**Depends On:**
- ADR-016 — Canonical Type System
- INV-10 — Canonical Type Identity
- INV-11 — No type reconstruction

**Protects:**
- Single Type Identity Universe — no competing type identity systems
- Zero Allocation Proof — canonical path has 0 `intern_type()` calls

**Related Tests:**
- `inv15_typeinterner_is_query_facade` — asserts `struct TypeInterner` does not exist
- `canonical_type_flow_kpi` — scans ArenaToMir for forbidden patterns (intern_type, TypeInterner, new_with_interner)
- `a236_zero_allocation_proof` — asserts 0 allocations in canonical path

**Related ICE:** None

**Status:** Active — Enforced (Static)

**Confidence:** 100% (statically verified by Architecture CI)

**Certification:** Enforced (Architecture CI)

**Violations:** 0

**Last Failure:** None (Campaign 2 A2.4 completed)

**Affected Features:**
- Type system core
- All MIR lowering

---

### INV-TM1: Typed MIR — Arena-First Type Resolution

**Description:** `mir_to_ir.rs` must carry `SemanticArena` reference and use arena-only type resolution. The `resolve_shahin_type()` helper is the exclusive path for TypeId → ShahinType conversion. All `type_context` references are eliminated from `MirToIr` struct (Phase D). `generate_ir_from_mir()` bridge accepts TypeContext as input parameter and imports types into arena before creating arena-only `MirToIr`. Zero direct `type_context.lookup()` calls allowed in mir_to_ir.rs.

**Owner:** Architecture Team

**Layer:** MIR → IR Conversion

**Depends On:**
- INV-14 — Canonical Type Identity
- INV-15 — TypeInterner Is Deleted
- ADR-016 — Canonical Type System

**Protects:**
- Canonical Type Flow — arena is SSOT for type resolution
- Single resolution path — no dual type_context/arena confusion

**Related Tests:**
- `typed_mir_arena_threaded` — asserts MirToIr carries `&'a SemanticArena`
- `typed_mir_resolve_helper_exists` — asserts `resolve_shahin_type()` exists and calls arena
- `typed_mir_arena_first_resolution` — asserts zero direct `type_context.lookup()` (Phase D: no fallbacks allowed)

**Related ICE:** None

**Status:** Active — Enforced (Static)

**Confidence:** 100% (statically verified by Architecture CI)

**Certification:** Enforced (Architecture CI)

**Violations:** 0

**Last Failure:** None (Phase D completed 2026-07-24 — arena-only, zero fallbacks)

**Affected Features:**
- MIR to IR conversion
- LLVM IR generation
- Type resolution in IR generation

---

### INV-TM2: Typed MIR — Type Consistency Validation

**Description:** Every `TypeId` carried on `Operand` and `Rvalue` variants must be consistent with the `LocalDecl` type of the local variable being assigned or read. Specifically: (a) `rvalue_type_id(rvalue)` must equal `locals[place.local].ty` for every `Assign(place, rvalue)` instruction; (b) `operand_type_id(op)` must equal `locals[local].ty` for every `Copy`/`Move` operand that references a local. TypeId(0) is treated as "unresolved placeholder" and skipped. Validated at runtime by `check_type_consistency()` in `mir_validator.rs`.

**Owner:** Architecture Team

**Layer:** MIR Validation

**Depends On:**
- INV-TM1 — Arena-First Type Resolution
- ADR-016 — Canonical Type System

**Protects:**
- Type correctness in MIR — all typed MIR operands carry the right TypeId
- Phase C correctness — TypeId(0) placeholders replaced with real types

**Related Tests:**
- `typed_mir_type_consistency_validator_exists` — asserts `check_type_consistency()` exists and is wired into `validate_mir_function`
- `typed_mir_type_extraction_helpers_exist` — asserts `operand_type_id()` and `rvalue_type_id()` exist in `mir.rs`

**Related ICE:** None

**Status:** Active — Enforced (Static + Runtime)

**Confidence:** 100% (statically verified by Architecture CI + runtime validated by MIR validator)

**Certification:** Enforced (Architecture CI + MIR Validator)

**Violations:** 0

**Last Failure:** None (Phase C completed 2026-07-24 — TypeId on all Operand/Rvalue variants)

**Affected Features:**
- MIR type correctness
- MIR to IR conversion
- LLVM IR type generation

---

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

INV-05 (Single Channel) ← Campaign 1+2
        ↓
INV-06 (Append/Replace Only)
        ↓
INV-07 (No Mutation Outside Arena API)
        ↓
INV-08 (No Storage Exposure) ← 4 known violations tracked
        ↓
INV-09 (Canonical Representation)
        ↓
INV-10 (Canonical Type Identity — Single Allocation)
        ↓
INV-11 (No Type Reconstruction)
        ↓
INV-12 (Registration Queues Are Transient)
        ↓
INV-13 (Ephemeral Queues Are Never Persistent)

INV-14 (Canonical Public Type Identity) ← ADR-013
INV-15 (TypeInterner Is Deleted) ← ADR-016, Campaign 2 A2.4
INV-TM1 (Typed MIR: Arena-First Resolution) ← Phase B, Campaign 3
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
| INV-05 | ADR-005 | Runtime KPI | None | 90% | Active |
| INV-06 | ADR-006 | Runtime audit | None | 100% | Active |
| INV-07 | ADR-007 | Static audit | None | 100% | Active |
| INV-08 | ADR-008 | inv08_no_direct_node_types_access | None | 100% | Enforced |
| INV-09 | ADR-016 | canonical_type_flow_kpi | None | 90% | Transitional |
| INV-10 | ADR-013, ADR-016 | a22, a236 | None | 95% | Enforced |
| INV-11 | ADR-013, ADR-016 | canonical_type_flow_kpi | None | 95% | Enforced |
| INV-12 | ADR-015 | inv12_pending_structs_flushed | None | 100% | Enforced |
| INV-13 | INV-12 | inv13_registration_queues_are_ephemeral | None | 100% | Enforced |
| INV-14 | ADR-013 | inv14_canonical_public_type_identity, inv14_mir_typeid_not_pub | None | 100% | Enforced |
| INV-15 | ADR-016 | inv15_typeinterner_is_query_facade | None | 100% | Enforced |
| INV-TM1 | ADR-016 | typed_mir_arena_threaded, typed_mir_resolve_helper_exists, typed_mir_arena_first_resolution | None | 100% | Enforced |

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

### Phase E: AstToMir TypeContext Elimination — Exit Criteria

| Phase | Goal | Exit Criteria |
|-------|------|---------------|
| **E0** | Infrastructure | ✅ Done — SemanticArena primitive helpers built. INV-TM4 CI guard. |
| **E1** | Primitive allocation | Primitive `intern_type()` calls in ast_to_mir.rs = 0. Primitive lookups = SemanticArena only. INV-TM4 test passes with count=0. |
| **E2** | Composite allocation | Composite `intern_type()` calls → arena helpers. `function_return_types` / `struct_definitions` map to arena TypeIds. |
| **E3** | lookup() migration | All `type_context.lookup()` → `semantic.arena().lookup_type()`. |
| **E4** | Dynamic type calls | Handle `intern_type_from_ast()`, `lookup()`, dynamic kind-based. |
| **E5** | Delete TypeContext | `type_context` field removed from AstToMir. `TypeContext` dead in ast_to_mir.rs. |

**E0.5a Baseline (2026-07-24):**
- Number: 69, Boolean: 6, Str: 3, Float: 2, Unknown: 2 → **82 total**
- 81 via `self.type_context.intern_type(...)`, 1 via `self.type_context_mut().intern_type(...)`

---

- v2.4 (2026-07-24): Phase E0.5 — INV-TM4 CI guard added (source-code scanner: counts primitive intern_type calls, gates baseline regression). 33/33 Architecture CI.

- v2.3 (2026-07-24): Typed MIR Phase D — TypeContext removed from MirToIr struct. Arena-only resolution. generate_ir_from_mir() bridge. 30 callers updated across 10 files. Zero type_context fallbacks in mir_to_ir.rs. 718/718 + 30/30 Architecture CI.
- v2.2 (2026-07-23): Typed MIR Phase B — SemanticArena threaded into mir_to_ir.rs. resolve_shahin_type() helper (arena-first, type_context fallback). 40 callers updated. 3 Architecture CI tests for INV-TM1. type_context usages reduced 16→6.
- v2.1 (2026-07-23): INV-08 migration complete — 0 violations. All `node_type_ids` direct access eliminated. Added `iter_node_type_ids()` API. OwnershipPass field renamed to `type_id_map`.
- v2.0 (2026-07-23): Campaign 2 (Canonical Type System) complete — Architecture Freeze v1.0. Added INV-05 through INV-15. TypeInterner deleted. Zero Allocation Proof achieved. 718/718 unit tests + 27/27 Architecture CI.
- v1.0 (2026-07-19): Initial Invariant Registry with INV-S1, INV-S2, INV-M1, INV-L1
