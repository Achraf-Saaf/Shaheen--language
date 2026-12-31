# I11.0.5 Phase 4 - Semantic Identity Audit

**Purpose**: Audit semantic components for string-based lookups to prepare for migration to SymbolId-based resolution (INV-MD28).

**Scope**: semantic.rs, semantic_arena.rs, trait_resolution.rs, arena_to_mir.rs

**Audit Date**: 2026-08-01

---

## Audit Summary

| File | String Lookup Present? | Decision | Priority |
|------|----------------------|----------|----------|
| semantic.rs | Yes - Extensive | Migrate | HIGH |
| semantic_arena.rs | Yes - Extensive | Migrate | HIGH |
| trait_resolution.rs | Yes - Moderate | Migrate | HIGH |
| arena_to_mir.rs | Yes - Extensive | Migrate | HIGH |
| mir.rs | No | OK | N/A |

---

## Detailed Findings

### semantic.rs

**String-based HashMaps Found:**

- `StructOffsetMap = HashMap<String, u64>` (line 241)
- `variables: HashMap<String, Variable>` (line 701)
- `pending_struct_methods: HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` (line 846)
- `instantiated_struct_types: HashMap<String, ShahinType>` (line 854)
- `function_return_types: HashMap<String, ShahinType>` (line 856)
- `var_type_overrides: HashMap<String, ShahinType>` (line 868)
- `custom_destructors: HashMap<String, String>` (line 893)
- `required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>` (line 895)
- `var_local_ids: HashMap<String, LocalId>` (line 909)
- `ref_targets: HashMap<String, String>` (line 914)
- `trait_registry: HashMap<String, TraitInfo>` (via build_trait_registry_map, line 2828)
- Multiple snapshot methods returning HashMap<String, ...>

**Impact:**
- **HIGH**: Core semantic analysis depends on string-based lookups
- **HIGH**: Trait registry uses string keys (violates INV-MD28)
- **HIGH**: Variable tracking uses string keys
- **MEDIUM**: Type instantiation tracking uses string keys

**Migration Strategy:**
1. Replace `HashMap<String, Variable>` with `HashMap<SymbolId, Variable>`
2. Replace `HashMap<String, TraitInfo>` with `HashMap<TraitId, TraitInfo>`
3. Replace `HashMap<String, ShahinType>` with `HashMap<TypeId, ShahinType>`
4. Update all snapshot methods to use SymbolId keys

---

### semantic_arena.rs

**String-based HashMaps Found:**

- `substitution: HashMap<String, String>` (line 122)
- `methods: HashMap<String, (Vec<ShahinType>, ShahinType)>` (line 200)
- `struct_methods: HashMap<SymbolId, HashMap<String, FunctionSignature>>` (line 238) - **Mixed: SymbolId outer, String inner**
- `custom_destructors: HashMap<String, String>` (line 241)
- `trait_registry: HashMap<String, TraitInfo>` (line 244)
- `trait_method_typeids: HashMap<String, Vec<ArenaTraitMethodTypeIds>>` (line 247)
- `trait_impls: HashMap<String, HashMap<String, (ImplOrigin, HashMap<String, ...>)>>` (line 249)
- `trait_impl_typeids: HashMap<String, HashMap<String, HashMap<String, ArenaTraitImplMethod>>>` (line 252)
- `generic_structs: HashMap<String, Vec<GenericParamInfo>>` (line 254)
- `generic_functions: HashMap<String, Vec<GenericParamInfo>>` (line 256)
- `generic_enums: HashMap<String, Vec<GenericParamInfo>>` (line 258)

**Impact:**
- **HIGH**: Arena-based semantic analysis uses string-based trait registry
- **HIGH**: Method signatures use string keys
- **HIGH**: Generic parameter tracking uses string keys
- **HIGH**: Nested HashMap<String, ...> structures (3+ levels deep)

**Migration Strategy:**
1. Replace `HashMap<String, TraitInfo>` with `HashMap<TraitId, TraitInfo>`
2. Replace `HashMap<String, FunctionSignature>` with `HashMap<FunctionId, FunctionSignature>`
3. Replace `HashMap<String, Vec<GenericParamInfo>>` with `HashMap<SymbolId, Vec<GenericParamInfo>>`
4. Flatten nested HashMap<String, ...> structures to use SymbolId keys

---

### trait_resolution.rs

**String-based HashMaps Found:**

- `trait_registry: &'a HashMap<String, TraitInfo>` (lines 18, 43, 57, 77, 105)

**Impact:**
- **HIGH**: Trait resolution depends on string-based trait registry
- **HIGH**: This directly affects I9 (Trait Resolution) integration with I11
- **MEDIUM**: Fewer instances than semantic.rs/semantic_arena.rs

**Migration Strategy:**
1. Change trait_registry reference from `HashMap<String, TraitInfo>` to `HashMap<TraitId, TraitInfo>`
2. Update all trait resolution methods to use TraitId instead of String
3. Update trait_impl lookups to use TypeId instead of String

---

### arena_to_mir.rs

**String-based HashMaps Found:**

