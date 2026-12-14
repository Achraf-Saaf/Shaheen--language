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
- ~~ShahinType exists as legacy fallback in `type_context.rs`~~ — **RESOLVED**: `type_context.rs` deleted in Phase F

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

**Description:** No public API may expose implementation-specific TypeId types (`semantic_arena::TypeId` or `mir::TypeId`). All inter-module communication must use `CompilerTypeId` (defined in `type_id.rs` as `= crate::semantic_arena::TypeId`). Allowed files: `type_id.rs`, `semantic_arena.rs`, `mir.rs` (`pub(crate)` re-export). `mir::TypeId` re-export must be `pub(crate)`, not `pub`.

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

**Description:** `TypeInterner` struct no longer exists. `type_context.rs` has been fully deleted (Phase F). All type identity flows from SemanticArena. The canonical path (ArenaToMir) uses `semantic_arena::TypeId` directly via `mir_type_id_of()` (identity function) and `find_type_id_by_kind()`. `TypeContext` module is entirely eliminated.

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

### INV-16: Canonical Type Identity Authority

**Description:** The SemanticArena is the sole authority allowed to create, allocate, or own compiler type identities (CompilerTypeId). No other compiler phase, module, or data structure may synthesize, recreate, renumber, duplicate, or independently allocate type identities. Every CompilerTypeId visible anywhere in the compiler — in MIR, NLL, Borrow Checker, Drop Elaboration, LLVM codegen, optimizer, or any future pass — must originate from SemanticArena exactly once.

**Owner:** Architecture Team

**Layer:** Architecture — Universal

**Depends On:**
- ADR-016 — Canonical Type System
- ADR-017 — Translation Layers Never Own Semantic Knowledge
- INV-10 — Canonical Type Identity — Single Allocation
- INV-11 — No Type Reconstruction

**Protects:**
- Single Type Identity Universe — no competing identity allocation sites
- Producer/Owner pattern — SemanticArena is the only Producer and Owner of type identities
- All downstream passes read a single, consistent identity space
- Enables safe evolution of Generics, Borrow Checker, Trait Solver, Self-hosting

**Forbidden Patterns:**
```
TypeContext::intern_type()        ← FORBIDDEN (write path)
AstToMir::intern_type()           ← FORBIDDEN (write path)
ArenaToMir::intern_type()         ← FORBIDDEN (write path)
map_semantic_type()                ← FORBIDDEN (identity reconstruction)
new TypeId(...)                    ← FORBIDDEN (synthesis)
duplicate registries               ← FORBIDDEN (parallel arenas)
```

**Allowed Patterns:**
```
SemanticArena::intern_type()      ← THE ONLY WRITE PATH
SemanticArena::intern_shahin_type() ← THE ONLY WRITE PATH

CompilerTypeId flowing TO:
  ├── MIR (LocalDecl.ty, Operand types, Rvalue types)
  ├── NLL (region analysis)
  ├── Borrow Checker
  ├── Drop Elaboration
  ├── LLVM codegen
  └── All future passes

CompilerTypeId flowing FROM:
  └── SemanticArena (queries: type_of, lookup_type_id_by_name, etc.)
```

**Lowering-Derived Types:** Some types are created during MIR lowering (Ref, Array, Pointer wrapping) that have no semantic analysis counterpart. These follow the SAME rule: they must be registered in SemanticArena via `intern_shahin_type()`, never in a parallel arena. SemanticArena is a superset — it contains both semantic-analysis types AND lowering-derived types.

**E3 Migration Phases (Legacy Backend Counter):**

| Phase | Target | Current | Goal |
|-------|--------|---------|------|
| **Phase 1: Type Creation** | `intern_type()` call sites | ~55 | **0** |
| **Phase 2: Type Lookup** | `type_context.lookup()` / `types()` | ~30 | **0** |
| **Phase 3: Metadata Queries** | `struct_fields()` / `enum_variants()` etc. | ~5 | **0** |

**Priority:** Phase 1 (creation) must reach 0 before Phase 2 or 3 begin. Creation is the authority boundary. Lookup and queries are reading, which can migrate safely after creation is canonicalized.

**Related Tests:**
- `inv16_canonical_type_identity_authority` — scans for forbidden `intern_type` patterns outside SemanticArena
- `inv16_no_typecontext_intern` — asserts `TypeContext::intern_type()` has zero production call sites
- `inv16_single_allocation_proof` — asserts all TypeIds in MIR trace back to SemanticArena allocation

