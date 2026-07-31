# Compiler Invariants

These rules define the contract between stages of the Shahin compiler. They must not be violated by any contribution.

## Scope & Applicability

- All invariants apply to **both** legacy and arena pipelines.
- Violation of any invariant is a compiler bug.
- Exception requires documented justification approved by the project lead.

---

## 1. Parser → AST

**I1.1** Every `تطبيق TraitName لـ StructName { ... }` produces a distinct AST node (or arena `Node::ImplDeclaration`). It must NOT be silently wrapped in an `ExpressionStatement` or other node that loses the `trait_name` field.

**I1.2** Trait method signatures (name, parameters, return type) must be preserved identically from source to AST.

**I1.3** Generic type parameters on functions and structs must produce `GenericParam` nodes with their bounds preserved.

---

## 2. Semantic Analysis → Type Resolution

**I2.1** Every `MethodCall` node must exit semantic analysis with a valid `MethodResolution` stored in `node_method_resolutions`. If the call cannot be resolved, a diagnostic must be emitted.

**I2.2** `MethodResolution::TraitBoundMethod` must contain:
- `typevar_id`: the TypeVar ID of the receiver
- `trait_name`: the normalized name of the trait defining the method
- `method_name`: the method name
- `param_types` / `return_type`: from the trait declaration

**I2.3** `MethodResolution::StructMethod` must contain the concrete struct name and the matched method signature.

**I2.4** For any TypeVar with trait bounds, all bounds must be registered in `type_bounds[typevar_id]` before any method call resolution.

---

## 3. Semantic → Registry

**I3.1** After semantic analysis of a `تطبيق ... لـ ... { ... }` block:
- The impl must be registered in `trait_impls` (accessible via `get_trait_impls()`)
- Each method must be registered in `struct_methods` (via `register_struct_method_legacy()`)
- The trait must be registered in `trait_registry` (via `register_trait_legacy()`)

**I3.2** All Arabic identifiers (trait names, struct names) must be stored normalized. Normalization replaces ه → ة at word endings via `normalize_arabic_name()`.

**I3.3** The `trait_registry` and `trait_impls` must be consistent: every method listed in a trait impl must have a corresponding method in the trait definition (default methods excepted).

---

## 4. Semantic → MIR

**I4.1** MIR lowering must NOT redo semantic analysis. It must consume the `MethodResolution` and `method_origins` produced by the semantic phase.

**I4.2** `ArenaToMir` must NOT read the AST directly to resolve trait methods. It must only use:
- `node_method_resolutions` (for method call lowering)
- `method_origins` (for monomorphization patching)
- `trait_impls` (for concrete dispatch resolution)

**I4.3** When lowering a trait-bound method call (`MethodOrigin::TraitBound`), the `func` operand of the Call terminator must use the intermediate mangling convention `TraitName@methodName`. This is a placeholder — not a final name.

**I4.4** A `MethodOrigin::TraitBound { typevar_id }` must be recorded for every lowered method call that resolved through a TypeVar trait bound.

---

## 5. MIR → Monomorphization

**I5.1** The monomorphizer must NOT read the arena AST. It operates only on MIR, `typevar_map`, and `trait_impls`.

**I5.2** After monomorphization of a generic function, every `TraitName@methodName` in Call terminators must be patched to `ConcreteStruct#methodName` OR a diagnostic must explain why patching failed.

**I5.3** `patch_trait_bound_calls()` must:
- Walk `method_origins` for every monomorphized function
- For each `MethodOrigin::TraitBound`, check if the TypeVar is in the `typevar_map`
- Resolve via `resolve_trait_bound_call()` or `resolve_trait_impl()`
- If resolution succeeds, patch the Call terminator's `func` operand

**I5.4** `InstantiationRequest` must carry a `typevar_map: HashMap<usize, ShahinType>` that maps TypeVar IDs to their concrete types. The map must NOT use positional parameter names.

---

## 6. Monomorphization → LLVM (Future)

**I6.1** The LLVM backend must NEVER encounter a `TraitName@methodName` mangled name. All such names must be resolved by the end of monomorphization.

