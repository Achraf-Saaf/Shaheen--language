# Trait Resolution Pipeline

This document describes the end-to-end flow of trait method resolution in the Shahin compiler, from source code to LLVM IR.

## Overview

```
Source: x.method()
         │
         ▼
     Parser
         │
         ▼
    AST Arena
         │
         ▼
 SemanticArena
    (visit_method_call)
         │
         ├── Struct method  → MethodResolution::StructMethod
         │
         └── TypeVar method → lookup_typevar_method()
                                    │
                                    ▼
                            trait_resolution::resolve_typevar_method()
                                    │
                                    ▼
                            MethodResolution::TraitBoundMethod
         │
         ▼
  node_method_resolutions
         │
         ▼
   ArenaToMir
    (lower_method_call)
         │
         ▼
   MethodOrigin::TraitBound
         │
         ▼
   MirFunction.method_origins
         │
         ▼
   Phase 5: Monomorphization
         │
         ▼
   patch_trait_bound_calls()
         │
         ▼
   trait_resolution::resolve_trait_impl()
         │
         ▼
   Trait@method → ConcreteStruct#method
         │
         ▼
       LLVM
```

## Stage Responsibilities

### 1. Parser (`src/parser.rs`)

Parses `تطبيق <trait> لـ <struct> { ... }` into `ImplTraitStatement`.
After normalization and conversion (`src/convert.rs`), produces `Node::ImplDeclaration` in the arena AST.

**Key detail:** `Token::ImplTrait` must be explicitly handled in `parse_statement()` — see commit that fixed the root cause of I4.4.3.

### 2. Semantic Arena (`src/semantic_arena.rs`)

#### 2a. Registration: `visit_impl_declaration` (~line 2517)

When a trait impl block is visited:
1. Extracts trait name and struct name from AST
2. Collects method signatures from `function_registry`
3. Registers each as a struct method via `register_struct_method_legacy()`
4. Registers the full trait impl via `register_trait_impl_legacy()`

Storage:
```
trait_impls[normalized_trait_name][struct_name][method_name] = (params, return_type)
trait_registry[normalized_trait_name] = TraitInfo { methods: [...], ... }
struct_methods[normalized_struct_name][method_name] = FunctionSignature
```

#### 2b. TypeVar Bound Registration (~line 2430)

When a generic function's type parameter `T: TraitName` is processed:
1. `visit_typevar_bounds()` registers the bound: `type_bounds[typevar_id] = ["TraitName"]`
2. The trait is registered in `trait_registry` via `register_trait_legacy()`

#### 2c. TypeVar Method Resolution: `lookup_typevar_method()` (~line 1626)

**This is the core of trait-bound method dispatch.**

1. Called when `visit_method_call` detects a TypeVar receiver
2. Uses the shared function `trait_resolution::resolve_typevar_method()`
3. Searches `type_bounds[typevar_id]` for bound trait names
4. For each bound, looks up `trait_registry[normalized_name]`
5. Finds method by name in the trait's method list
6. Returns `MethodResolution::TraitBoundMethod`

#### 2d. Method Call Resolution: `visit_method_call()` (~line 3063)

Three paths:
- **Path A (Struct method):** Receiver type is a known struct → resolve via `has_struct_legacy` + `lookup_struct_method_legacy`
- **Path B (Trait impl method):** Receiver type is a struct that implements a trait → resolve via trait impl lookup
- **Path C (TypeVar trait bound):** Receiver type is a TypeVar → resolve via `lookup_typevar_method()`

### 3. Shared Module: `src/trait_resolution.rs`

Contains three pure functions used by both pipelines:

#### `resolve_typevar_method(typevar_id, method_name, type_bounds, trait_registry)`

Pure function: given data structures, searches trait bounds for a method. Returns `TypeVarMethodResolution`.

Used by:
- `semantic_arena.rs::lookup_typevar_method()` (arena pipeline)
- `semantic.rs::analyze_method_call()` (legacy pipeline)

#### `resolve_trait_method(trait_registry, trait_name, method_name)`

Simple lookup: find a method by name in a trait.

#### `resolve_trait_impl(trait_impls, trait_name, struct_name, method_name)`

Resolve a concrete implementation: find the (param_types, return_type) for a specific method in a specific trait impl.

### 4. MIR Lowering: `src/arena_to_mir.rs`

#### 4a. Lowering: `lower_method_call()` (~line 1997)