**Related ICE:** None

**Status:** Active — Enforcement In Progress (E3.1)

**Confidence:** 0% (migration not yet started — 87 TypeContext entry points remain)

**Certification:** Pending E3 completion

**Violations:** 87 (55 creation + 30 lookup + 2 metadata in production code)

**Last Failure:** Ongoing (E3.0 audit completed 2026-07-25)

**Affected Features:**
- Type system core — ALL of it
- MIR lowering (both ast_to_mir and arena_to_mir)
- NLL analysis
- Drop elaboration
- Borrow checking
- LLVM codegen (mitigated by bridge import)
- All future passes

**Notes:**
- This invariant generalizes beyond TypeId. The same Producer/Owner pattern will apply to all compiler identities: StructId, FunctionId, TraitId, GenericId, LifetimeId, RegionId, ModuleId, SymbolId. See ADR-018 (Canonical Identity Architecture) for the general principle.
- The 19 dead TypeContext lookups in `arena_to_mir.rs` are annotated as `// INV-16: Legacy Backend — Pending Removal` and will be deleted in bulk after creation migration completes.

---

## INV-17: Composite Identity Staged Registration

**Statement:** A composite identity shall be fully registered in staged order before its internal graph may be traversed.

**Severity:** HIGH

**Rationale:** When registering composite types (structs, enums, traits, modules), all component identities must already exist in the arena. This prevents:
- Forward reference errors ("unknown type")
- Late registration corruption
- Recursive allocation failure
- Duplicate recursive registration conflicts

**Scope:** All composite identity types:
- Struct (fields reference other types)
- Enum (variants reference other types)
- Trait (methods reference other types)
- Generic (type parameters reference other types)
- Module (contains other identities)

**Registration State:**

```rust
/// Lifecycle of a composite identity registration.
/// Each transition is atomic — no state is visible until the
/// transition completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RegistrationState {
    /// Name registered in symbol table.
    /// Identity is NOT yet accessible.
    Declared,

    /// Identity assigned (TypeId/StructId/etc.).
    /// ID is stable, but components are NOT yet registered.
    Frozen,

    /// Fields/variants/components registered.
    /// Internal structure is complete, but relationships are NOT yet linked.
    Defined,

    /// Implements, extends, contains relationships registered.
    /// Full graph is complete.
    Linked,

    /// Ready for full query (lookup, field access, relationship traversal).
    /// Only this state permits full semantic analysis.
    Ready,
}
```

**Registration Barrier:**

Each transition is gated by a barrier. The system MUST enforce that the previous stage is complete before proceeding:

```
Names Registered
        │
        ▼
──────── BARRIER ────────
        │
Freeze IDs
        │
        ▼
──────── BARRIER ────────
        │
Register Fields/Components
        │
        ▼
──────── BARRIER ────────
        │
Register Relationships
        │
        ▼
──────── BARRIER ────────
        │
        Ready
```

**Violation Definition:**
- Accessing fields before `Frozen` → VIOLATION of INV-17
- Registering relationships before `Defined` → VIOLATION of INV-17
- Any query before `Ready` → VIOLATION of INV-17

**Two-Pass Registration (Circular References):**

For mutually referencing types (e.g., `struct A { b: B }` / `struct B { a: A }`):

```
Pass 1: Declare all names → Freeze all IDs
Pass 2: Register all fields/relationships
```

This ensures all identities exist (Frozen) before any internal graph traversal (Fields/Relationships).

**Validation:**
```rust
fn validate_composite_registration(
    arena: &SemanticArena,
    composite_id: CompositeId,
    expected_state: RegistrationState,
) -> bool {
    arena.registration_state(composite_id) >= expected_state
}
```

**Violations to Detect:**
- `lookup unknown id` — component not registered before use
- `late registration` — component registered after reference
- `recursive allocation` — cycle without proper ordering
- `duplicate recursive registration` — multiple attempts to register same cycle
- `premature field access` — reading fields before Frozen
- `premature relationship traversal` — following implements/extends before Linked

**Trigger:** Code inspection — any new composite identity type (struct, enum, trait, generic) must validate this invariant.

**Resolution:** Use proper registration order with barriers. For circular references, use two-pass registration: first pass declares names and freezes IDs, second pass registers fields and relationships.

---

### INV-SP1: Ranking Happens Only After Filtering

