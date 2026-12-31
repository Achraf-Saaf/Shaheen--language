# Legacy Pipeline Audit

Inventory of `src/semantic.rs` components relative to the arena pipeline (`src/semantic_arena.rs`).

## Status Key

| Status | Meaning |
|--------|---------|
| ✅ Shared | Logic unified in shared module |
| ✅ Arena | Only arena pipeline needed; legacy still exists but has bridge |
| ⚠️ Candidate | Can be unified next sprint |
| ❌ Legacy Only | No arena equivalent yet |

## Registry Bridges

These are bridge functions in `SemanticAnalyzer` that dispatch to either the arena or the legacy `pending_*` buffer. All follow the same pattern.

| Component | Field/Method | Lines | Status |
|-----------|-------------|-------|--------|
| Trait registration | `add_trait()`, `get_trait()`, `has_trait()` | 2584–2623 | ✅ Arena |
| Trait impl registration | `add_trait_impl()`, `get_trait_impl()`, `has_trait_impl()` | 2627–2697 | ✅ Arena |
| Struct method registration | `add_struct_method()`, `set_struct_methods()`, `get_struct_method()` | 2470–2536 | ✅ Arena |
| Struct existence | `has_struct()` | 2353–2359 | ✅ Arena |
| Enum existence | `has_enum()` | 2360 | ✅ Arena |
| Generic function | `add_generic_function()`, `get_generic_function()`, `has_generic_function()` | 2748–2791 | ✅ Arena |
| Generic struct | `add_generic_struct()`, `get_generic_struct()`, `has_generic_struct()` | 2701–2746 | ✅ Arena |

## Trait Resolution

| Component | Location | Lines | Status |
|-----------|----------|-------|--------|
| TypeVar trait-bound lookup | `analyze_method_call()` | 6896–6937 | ✅ Shared via `trait_resolution::resolve_typevar_method()` |
| Trait definition analysis | `analyze_trait_statement()` | 3101–3158 | ✅ Arena (`visit_trait_declaration`) |
| Trait impl analysis | `analyze_impl_trait_statement()` | 3160–3357 | ⚠️ Candidate — Arena version in `visit_impl_declaration()` is simpler, does less validation |
| Struct method dispatch | `analyze_method_call()` (struct path) | 6770–6894 | ❌ Legacy Only — Arena has `visit_method_call()` with struct path |
| Trait impl dispatch | `analyze_method_call()` (trait impl path) | 6858–6882 | ❌ Legacy Only — Arena doesn't yet iterate trait impls for concrete struct methods |

## Type System

| Component | Location | Lines | Status |
|-----------|----------|-------|--------|
| Type unification | `unify()` | 1319–1499 | ❌ Legacy Only |
| Type substitution | `apply_subst()` | 1319 | ❌ Legacy Only |
| Generic instantiation | `instantiate_generic_function()` | 1880–1990 | ❌ Legacy Only |
| Struct field resolution | `resolve_struct_type()` | various | ❌ Legacy Only |

## Method Resolution Comparison

### Legacy `analyze_method_call()` (lines 6644–6949)

Complete flow:
1. Resolve receiver type
2. Check struct methods (line 6779)
3. Check trait impls for concrete struct (line 6858)
4. Check TypeVar trait bounds (line 6896) → **now Shared**
5. Fall through to error

### Arena `visit_method_call()` (lines 3063–3127)

Complete flow:
1. Visit receiver node
2. Check struct type via receiver's arena type
3. Call `lookup_typevar_method()` → **Shared**
4. Store `MethodResolution` in `node_method_resolutions`
5. Return

**Missing in Arena:** Trait impl dispatch for concrete struct methods (step 3 in legacy). The arena only resolves struct methods and TypeVar-bound methods, not the case where a struct implements a trait and the method is called directly (not through a generic).

## Pending Buffers

These fields exist only in the legacy pipeline when `arena_for_analysis` is `None`:

| Buffer | Type | Line |
|--------|------|------|
| `pending_functions` | `Vec<FunctionSignature>` | 754 |
| `pending_structs` | `Vec<StructInfo>` | 755 |
| `pending_enums` | `Vec<EnumInfo>` | 763 |
| `pending_struct_methods` | `HashMap<String, HashMap<...>>` | 758 |
| `pending_traits` | `Vec<(String, TraitInfo)>` | 773 |
| `pending_trait_impls` | `Vec<(String, String, HashMap<...>)>` | 774 |
| `pending_generic_functions` | `Vec<(String, Vec<GenericParamInfo>)>` | 770 |
| `pending_generic_structs` | `Vec<(String, Vec<GenericParamInfo>)>` | 771 |

These are all **dead code paths** when `--arena` flag is active (the default for all new development).

## MIR Generation Comparison

| Component | Legacy (`src/ast_to_mir.rs`) | Arena (`src/arena_to_mir.rs`) | Status |
|-----------|----------------------------|------------------------------|--------|
| Trait method lowering | Inline trait impl search | `lower_trait_bound_method_call()` | ✅ Arena |
| Monomorphization | `instantiate_generic_function()` inline | Phase 5 `monomorphize_generic()` | ✅ Arena |
| Method dispatch | Direct string matching | `MethodOrigin` metadata + `patch_trait_bound_calls()` | ✅ Arena |

## Summary

| Category | Total Components | Shared / Arena | Legacy Only | Candidate |
|----------|-----------------|----------------|-------------|-----------|
| Registry Bridges | 8 | 8 | 0 | 0 |
| Trait Resolution | 5 | 2 | 2 | 1 |
| Type System | 4 | 0 | 4 | 0 |
| MIR Generation | 3 | 3 | 0 | 0 |
| Pending Buffers | 8 | 8 (bridged) | 0 | 0 |

## Recommended Removal Order

1. **Pending buffers** — Safe to remove when `--arena` becomes the only mode. All data goes through arena.
2. **Registry bridges** — Collapse to direct arena calls when pending buffers are removed.
3. **Type system** (unify, subst, instantiate) — Need arena equivalents. Largest remaining work item.
4. **`analyze_impl_trait_statement`** — Can be unified with arena's `visit_impl_declaration()`
5. **Trait impl dispatch for struct methods** — Missing in arena, need to add