**I6.2** The LLVM backend must NEVER encounter a `TypeVar` in type information. All type variables must be resolved to concrete types by the end of Phase 5.

---

## 7. Cross-Cutting

**I7.1** The shared module `trait_resolution.rs` must remain a pure data-transformation layer. It must not import or depend on `SemanticArena` or `SemanticAnalyzer`.

**I7.2** `trait_checker.rs` owns `normalize_arabic_name()`. No other module may define its own normalization.

**I7.3** The arena pipeline (`SemanticArena`) is the source of truth. The legacy pipeline (`SemanticAnalyzer`) bridges to the arena when `arena_for_analysis` is set. When both are active, they must agree on all registered types, traits, and trait impls.

**I7.4** No diagnostic or error message may originate from MIR or the LLVM backend for trait resolution failures. All trait resolution diagnostics must be emitted by the semantic phase.

**I7.5** Every default trait method body must be lowered to MIR **exactly once** (at trait declaration time). During monomorphization, the default MIR must be cloned and substituted — never re-analyzed from AST. Violation: re-analyzing a default method body from AST during monomorphization.

**I7.6** Every default trait method must have **exactly one** MIR representation for the entire lifetime of the compiler. Cloning is permitted. Re-lowering the same method body (via `ArenaToMir` or any other lowering pass) more than once is forbidden.

---

## 8. Const Generics (CG)

> Added after I7. These invariants ensure that const generic parameters (`Array<T, N>`) survive all compiler stages without silent information loss.

**CG-1** No stage may drop `ConstExpr` to `None` unless the type is dynamic by origin. All conversion functions (`shahin_type_to_kind`, `shahin_type_to_type_id_readonly`, `intern_shahin_type`, `shahin_type_to_type_id`, `type_id_to_shahin_type`, `map_semantic_type`) must carry the `Option<ConstExpr>` through.

**CG-2** All array size specialization must pass through `substitute_const_expr()`. No hand-written parameter-name-to-value replacement outside that function.

**CG-3** Mangling must use the specialized (substituted) `ConstExpr`, never the unspecialized parameter name. `mangle_const_expr()` must produce deterministic output based only on the `ConstExpr` variant, not `Debug`/`Display` formatting.

**CG-4** `TypeId` must produce distinct ids for `Array<T, 4>`, `Array<T, 8>`, and `Array<T>` (no size). The `size` field of `ShahinType::Array` must participate in type interning and type-id computation.

---

## Invariant Verification

Each invariant is verified by at least one of:
- **Compiler test** (unit test or integration test)
- **Static assertion** (compile-time check)
- **Validation pass** (MIR validator, type checker)
- **Regression harness** (cross-pipeline comparison)

| Invariant | Verification |
|-----------|-------------|
| I1.1 | `test_trait_bound_monomorphization_concrete_dispatch` |
| I2.1 | `lookup_method_resolution()` tests |
| I2.2 | `MethodResolution` debug assertions |
| I3.1 | `trait_impls` key assertions in tests |
| I4.1 | Code review: no `arena.get()` in MIR lowering for trait resolution |
| I4.3 | MIR test: `func` contains `@` for TraitBound |
| I5.2 | MIR test: `func` does NOT contain `@` after monomorphization |
| I5.4 | `RequiredInstantiation.typevar_map` type signature |
| I7.1 | `trait_resolution.rs` imports: no `use crate::semantic_arena` |
| I7.2 | Grep: no other `normalize_arabic_name` definitions |
| I7.5 | Code review: monomorphization clones MIR, does not re-parse AST for default methods |
| I7.6 | Test: default method MIR generated exactly once; `ArenaToMir` not invoked again on same body |
| CG-1 (I-043) | `test_array_const_expr_preserved_through_shahin_type_to_kind` and similar for all 5 conversion functions |
| CG-2 (I-044) | Call graph analysis: `substitute_const_expr()` is the only call site handling `ConstExpr::Name` in specialize path |
| CG-3 (I-045) | `test_mangling_consistency_after_substitution` — same array mangled name before and after substitution |
| CG-4 (I-046) | `test_array_sizes_differentiate_type_ids` + `test_array_dynamic_vs_fixed_different_type_ids` |