**Description:** Candidate ranking must occur only after filtering (unification + bound checking) is complete. No ranking decision may be made before a candidate has passed the filtering stage. This ensures that ranking operates only on valid candidates that can actually match the concrete type.

**Owner:** Trait System Team

**Layer:** Trait Resolution — Specialization

**Depends On:**
- I9.3 — Generic Matching (unification)
- I9.3 — Bound Checking
- I9.4.1 — Bound Checker Integration

**Protects:**
- Correct specialization decisions — ranking only considers viable candidates
- INV-SP2 — ensures ranking operates on a stable candidate set
- I9.4.3 — Partial Order Ranking correctness

**Related SPEC:**
- SPEC-010: Trait Bounds
- SPEC-009: Generic Types

**Related Tests:**
- `test_i9_4_2_bound_rejection` — candidates with unsatisfied bounds are filtered out before ranking
- `test_i9_4_2_generic_beats_default` — ranking operates only on filtered candidates
- I9.4.3 tests — ranking assumes candidates have passed filtering

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I9.4.3 implementation enforces this)

**Affected Features:**
- Trait specialization
- Generic impl resolution
- Candidate ranking

---

### INV-SP2: No Storage Order Affects Winner

**Description:** The winner of candidate selection must not be influenced by storage order, Vec index, or any implementation detail of candidate storage. Ranking must be purely based on candidate properties (rank, bounds specificity, pattern specificity). This ensures D8 (determinism) — results are consistent regardless of how candidates are stored or ordered.

**Owner:** Trait System Team

**Layer:** Trait Resolution — Specialization

**Depends On:**
- INV-SP1 — Ranking happens only after filtering
- I9.4.2 — Composite Candidate Provider (order-agnostic)
- I9.4.3 — Partial Order Ranking

**Protects:**
- D8 (Determinism) — same result regardless of storage order
- I9.4.3 — partial order correctness
- INV-SP4 — ambiguity detection is reliable

**Related SPEC:**
- D8: Determinism
- SPEC-009: Generic Types

**Related Tests:**
- `test_i9_4_2_determinism` — provider order does not affect winner
- `test_i9_5_3_determinism_stress` — 6 permutations produce same winner
- `test_i9_4_3_no_hidden_tie_breaker` — declared_at field does not affect ranking

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I9.4.2 + I9.4.3 enforce this)

**Affected Features:**
- Trait specialization
- Candidate ranking
- Determinism guarantees

---

### INV-SP3: MIR Consumes Selected Specialization Only

**Description:** MIR lowering must consume only the final selected specialization (winner from ranking). No re-selection, re-ranking, or re-lookup of impl candidates may occur during MIR lowering. The selected candidate's substitution map must be passed through to monomorphization without modification or re-computation.

**Owner:** Trait System Team

**Layer:** MIR Generation — Specialization Integration

**Depends On:**
- INV-SP1 — Ranking happens only after filtering
- INV-SP2 — No storage order affects winner
- I9.4.4 — MIR Integration

**Protects:**
- Single dispatch decision — no re-selection after ranking
- Substitution preservation — T = Number, N = 8 carried through
- I9.4.4 — MIR integration correctness

**Related SPEC:**
- SPEC-006: MIR Structure
- SPEC-007: Lowering

**Related Tests:**
- `test_i9_4_4_winner_reaches_mir` — selected candidate reaches MIR
- `test_i9_4_4_substitution_preservation` — T = Text preserved
- `test_i9_4_4_const_generic_preservation` — N = 8 preserved

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I9.4.4 implementation enforces this)

**Affected Features:**
- MIR lowering
- Monomorphization
- Trait method dispatch

---

### INV-SP4: Ambiguity Is Explicit Failure

**Description:** When multiple candidates are equally specific (same rank, no dominance relation in partial order), the system must explicitly fail with `Ambiguous` error. No hidden tie-breakers (storage order, Vec index, declared_at, source order) may be used to select a winner. Ambiguity must be reported as a clear error to the user.

**Owner:** Trait System Team

**Layer:** Trait Resolution — Specialization

**Depends On:**
- INV-SP1 — Ranking happens only after filtering
- INV-SP2 — No storage order affects winner
- I9.4.3 — Partial Order Ranking

**Protects:**
- Correct error reporting — users know when specialization is ambiguous
- INV-SP2 — ensures no hidden tie-breakers are used
- I9.4.3 — partial order correctness

**Related SPEC:**
- D8: Determinism
- SPEC-009: Generic Types