When lowering a `MethodCall` AST node:
1. Looks up `node_method_resolutions` from semantic analysis
2. For `MethodResolution::TraitBoundMethod`: stores `MethodOrigin::TraitBound { typevar_id }` in `mir_fn.method_origins`
3. Sets the Call terminator's `func` operand to `"TraitName@methodName"` (intermediate mangling)
4. This intermediate name is later patched during monomorphization

#### 4b. Monomorphization: Phase 5 (~line 720)

When a generic function is monomorphized:
1. The generic function body is duplicated for each concrete type
2. TypeVar substitutions are applied to all operands
3. `patch_trait_bound_calls()` walks `method_origins` and replaces `Trait@method` with `ConcreteStruct#method`

#### 4c. Patching: `patch_trait_bound_calls()` (~line 2699)

```
for each (block_id, MethodOrigin::TraitBound { typevar_id }) in mir_fn.method_origins:
    if typevar_map contains typevar_id:
        concrete_type = typevar_map[typevar_id]
        struct_name = concrete_type_name_from_shahin(concrete_type)
        resolved = resolve_trait_bound_call(trait_impls, trait_name, struct_name, method_name)
        if resolved is Some(mangled_name):
            patch Call terminator's func operand
```

### 5. Data Flow Summary

```
Source     →  Parser    →  ImplDeclaration
                                 │
                                 ▼
               SemanticArena.visit_impl_declaration()
                                 │
                                 ├── register_trait_impl_legacy()  →  trait_impls
                                 └── register_struct_method_legacy() → struct_methods
               
Source     →  Parser    →  TraitDeclaration
                                 │
                                 ▼
               SemanticArena.visit_trait_declaration()
                                 │
                                 └── register_trait_legacy() → trait_registry

Source     →  Parser    →  Generic Function with T: Trait
                                 │
                                 ▼
               SemanticArena.visit_function_declaration()
                                 │
                                 ├── register_generic_function_legacy() → generic_functions
                                 └── type_bounds[typevar_id] = [TraitName]

Source     →  Parser    →  x.method() on TypeVar
                                 │
                                 ▼
               SemanticArena.visit_method_call()
                                 │
                                 └── lookup_typevar_method()
                                          │
                                          ▼
                                      resolve_typevar_method()
                                          │
                                          ▼
                                      trait_registry → MethodResolution::TraitBoundMethod
                                          │
                                          ▼
                                      node_method_resolutions
                                          │
                                          ▼
               ArenaToMir.lower_method_call()
                                          │
                                          ├── func = "Trait@method"
                                          └── method_origins[block] = TraitBound { typevar_id }
                                          │
                                          ▼
               Phase 5: Monomorphization
                                          │
                                          ▼
                                      patch_trait_bound_calls()
                                          │
                                          ▼
                                      resolve_trait_impl() / resolve_trait_bound_call()
                                          │
                                          ▼
                                      func = "ConcreteStruct#method"
```

## Module Dependencies

```
trait_checker.rs (normalize_arabic_name, GenericParamInfo)
      │
      ▼
trait_resolution.rs (resolve_typevar_method, resolve_trait_method, resolve_trait_impl)
      │
      ├── semantic_arena.rs (lookup_typevar_method, visit_impl_declaration, visit_method_call)
      │         │
      │         ├── arena_to_mir.rs (lower_method_call, patch_trait_bound_calls)
      │         │
      │         └── semantic.rs (legacy bridge: build_trait_registry_map, analyze_method_call)
      │
      └── semantic.rs (legacy: analyze_method_call via build_trait_registry_map)
```

## Key Design Decisions

1. **Intermediate mangling `Trait@method`**: MIR uses `TraitName@methodName` as a placeholder. This is NOT a final name — it gets replaced during monomorphization. This avoids MIR needing to do semantic re-lookup.

2. **MethodOrigin as metadata map**: `method_origins: HashMap<BlockId, MethodOrigin>` is stored separately from the Terminator. This keeps the Terminator clean and allows the monomorphizer to patch without understanding AST types.

3. **Pure functions in trait_resolution.rs**: The shared module contains pure data-transformation functions with no self/state. Both pipelines call them with their respective data structures.

4. **typevar_id bridges the gap**: The TypeVar ID flows from the type system through MethodResolution::TraitBoundMethod into MethodOrigin::TraitBound, allowing the monomorphizer to match TypeVar substitutions against the origin metadata.

## Future Considerations

- **Associated types**: When added, `resolve_typevar_method` will need an additional parameter for associated type resolution
- **Default trait methods**: `resolve_trait_impl()` should fall back to trait defaults when the struct doesn't override a method
- **Dynamic dispatch**: Will require a different path (vtable-based) that doesn't go through `patch_trait_bound_calls()`