- `edges: HashMap<String, Vec<String>>` (line 65)
- `reverse_edges: HashMap<String, Vec<String>>` (line 67)
- `method_return_types: HashMap<String, TypeId>` (line 148)
- `fn_return_types: HashMap<String, TypeId>` (line 150)
- `method_receiver_kinds: HashMap<String, crate::ast::Receiver>` (line 152)
- `generic_fn_templates: HashMap<String, GenericFnTemplate>` (line 159)
- `generic_method_templates: HashMap<String, GenericMethodTemplate>` (line 161)
- `instantiation_cache: HashMap<String, usize>` (line 166)
- `instantiated_struct_types_map: HashMap<String, TypeId>` (line 179)
- `default_trait_mirs: HashMap<String, MirFunction>` (line 185)

**Impact:**
- **HIGH**: MIR generation uses string-based lookups
- **HIGH**: Method tracking uses string keys
- **HIGH**: Generic function templates use string keys
- **MEDIUM**: Dependency graph (edges) uses string keys

**Migration Strategy:**
1. Replace `HashMap<String, TypeId>` with `HashMap<FunctionId, TypeId>`
2. Replace `HashMap<String, GenericFnTemplate>` with `HashMap<FunctionId, GenericFnTemplate>`
3. Replace `HashMap<String, MirFunction>` with `HashMap<FunctionId, MirFunction>`
4. Replace dependency graph edges with ModuleId keys

---

## Migration Priority Order

### Phase 1: Core Identity Migration (HIGH Priority)
1. **trait_resolution.rs**: Migrate trait_registry to TraitId keys
   - Rationale: Smallest scope, direct impact on I9 integration
   - Risk: LOW

2. **semantic_arena.rs**: Migrate trait_registry and method signatures
   - Rationale: Foundation for arena-based semantic analysis
   - Risk: MEDIUM

### Phase 2: Variable and Type Migration (HIGH Priority)
3. **semantic.rs**: Migrate variables and function_return_types
   - Rationale: Core semantic analysis depends on these
   - Risk: HIGH

4. **arena_to_mir.rs**: Migrate method_return_types and fn_return_types
   - Rationale: MIR generation depends on these
   - Risk: MEDIUM

### Phase 3: Generic and Instantiation Migration (MEDIUM Priority)
5. **semantic_arena.rs**: Migrate generic_* HashMaps
   - Rationale: Generic parameter tracking
   - Risk: MEDIUM

6. **semantic.rs**: Migrate required_instantiations and instantiated_struct_types
   - Rationale: Type instantiation tracking
   - Risk: MEDIUM

### Phase 4: Cleanup and Optimization (LOW Priority)
7. **arena_to_mir.rs**: Migrate dependency graph edges
   - Rationale: Dependency tracking
   - Risk: LOW

8. **semantic.rs**: Migrate custom_destructors and ref_targets
   - Rationale: Specialized features
   - Risk: LOW

---

## Risk Assessment

### High Risk Areas
- **semantic.rs variables**: Core semantic analysis depends on this
- **semantic_arena.rs trait_impls**: Nested HashMap structures (3+ levels)
- **arena_to_mir.rs method_return_types**: MIR generation depends on this

### Medium Risk Areas
- **semantic.rs function_return_types**: Type checking depends on this
- **semantic_arena.rs generic_* HashMaps**: Generic resolution depends on this
- **trait_resolution.rs trait_registry**: I9 integration depends on this

### Low Risk Areas
- **semantic.rs custom_destructors**: Specialized feature
- **arena_to_mir.rs edges**: Dependency tracking
- **semantic.rs ref_targets**: Reference tracking

---

## Test Strategy

### Phase 4 Tests Required

1. **Semantic no string dependency**
   ```rust
   #[test]
   fn test_semantic_no_string_lookup() {
       // Verify semantic components don't use HashMap<String, ...>
       // for identity resolution
   }
   ```

2. **Same SymbolId end-to-end**
   ```rust
   #[test]
   fn test_symbol_id_end_to_end() {
       // Parser -> NameResolver -> Semantic -> Trait Resolution -> MIR
       // Verify same SymbolId(100) reaches the end
   }
   ```

3. **Rename resilience**
   ```rust
   #[test]
   fn test_rename_resilience() {
       // Change List to Vector
       // Verify internal identity doesn't change
       // Verify MIR structure doesn't change
   }
   ```

---

## Completion Criteria

After Phase 4 migration, the following must be true:

**No Semantic Component:**
- [ ] Searches strings for identity resolution
- [ ] Reads files for identity resolution
- [ ] Depends on import order for identity resolution
- [ ] Owns or creates symbol identity

**All HashMaps use:**
- [ ] SymbolId for general symbols
- [ ] TypeId for types
- [ ] TraitId for traits
- [ ] FunctionId for functions
- [ ] ModuleId for modules

**This achieves AP-01:**
> The compiler never reasons about names after canonical resolution.

---

## Next Steps

1. **Create migration plan** for each file based on priority order
2. **Implement Phase 1** (trait_resolution.rs and semantic_arena.rs trait_registry)
3. **Implement Phase 2** (semantic.rs variables and arena_to_mir.rs method_return_types)
4. **Implement Phase 3** (generic HashMaps)
5. **Implement Phase 4** (cleanup)
6. **Run Phase 4 tests** to verify migration
7. **Update INVARIANTS.md** with verification status

---

## Notes

- This audit reveals **extensive** string-based identity usage across all semantic components
- Migration must be **incremental** to avoid breaking I9 (Trait Resolution) and I10 (Specialization)
- **Nested HashMap<String, ...> structures** are particularly complex and require careful refactoring
- **Trait resolution integration** is critical - I9 depends on this migration
- **MIR generation** must be updated to use SymbolId keys to ensure end-to-end identity preservation