**Related Tests:**
- `test_i9_4_3_incomparable_bounds` — incomparable bounds result in Ambiguous
- `test_i9_4_3_deterministic_ambiguity` — ambiguity is consistent regardless of order
- `test_i9_5_4_array_of_array` — multiple same-rank candidates result in Ambiguous

**Related ICE:** None

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I9.4.3 implementation enforces this)

**Affected Features:**
- Trait specialization
- Error reporting
- Coherence validation

---

### INV-DO1: Trait Objects Never Participate in Static Specialization

**Description:** Trait objects (`dyn Trait`) must never participate in static trait specialization (I9). When a type is a trait object, the dispatch mechanism is dynamic (vtable lookup at runtime), not static (compile-time specialization). The I9 specialization system must explicitly reject trait object types from candidate collection, unification, and ranking. This ensures the two dispatch paths remain separate:
- Static dispatch: Concrete type → I9 specialization → direct function call
- Dynamic dispatch: `dyn Trait` → vtable lookup → indirect function call

**Owner:** Trait System Team

**Layer:** Trait Resolution — Specialization Filtering

**Depends On:**
- I10.1 — Trait Object Design (ShahinType::TraitObject, ArenaTypeKind::TraitObject)
- I9.4.1 — Candidate Collection

**Protects:**
- Dispatch path separation — static vs dynamic remain distinct
- I9 correctness — specialization only applies to concrete types
- I10 correctness — trait objects always use vtable dispatch
- INV-SP1 through INV-SP4 — specialization invariants apply only to static dispatch

**Related SPEC:**
- ADR-023 — Trait Object and Dynamic Dispatch Architecture
- SPEC-009: Generic Types

**Related Tests:**
- `test_dyn_trait_syntax` — parser accepts `dyn Trait` syntax
- `test_dyn_trait_function_parameter` — function parameters accept `dyn Trait`
- Future I10.2 tests — object safety checker rejects unsafe trait objects

**Related ICE:** None (I10.2 will add ICE for trait object in specialization)

**Status:** Active — Enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I10.1 implementation establishes type representation; I10.2 will enforce filtering)

**Affected Features:**
- Trait specialization (I9)
- Trait objects (I10)
- Method dispatch

---

### INV-VT1: VTable Layout is Deterministic

**Description:** The VTable layout for a given trait must be identical across all compilations. The order of function pointers in the VTable must match the declaration order of methods in the trait definition, not any internal HashMap ordering or implementation detail. This ensures ABI stability and cross-version compatibility for trait objects.

**Owner:** Trait System Team

**Layer:** VTable Generation (I10.3)

**Depends On:**
- I10.1 — Trait Object Type Representation
- I10.2 — Object Safety Checker

**Protects:**
- ABI stability — same trait produces same VTable layout
- Cross-version compatibility — trait objects work across compiler versions
- INV-DO1 — ensures VTable dispatch is separate from static specialization
- I10.4 — VirtualCall variant in MIR

**Related SPEC:**
- ADR-023 — Trait Object and Dynamic Dispatch Architecture
- vtable-abi.md — VTable ABI Specification

**Related Tests:**
- `test_vtable_layout_deterministic` — same trait produces same layout
- `test_vtable_method_order_matches_declaration` — order matches trait definition
- `test_vtable_hashmap_independence` — layout independent of internal ordering
- `test_vtable_method_removal_no_preceding_change` — removing method doesn't affect earlier methods

**Related ICE:** None (I10.3 will add ICE for VTable layout violations)

**Status:** Active — To be enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I10.3 implementation will enforce this)

**Affected Features:**
- VTable generation
- Dynamic dispatch
- Trait object ABI
- Cross-version compatibility

---

### INV-VC1: VirtualCall Never Re-enters Specialization

**Description:** VirtualCall (dynamic dispatch via trait object) must never re-enter the static trait specialization pipeline (I9). VirtualCall consumes a pre-generated VTable and performs an indirect function call. It must not trigger Candidate Collection, Unification, Ranking, or Selection. This ensures the separation between compile-time static dispatch (I9) and runtime dynamic dispatch (I10) remains strict and prevents infinite loops or incorrect dispatch behavior.

**Owner:** Trait System Team

**Layer:** MIR Generation — VirtualCall (I10.4)

**Depends On:**
- I10.1 — Trait Object Type Representation
- I10.2 — Object Safety Checker
- I10.3 — VTable Generation
- INV-DO1 — Trait Objects Never Participate in Static Specialization
- INV-VT1 — VTable Layout is Deterministic

