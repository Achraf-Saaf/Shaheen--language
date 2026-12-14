# I11.0.2 Registry Audit

> Audit of all current registries before migration to canonical identity system.
> This document identifies all `HashMap<String, ...>` usage that needs migration to identity-based keys.

## Purpose

Before migrating registries to use SymbolId/TypeId/TraitId keys, we need a complete inventory of:
- Current registries and their key types
- Migration priority and dependencies
- API compatibility requirements

---

## Registry Inventory

### 1. TraitImplRegistry

**Location:** `src/trait_checker.rs:23`

**Current Type:**
```rust
pub type TraitImplRegistry =
    HashMap<String, HashMap<String, (ImplOrigin, HashMap<String, (Vec<ShahinType>, ShahinType)>)>>;
```

**Structure:** `trait_name → type_name → (origin, method_name → (param_types, return_type))`

**Key Type:** `String` (trait name and type name)

**Migration Target:** `HashMap<TraitId, HashMap<TypeId, ...>>`

**Priority:** **HIGH** (I9 Specialization and I10 Trait Objects depend on this)

**Dependencies:**
- `GenericParamInfo.bounds` (line 49) - currently `Vec<String>`, needs `Vec<TraitId>`
- `check_standard_trait()` - currently takes `&str` trait names

**Usage Points:**
- `semantic.rs` - trait registration and lookup
- `semantic_arena.rs` - trait registration and lookup
- `arena_to_mir.rs` - trait resolution for specialization

---

### 2. Generic Instance Cache

**Location:** `src/arena_to_mir.rs:40`

**Current Type:**
```rust
struct RequiredInstantiation {
    fn_key: String,  // Cache key for dedup
    typevar_map: HashMap<usize, ShahinType>,
    cache_key: String,
}
```

**Key Type:** `String` (function name-based cache key)

**Migration Target:** `FunctionId`-based cache key

**Priority:** MEDIUM (monomorphization optimization)

**Dependencies:**
- Generic function templates need FunctionId

---

### 3. Generic Instance Graph

**Location:** `src/arena_to_mir.rs:63-68`

**Current Type:**
```rust
struct GenericInstanceGraph {
    edges: HashMap<String, Vec<String>>,
    reverse_edges: HashMap<String, Vec<String>>,
}
```

**Key Type:** `String` (cache keys)

**Migration Target:** `FunctionId`-based graph

**Priority:** MEDIUM (dependency tracking for monomorphization)

---

### 4. ShahinType Struct Fields

**Location:** `src/semantic.rs:120-121`

**Current Type:**
```rust
Struct(String, Vec<(String, ShahinType)>),  // struct name, fields
Enum(String, Vec<EnumVariantInfo>),         // enum name, variants
```

**Key Type:** `String` (struct/enum name)

**Migration Target:** `TypeId` for struct/enum identity

**Priority:** HIGH (core type system)

**Dependencies:**
- Type resolution system
- SemanticArena type registry

---

### 5. Trait Object

**Location:** `src/semantic.rs:131`

**Current Type:**
```rust
TraitObject(String),  // dyn Trait
```

**Key Type:** `String` (trait name)

**Migration Target:** `TraitId`

**Priority:** HIGH (I10 Dynamic Dispatch)

---

## Migration Priority Order

### Phase 1: TraitImplRegistry (HIGH)

**Rationale:**
- Clear API boundaries
- Used by I9 (Specialization) and I10 (Dynamic Dispatch)
- Fewer usage points than Type system
- Well-isolated in `trait_checker.rs`

**Migration Steps:**
1. Add `TraitId` type to `symbol_identity.rs`
2. Create compatibility layer: `resolve_trait_name(&str) -> TraitId`
3. Change `TraitImplRegistry` to `HashMap<TraitId, HashMap<TypeId, ...>>`
4. Update `GenericParamInfo.bounds` to `Vec<TraitId>`
5. Update `check_standard_trait()` to accept `TraitId`
6. Update all call sites in semantic.rs and semantic_arena.rs

**Invariants to Verify:**
- INV-MD10: Registries never own identity (TraitId comes from CanonicalSymbolTable)
- INV-MD12: All registries keyed by canonical identities

---

### Phase 2: Type System Registries (HIGH)

**Rationale:**
- Core to the compiler
- ShahinType::Struct/Enum need TypeId
- SemanticArena type registry needs migration

**Migration Steps:**
1. Ensure TypeId is canonical (already per ADR-013)
2. Change `Struct(String, ...)` to `Struct(TypeId, ...)`
3. Change `Enum(String, ...)` to `Enum(TypeId, ...)`
4. Update type resolution to use TypeId

**Invariants to Verify:**
- INV-MD9: Every semantic entity has one canonical identity
- INV-MD13: Type identity is canonical across all stages

---

### Phase 3: Generic System (MEDIUM)

**Rationale:**
- Optimization feature
- Can be migrated after core type system is stable

**Migration Steps:**
1. Change `RequiredInstantiation.fn_key` to `FunctionId`
2. Change `GenericInstanceGraph` to use `FunctionId`
3. Update cache key generation

---

## Compatibility Strategy

### Temporary Compatibility Layer

During migration, maintain a bridge:

```rust
// Temporary compatibility layer (remove after migration complete)
pub trait TraitNameResolver {
    fn resolve_trait_name(&self, name: &str) -> TraitId;
    fn resolve_type_name(&self, name: &str) -> TypeId;
}
```

This allows gradual migration without breaking all call sites at once.

### Phase 1: Add Identity Layer

- CanonicalSymbolTable exists (I11.0. complete ✅)
- Add TraitId, TypeId, FunctionId to symbol_identity.rs
- Implement name resolution functions

### Phase 2: Migrate One Registry

- Start with TraitImplRegistry
- Keep String-based API temporarily
- Add identity-based API alongside
- Update consumers incrementally

### Phase 3: Remove Old API

- Once all consumers migrated
- Remove String-based lookup functions
- Remove compatibility layer

---

## Testing Strategy

### Unit Tests

1. **Identity Uniqueness:** Same trait name → same TraitId
2. **Registry Migration:** String keys → Identity keys produce same results
3. **API Compatibility:** Old and new APIs return identical data

### Integration Tests

1. **Trait Resolution:** I9 Specialization still works after migration
2. **Trait Objects:** I10 Dynamic Dispatch still works after migration
3. **Type System:** All existing type resolution tests pass

### Regression Tests

1. **Golden Tests:** All golden LLVM tests still pass
2. **Cross-Pipeline:** Old and arena pipelines produce identical MIR

---

## Open Questions

1. Should TraitId be a new type or reuse existing TypeId?
   - **Recommendation:** New type - traits and types are different semantic entities

2. Should we migrate all registries at once or incrementally?
   - **Recommendation:** Incrementally - start with TraitImplRegistry

3. How to handle trait bounds in GenericParamInfo during migration?
   - **Recommendation:** Add compatibility layer that accepts both String and TraitId

---

## Related Documents

- `docs/compiler/i11-symbol-identity-rfc.md` - RFC for I11
- `docs/compiler/decisions/ARCHITECTURE_DECISIONS.md` - ADR-023
- `docs/compiler/INVARIANTS.md` - INV-MD1..MD11