**Protects:**
- Dispatch path separation — static vs dynamic remain distinct
- I9 correctness — specialization pipeline not polluted by dynamic calls
- I10 correctness — VirtualCall always uses VTable, never re-specializes
- INV-SP1 through INV-SP4 — specialization invariants apply only to static dispatch
- INV-DO1 — ensures trait objects bypass specialization entirely

**Related SPEC:**
- ADR-023 — Trait Object and Dynamic Dispatch Architecture
- vtable-abi.md — VTable ABI Specification

**Related Tests:**
- `test_virtualcall_no_specialization` — VirtualCall doesn't trigger I9 pipeline
- `test_virtualcall_uses_vtable` — VirtualCall loads function from VTable
- `test_virtualcall_indirect_call` — VirtualCall performs indirect call

**Related ICE:** None (I10.4 will add ICE for VirtualCall re-entering specialization)

**Status:** Active — To be enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I10.4 implementation will enforce this)

**Affected Features:**
- VirtualCall MIR variant
- Dynamic dispatch
- Trait object method calls
- MIR lowering to IR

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
INV-16 (Canonical Type Identity Authority) ← ADR-017, E3.1
INV-17 (Composite Identity Staged Registration) ← E3.2-B prerequisite
INV-TM1 (Typed MIR: Arena-First Resolution) ← Phase B, Campaign 3
INV-SP1 (Ranking Happens Only After Filtering) ← I9.4.3
INV-SP2 (No Storage Order Affects Winner) ← I9.4.2, I9.4.3
INV-SP3 (MIR Consumes Selected Specialization Only) ← I9.4.4
INV-SP4 (Ambiguity Is Explicit Failure) ← I9.4.3
INV-DO1 (Trait Objects Never Participate in Static Specialization) ← I10.1
INV-VT1 (VTable Layout is Deterministic) ← I10.3
INV-VC1 (VirtualCall Never Re-enters Specialization) ← I10.4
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

### Phase E: TypeContext Elimination — Exit Criteria

| Phase | Goal | Exit Criteria |
|-------|------|---------------|
| **E0** | Infrastructure | ✅ Done — SemanticArena primitive helpers built. INV-TM4 CI guard. |
| **E1** | Primitive allocation | ✅ Done — Primitive `intern_type()` reduced 82→9 (pre-registration only). SemanticArena threaded into AstToMir. |
| **E2** | Dependency injection + Facade | ✅ Done — E2.1: InternPool threaded. E2.2: Facade layer. E2.3: Mechanical replacement. |
| **E3.0** | Identity Audit | ✅ Done — Complete audit of 87 TypeContext entry points. Three-phase plan defined. |
| **E3.1** | INV-16: Canonical Identity Rule | ✅ Done — INV-16 written. ADR-018 (Constitutional) written. |
| **E3.2-A** | Primitive Creation Authority | ✅ Exit Criteria: |
| | | **Functional:** All primitives created in SemanticArena only. AstToMir cannot create Primitive TypeId. No Primitive TypeId born from TypeContext. |
| | | **Architectural:** Producer = SemanticArena. Owner = SemanticArena. INV-16 holds. ADR-018 Checklist complete. |
| | | **Metrics:** Primitive Creation: 9→0. Legacy Backend: 55→46. Type Allocation Counter: 0. |
| **E3.2-B** | Canonical Composite Registration (~22→0) | **Prerequisite:** INV-17 written. **Goal:** Canonical Composite Registration with staged barriers (Declared→Frozen→Defined→Linked→Ready). **Behavioral Criteria:** (1) Each Struct gets exactly one StructId + TypeId via `begin_composite_registration`. (2) No ID reallocation for mutual references. (3) Fields cannot be read before `Defined`. (4) All Struct TypeId creation through SemanticArena only. (5) Any consumer querying before `Ready` triggers INV-17 violation. **Numerical:** Milestone: 55→40. |
| **E3.2-C** | Enum Registration (~3→0) | `init_enum_types` + all Enum `intern_type()` → SemanticArena. Milestone: 40→25. |
| **E3.2-D** | Ref/Pointer/Array (~11→0) | All Ref, Pointer, Array `intern_type()` → SemanticArena. Milestone: 25→10. |
| **E3.2-E** | Dynamic Types (~10→0) | Remaining dynamic types (Generic, Function, return types, closures) → SemanticArena. Milestone: 10→0. |
| **E3.2-F** | Delete Creation Backend | ✅ Done — `type_context.intern_type()` call sites in AstToMir: 0. CI guard: 0 allowed. `intern_type()` now routes entirely through SA. |
| **E3.3** | TypeContext Shadow Elimination | ✅ Done — NLL, Drop Elaboration, Borrow Checker migrated to SA+Pool. `pool` field in AstToMir is now required (non-optional). `intern_shahin_type` dedup prevents Ready→Frozen re-registration. TC fallback removed from all shadow dependencies. 718/718 + 33/33. |
| **E3.4** | Metadata (5→0) | ✅ Done — 9 direct TC writes → SA facade. 4 direct TC reads → type_of(). 8 self.types() reads → SA queries. type_context() and types() accessors removed. TC fallback retained in facade reads only (needed when intern_shahin_type fails for un-interned symbols). 718/718 + 33/33. |
| **E4** | Delete TypeContext from AstToMir | ✅ Done — `type_context` field removed from AstToMir. `pool` changed to `&mut InternPool` (intern_shahin_type now always succeeds via `pool.intern()`). `generate_mir_from_program` returns `(Vec<MirFunction>, DiagnosticCollector)` — no more TypeContext. `intern_shahin_type` rewritten to use `pool.intern()` (always succeeds). All facade reads/writes go through SA only. `arena_to_mir.rs` retains its own separate TC (not part of this migration). 718/718 + 33/33. |
| **Phase F** | Final TypeContext Deletion | ✅ Done — `type_context.rs` DELETED. `arena_to_mir.rs` migrated to SemanticArena (19 dead reads replaced). `lib.rs` and `main.rs` module declarations removed. Architecture tests updated. 713/713 + 33/33 (5 TypeContext unit tests removed). TypeContext is ENTIRELY ELIMINATED from the codebase. |

**E0.5a Baseline (2026-07-24):**
- Number: 69, Boolean: 6, Str: 3, Float: 2, Unknown: 2 → **82 total**
- 81 via `self.type_context.intern_type(...)`, 1 via `self.type_context_mut().intern_type(...)`

---

- v2.18 (2026-07-25): Phase G — ADR-019 Complete. InternPool OWNED by SemanticArena. `pool: InternPool` field added as owned. `pool()` / `pool_mut()` / `set_pool()` / `take_pool()` accessors. Removed `pool` parameter from ~30 function signatures across SA, borrow_check, drop_elaboration, mir_to_ir, arena_to_mir, ast_to_mir, nll, semantic. Only `convert.rs` retains `pool: &mut InternPool` (pre-semantic pipeline). Zero dual-passing. 713/713 + 33/33.
- v2.17 (2026-07-25): Phase F — TypeContext DELETED COMPLETELY. `type_context.rs` removed. `arena_to_mir.rs` migrated to SemanticArena (19 reads replaced). `lib.rs` and `main.rs` module declarations removed. Architecture tests updated. 713/713 + 33/33 (5 TypeContext unit tests removed).
- v2.16 (2026-07-25): E4 — TypeContext DELETED from AstToMir. `type_context: TypeContext` field removed. `pool` changed to `&mut InternPool`. `intern_shahin_type` rewritten with `pool.intern()` (always succeeds). `generate_mir_from_program` no longer returns TypeContext. All facade methods SA-only. TC fallback eliminated. `type_context()` and `types()` accessors removed. 718/718 + 33/33.
- v2.15 (2026-07-25): E3.4 — TypeContext reads eliminated from AstToMir. 9 direct writes → SA facade. 4 direct reads → type_of(). 8 self.types() reads → SA queries. type_context() and types() accessors removed. TC fallback retained only in facade read methods. 718/718 + 33/33.
- v2.14 (2026-07-25): E3.3 — TypeContext Shadow Elimination. NLL, Drop Elaboration, Borrow Checker fully migrated to SemanticArena+InternPool. `pool` in AstToMir changed from `Option<&InternPool>` to `&InternPool` (required). `intern_shahin_type` dedup prevents Ready→Frozen re-registration during closure compilation. All 3 drop_elaboration tests updated to use SA registration. 718/718 + 33/33.
- v2.13 (2026-07-25): E3.2-D/E — All composite types (Ref/Pointer/Array/Optional/Function/Future/Dynamic) route through transaction API. SA Authority ~100%. E3.2-F partially blocked (TC fallback for un-interned symbols via pool.lookup). 718/718 + 33/33.
- v2.12 (2026-07-25): E3.2-C — Enum Registration complete. All enum creation routes through transaction API (begin_composite_registration + commit_composite). Identity Authority Coverage: ~62%. 718/718 + 33/33.
- v2.11 (2026-07-25): State Machine hardened — transition_state() now private with closed transition table (only Declared→Frozen→Defined→Linked→Ready). Identity Integrity KPI added. E3.2-B renamed to "Canonical Composite Registration". 718/718 + 33/33.
- v2.10 (2026-07-25): Identity State Machine — RegistrationState enum in code (Declared→Frozen→Defined→Linked→Ready). Transaction API (begin/freeze/define/link/ready/commit). Identity Completeness KPI. ADR-018 Rule 9 (Identity Independence). 718/718 + 33/33.
- v2.9 (2026-07-25): INV-17 upgraded — Registration Barrier concept, expanded statement (internal graph traversal), Registration State enum (Declared→Frozen→Defined→Linked→Ready). Dashboard updated with Migration Metrics. E3.2-B exit criteria now behavioral.
- v2.8 (2026-07-25): E3.2-A — Primitive Type Creation Authority transferred to SemanticArena. Facade `intern_type()` routes primitives through `intern_shahin_type()`. TC retains shadow copy for NLL/drop backward compat. Identity Authority Coverage: Primitive 0%→40%. Legacy Backend: 55→46 creation sites. 718/718 + 33/33.
- v2.7 (2026-07-25): E3.2-A — Primitive Type Creation Authority transferred to SemanticArena. Facade `intern_type()` routes primitives through `intern_shahin_type()`. TC retains shadow copy for NLL/drop backward compat. Identity Authority Coverage: Primitive 0%→40%. Legacy Backend: 55→46 creation sites. 718/718 + 33/33.
- v2.6 (2026-07-25): E3.0 Identity Audit + INV-16 — INV-16 (Canonical Type Identity Authority) written. Complete audit: 87 TypeContext entry points cataloged (55 creation, 30 lookup, 2 metadata). Three-phase migration plan defined. 718/718 + 33/33 Architecture CI.
- v2.5 (2026-07-24): Phase E2.1 — InternPool threaded into AstToMir (DI only). ADR-017 written. 718/718 + 33/33 Architecture CI.
- v2.4 (2026-07-24): Phase E0.5 — INV-TM4 CI guard added (source-code scanner: counts primitive intern_type calls, gates baseline regression). 33/33 Architecture CI.

- v2.3 (2026-07-24): Typed MIR Phase D — TypeContext removed from MirToIr struct. Arena-only resolution. generate_ir_from_mir() bridge. 30 callers updated across 10 files. Zero type_context fallbacks in mir_to_ir.rs. 718/718 + 30/30 Architecture CI.
- v2.2 (2026-07-23): Typed MIR Phase B — SemanticArena threaded into mir_to_ir.rs. resolve_shahin_type() helper (arena-first, type_context fallback). 40 callers updated. 3 Architecture CI tests for INV-TM1. type_context usages reduced 16→6.
- v2.1 (2026-07-23): INV-08 migration complete — 0 violations. All `node_type_ids` direct access eliminated. Added `iter_node_type_ids()` API. OwnershipPass field renamed to `type_id_map`.
- v2.0 (2026-07-23): Campaign 2 (Canonical Type System) complete — Architecture Freeze v1.0. Added INV-05 through INV-15. TypeInterner deleted. Zero Allocation Proof achieved. 718/718 unit tests + 27/27 Architecture CI.
- v1.0 (2026-07-19): Initial Invariant Registry with INV-S1, INV-S2, INV-M1, INV-L1

---

### INV-CG1 (I-043): No stage drops ConstExpr to None

**Statement:** No conversion stage may drop `Option<ConstExpr>` to `None` unless the array is dynamic by origin (no fixed size in source). Every conversion function (`shahin_type_to_kind`, `shahin_type_to_type_id_readonly`, `intern_shahin_type`, `shahin_type_to_type_id`, `type_id_to_shahin_type`, `map_semantic_type`) must carry the `size` field through.

**Severity:** HIGH

**Rationale:** Dropping `ConstExpr` silently converts `Array<T, 8>` to `Array<T>` — a semantic corruption that manifests as incorrect mangling, wrong monomorphization, and undebuggable runtime behavior.

**Scope:** All 6 conversion sites in `semantic_arena.rs` + `arena_to_mir.rs`.

**Violation Definition:** Any match on `ShahinType::Array { .. }` that produces an output without the `size` field, unless preceded by an explicit `is_dynamic_array` guard.

**Related Tests:**
- `test_array_const_expr_preserved_through_shahin_type_to_kind`
- `test_array_const_expr_preserved_through_type_id_readonly`
- `test_array_const_expr_preserved_through_intern_shahin_type`
- `test_array_const_expr_preserved_through_type_id`
- `test_array_const_expr_preserved_through_type_id_to_shahin`
- `test_array_const_expr_preserved_through_map_semantic_type`

**Status:** Active — Enforced ✅ (I7.4.4 implemented all 6 sites)

---

### INV-CG2 (I-044): All specialization through `substitute_const_expr()`

**Statement:** All array size specialization must go through `substitute_const_expr()`. No hand-written parameter-name-to-value replacement outside this function.

**Severity:** HIGH

**Rationale:** A single, tested substitution function ensures consistency. Multiple ad-hoc replacement sites would diverge on edge cases (nested const expr, complex expressions).

**Scope:** `specialize_type()` and any future specialization paths.

**Violation Definition:** A `ConstExpr::Name` being replaced by any function other than `substitute_const_expr()`.

**Related Tests:**
- Call graph analysis: `substitute_const_expr()` is the only function handling `ConstExpr::Name` in the specialization path
- `test_substitute_const_expr_basic` — name replaced by integer
- `test_substitute_const_expr_no_match` — name not in map, preserved as-is

**Status:** Active — Enforced ✅ (I7.4.2 implements this)

---

### INV-CG3 (I-045): Mangling uses specialized ConstExpr

**Statement:** Name mangling must use the specialized (post-substitution) `ConstExpr`, not the unspecialized parameter name. `mangle_const_expr()` must produce deterministic output based solely on the `ConstExpr` variant, never on `Debug`/`Display` formatting.

**Severity:** MEDIUM

**Rationale:** If `Array<int, N>` (with N→8) and `Array<int, 8>` (direct) produce different mangled names, the linker sees two different symbols for the same concrete type.

**Scope:** `mangling.rs` (`mangle_const_expr`, `shahin_type_encoding`).

**Violation Definition:** Mangling produces different output for `Array<int, 8>` when `8` arrives as a substituted `ConstExpr::ConstValue(8)` vs. a direct `ConstExpr::ConstValue(8)`. Mangling output depends on parameter names rather than values.

**Related Tests:**
- `test_mangling_consistency_after_substitution` — same array, before/after substitution, same mangled name
- `test_mangle_const_expr_integer` — deterministic integer encoding
- `test_mangle_const_expr_name` — name preserved (but distinguished from a value)
- `test_mangle_const_expr_unknown` — placeholder encoding
- `test_mangle_const_expr_bool` — boolean encoding

**Status:** Active — Enforced ✅ (I7.4.3 implements deterministic mangling)

---

### INV-CG4 (I-046): TypeId distinguishes arrays by size

**Statement:** `TypeId` must produce distinct identities for `Array<T, 4>`, `Array<T, 8>`, and `Array<T>` (dynamic, no fixed size). The `size` field of `ShahinType::Array` must participate in type interning and type-id computation.

**Severity:** HIGH

**Rationale:** If `Array<int, 4>` and `Array<int, 8>` collapse to the same `TypeId`, monomorphization treats them as interchangeable — selecting the wrong specialization or merging code that must remain distinct.

**Scope:** `SemanticArena::shahin_type_to_type_id`, `SemanticArena::intern_type`, and all interning paths for `ShahinType::Array`.

**Violation Definition:** `intern_shahin_type(Array(Int, Some(ConstValue(4))))` and `intern_shahin_type(Array(Int, Some(ConstValue(8))))` return the same `TypeId`.

**Related Tests:**
- `test_array_sizes_differentiate_type_ids` — `Array<int,4>` ≠ `Array<int,8>` in TypeId space
- `test_array_dynamic_vs_fixed_different_type_ids` — `Array<int>` ≠ `Array<int,8>` in TypeId space
- `test_array_same_size_same_type_id` — `Array<int,4>` == `Array<int,4>` (deterministic)

**Status:** Active — Enforced ✅ (I7.4.4 implements this)
