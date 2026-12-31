# I6.5d — Monomorphization Audit

> **Phase**: I6.5 Compiler Hardening Sprint  
> **Status**: Active  
> **Date**: 2026-07-29  
> **Audit Scope**: Full pipeline from AST → LLVM IR, focusing on generic type instantiation, trait method dispatch, and name mangling.

---

## 1. Pipeline Overview

```
AST (Arena<Node>)
  │
  ▼
SemanticArena::analyze()
  │  • Register types (structs, enums, traits)
  │  • Assign TypeVar IDs to generic parameters
  │  • Record type_bounds[typevar_id] → trait bounds
  │  • Resolve method calls → MethodResolution (node_method_resolutions)
  │  • Collect generic call sites → instantiation_requests
  │
  ▼
ArenaToMir::generate_mir()
  │  Phase 1 — Type registration
  │  Phase 2 — Lower concrete functions; store generic templates
  │  Phase 3 — Build RequiredInstantiation[] (TypeVar ID → ShahinType)
  │  Phase 4 — Implicit main generation
  │  Phase 5 — Monomorphization
  │      For each RequiredInstantiation:
  │        1. Lookup GenericFnTemplate / GenericMethodTemplate
  │        2. Install current_type_mapping
  │        3. lower_function / lower_method → specialized MIR
  │        4. mangle_name_from_map → deterministic mangled name
  │        5. patch_trait_bound_calls → resolve Trait@method → Struct#method
  │
  ▼
Vec<MirFunction>  (fully specialized, no TypeVars, no Trait@method names)
  │
  ▼
MirToIr::generate_ir_from_mir()
  │  • Struct definitions → LLVM %Type = type { ... }
  │  • Function IR (blocks, instructions, terminators)
  │  • Main wrapper, stdlib declarations
  │
  ▼
LLVM IR String
  │
  ▼
compile_to_exe() → LLVM toolchain → executable
```

---

## 2. Ownership Map

| Artifact | Owner | Lifetime |
|----------|-------|----------|
| `TypeVar ID` | `SemanticArena::next_type_var` | Throughout `SemanticArena::analyze()` |
| `type_bounds` | `SemanticArena` field | Semantic analysis phase only |
| `instantiation_requests` | `SemanticArena` field (Vec of `(fn_key, [(param, concrete_type)])`) | Collected during `visit_call_expression` / `visit_method_call` |
| `node_method_resolutions` | `SemanticArena` field | Consumed by `ArenaToMir::lower_expression` |
| `current_type_mapping` | `ArenaToMir` field | Per-monomorphization-instance; replaced before each lowered specialization |
| `RequiredInstantiation` Vec | `ArenaToMir::required_instantiations` | Phase 3 → consumed in Phase 5 |
| `Generic*Template` stores | `ArenaToMir::generic_fn_templates` / `generic_method_templates` | Throughout `generate_mir` |
| `MethodOrigin` | `MirFunction::method_origins` | Set during lowering; patched during monomorphization |
| MIR functions | `Vec<MirFunction>` output | Downstream to IR generation |

### Key Rule: No shared ownership

`current_type_mapping` is the **sole** authority for TypeVar → Concrete type during any single `lower_function` / `lower_method` call. It is replaced entirely per instantiation, never mutated incrementally.

---

## 3. TypeVar → Concrete: When & How

### 3.1 Assignment (Semantic Arena)

When a generic function `fn foo<T: Trait>(x: T)` is visited:
1. `extract_generic_param` assigns a fresh TypeVar ID (e.g., `0`)
2. Stores `(param_name="T", type_var=0, bounds=["Trait"])` in `GenericParamInfo`
3. Registers in `type_bounds[0] = ["Trait"]`

### 3.2 Call-site recording (Semantic Arena)

When `foo(42)` is called:
1. Call expression is visited; argument type is concrete (e.g., `عدد`)
2. Generic function is detected via `generic_fn_templates` / `generic_functions`
3. Adds `("foo", [("T", "عدد")])` to `instantiation_requests`

### 3.3 Resolution (ArenaToMir Phase 3)

For each `instantiation_request`:
1. Concrete type name string (e.g., `"عدد"`) → `ShahinType::Number`
2. Generic param info maps `"T"` → typevar_id `0`
3. Builds `typevar_map: HashMap<usize, ShahinType> = { 0 → Number }`
4. Stored in `RequiredInstantiation { fn_key, typevar_map }`

### 3.4 Substitution during lower_function (ArenaToMir Phase 5)

1. `current_type_mapping` ← `required_instantiation.typevar_map`
2. When a parameter has type `ArenaTypeKind::TypeVar(0)`, the lowerer calls `current_type_mapping.get(&0)` → `Some(ShahinType::Number)`
3. The concrete `ShahinType` is emitted into MIR

### Invariant
> **M-1**: Every `ArenaTypeKind::TypeVar(id)` that appears as a parameter or return type must have a corresponding entry in `current_type_mapping` (or `typevar_map`) during MIR lowering. Missing entries are a compiler bug.

---

## 4. Trait Method Dispatch

### 4.1 Semantic resolution

In `visit_method_call`:
- Receiver `ArenaTypeKind::TypeVar(id)` → look up `type_bounds[id]`
- For each bound, search trait methods via `resolve_typevar_method`
- If found → store `MethodResolution::TraitBoundMethod { typevar_id, trait_name, method_name, ... }`

### 4.2 MIR lowering (initial)

In `lower_expression` for `MethodCall`:
- `MethodResolution::TraitBoundMethod` → emit `Call(TraitName@method)`, store `MethodOrigin::TraitBound { typevar_id, trait_name, method_name }`
- `MethodResolution::StructMethod` → emit `Call(StructName#method)`, store `MethodOrigin::Struct(struct_name)`

The `TraitName@method` name is **intermediate** — it must be resolved to a concrete `StructName#method` before LLVM IR generation.

### 4.3 Post-monomorphization patching

In `patch_trait_bound_calls` (Phase 5):
1. Iterate `mir_fn.method_origins`
2. For each `MethodOrigin::TraitBound { typevar_id, trait_name, method_name }`:
   - Look up concrete type via `typevar_map.get(typevar_id)`
   - Call `resolve_trait_bound_call(trait_impls, trait_name, concrete_type, method_name)`
   - Patch the Call terminator's function name → `StructName#method`
3. For `MethodOrigin::Struct(struct_name)`: already concrete, no patching needed

### Invariant
> **M-2**: Every `MethodOrigin::TraitBound` must be patched before LLVM IR generation. No `@`-separated names may appear in the final MIR.

> **M-3**: After `patch_trait_bound_calls`, all `MethodOrigin` entries must have been consumed. (`Struct` origins are already concrete.)

---

## 5. Name Mangling

### 5.1 Deterministic output

All mangling uses `mangle_name_from_map` which sorts the `typevar_map` by TypeVar ID before generating the suffix:

```
fn_key = "foo"
typevar_map = { 0 → Number, 1 → Str }
mangled = "foo__ad_ns"
```

Type encodings (from `shahin_type_encoding`):

| ShahinType | Encoding |
|------------|----------|
| Number     | `ad`     |
| Int64      | `ad`     |
| Float      | `am`     |
| Float32    | `am32`   |
| Float64    | `am64`   |
| Int32      | `s32`    |
| Boolean    | `mn`     |
| Char       | `hr`     |
| Byte       | `byt`    |
| Str        | `ns`     |
| Void       | `kha`    |

### 5.2 Intermediate names (pre-patching)

Trait-bound call sites use `TraitName@method` as an intermediate name. The `@` delimiter is chosen because it is:
- Not valid in user-defined identifiers
- Easy to detect in post-patching
- Not produced by the name sanitizer

### Invariant
> **M-4**: Mangling must be deterministic — the same `(fn_key, typevar_map)` pair must always produce the same mangled string. Sorting by TypeVar ID guarantees this.

---

## 6. Implementation Review

### 6.1 TypeVar substitution completeness

Checking every location in the pipeline where `TypeVar` is handled:

| Location | What it does | Correct? |
|----------|-------------|----------|
| `semantic_arena.rs::extract_generic_param` | Assigns TypeVar ID, stores bounds | ✅ |
| `semantic_arena.rs::register_generic_function_legacy` | Registers in `generic_functions` | ✅ |
| `semantic_arena.rs::visit_call_expression` | Records instantiation request with param → concrete | ✅ |
| `semantic_arena.rs::visit_method_call` | Records instantiation request for generic methods | ✅ |
| `arena_to_mir.rs::build_instantiation_request` | Resolves string → `ShahinType`, builds `typevar_map` | ✅ |
| `arena_to_mir.rs::lower_function` | Substitutes TypeVar via `current_type_mapping` | ✅ |
| `arena_to_mir.rs::patch_trait_bound_calls` | Resolves `Trait@method` → `Struct#method` | ✅ |

### 6.2 Remaining gaps

1. **Struct-level generics**: Generic structs (`هيكل Box<T>`) are registered but their method dispatch uses a separate `struct_type_args` lookup. The `struct_type_args` map is populated at struct instantiation sites but not yet cross-checked with the TypeVar system. This is a potential source of inconsistency when Const Generics (I7) adds the `Array<T, N>` pattern.

2. **Default method MIR cloning**: Default trait methods are lowered to MIR once and cloned for concrete impls that don't override. The cloning happens in `generate_default_mir` / `clone_default_method_mir`. If the default body references associated types, the substitution relies on the `TypeVar` already being resolved at the call site. This path should be verified as part of I7.

3. **Non-arena path**: The legacy `semantic.rs` pipeline has its own `pending_trait_impls` mechanism that flows into `analyze_with_arena`. The arena path is now the primary path, but the legacy bridge should be removed (tracked as I6.5b).

### 6.3 Gaps discovered during I6.5d.3 stress testing

The following gaps were explicitly discovered by the stress/integration tests in `tests/test_arena_e2e.rs`:

| ID | Gap | Test | Status |
|----|-----|------|--------|
| G-TYPE-001 | Semantic analyzer cannot resolve return types of method calls on generic type parameters through trait bounds. Error: `عدم تطابق النوع: توقع Str ولكن وجد Void`. The return type of `م.اطبع()` on generic `ت: قابل_للطباعة` is not inferred from the trait's method signature. | `test_syntax_generic_trait_bound` | Known failure (test asserts error message) |
| G-NORM-001 | `normalizer.rs` panics with `[ICE-028] INV-N1 violated` when encountering `TraitAssociatedType` (associated type declarations inside traits using `صنف` keyword). The normalizer step in `compile_arena_to_ir` does not handle this AST node, though `convert_program` (arena) correctly processes it. | `test_syntax_associated_type_decl` (commented out) | Blocked — normalizer must be extended |
| G-SYN-001 | Trait methods cannot use `->` for return type; only `كـ` is accepted. This is a parser-level distinction between trait bodies (which use `Token::As`) and regular function bodies (which accept both `Token::As` and `Token::Arrow`). | N/A (documented during test authoring) | Design choice — consistent with Arabic-first keyword design |
| G-SYN-002 | Trait methods require `ذات` (self) as the first parameter. Methods without `ذات` in a trait body cause parse errors. | N/A (documented during test authoring) | Design choice — self is mandatory in trait methods |

All stress tests (except the known gaps above) pass through the full pipeline including LLVM IR generation:
- `test_stress_super_trait_with_trait_bound` — super trait + struct + multi-method impl
- `test_stress_default_method_with_override` — default + override + default-use
- `test_stress_generic_trait_bound_with_default` — generic bound + default method
- `test_stress_combined_super_trait_default` — super trait + default method + generic dispatch
- `test_stress_multiple_trait_impls_same_trait` — two structs, same trait
- `test_stress_concrete_method_call` — trait impl + struct field access

---

## 7. Critical Invariants Summary

After code review against the actual implementation (I6.5d.2):

| ID | Invariant | Enforced? | Mechanism | Edge Cases |
|----|-----------|-----------|-----------|------------|
| M-1 | Every `TypeVar(id)` used during MIR lowering has an entry in `current_type_mapping` | ⚠️ Partial | `if let Some` at `arena_to_mir.rs:210` with `else` fallback producing `ShahinType::TypeVar` | The invariant description says "unwrap()" but the actual code silently falls through — no panic, no assertion. Missing entries produce TypeVar in output MIR (deferred to M-6 soft warning). Must be hardened. |
| M-2 | No `TraitName@method` in final MIR | ✅ Yes | `patch_trait_bound_calls` runs at lines 767, 786; tests assert no `@` in call names | Unresolvable trait bound with no default MIR could leave `@` placeholder in output |
| M-3 | All `MethodOrigin::TraitBound` consumed before LLVM | ⚠️ Test-only | Only checked in unit tests (lines 3537, 3541); **no debug_assert in `generate_ir_from_mir`** as claimed | No runtime guard — relies entirely on test coverage |
| M-4 | Deterministic mangling: same `(fn_key, type_map)` → same string | ✅ Yes | `sort_by_key` at lines 815, 1995 by TypeVar ID | Non-primitive types all encode as `"unk"`, potential collision |
| M-5 | No `ArenaTypeKind::Unknown` reaches LLVM | ✅ Yes (soft) | `Unknown → ShahinType::Unknown → "i32"` at lines 232, 602 | Type inference failures silently masked as `i32` |
| M-6 | No `ShahinType::TypeVar` in final MIR | ⚠️ Soft | Warning + default to `i64` at `mir_to_ir.rs:532-540` | No hard error; latent type mismatch in compiled output |
| M-7 | `RequiredInstantiation` entries are deduplicated before Phase 5 | ❌ No (arena) / ✅ Yes (legacy) | Legacy path uses `HashMap<String, HashSet<...>>`; arena path uses plain `Vec` with no dedup | Duplicate monomorphizations in arena path waste compile time; LLVM may accept duplicates but it is incorrect behavior |

### Action items from invariant review

1. **M-1 hardening**: Change the `else` branch in `map_semantic_type` (line 213) to `panic!` or `debug_assert!` during monomorphization phase. The fallback `ShahinType::TypeVar` is only valid during template collection (Phase 2), not during specialization (Phase 5).
2. **M-3 runtime guard**: Add `debug_assert!` in `generate_ir_from_mir` (or `generate_function_ir`) checking that no `MethodOrigin::TraitBound` remains in any function's `method_origins`.
3. **M-7 deduplication**: Add dedup to `required_instantiations` building in arena path (Phase 3), matching the legacy path behavior.

---

## 8. Recommendations for I7 (Const Generics)

1. **TypeVar ID namespace**: Currently TypeVar IDs are global within a `SemanticArena` instance. Const generics need a separate namespace or a way to distinguish type params from const params. Consider a `GenericParamKind` enum: `Type(TypeVarId)` / `Const(ConstParamId)`.

2. **Mangling extension**: The `shahin_type_encoding` function maps types to short suffixes. Const values need a deterministic encoding too. Recommend a `Display`-based encoding for const params (e.g., `i32` for numeric consts) prefixed by a discriminator.

3. **current_type_mapping generalization**: Currently `HashMap<usize, ShahinType>`. For const generics, this needs to become `HashMap<usize, GenericArg>` where `GenericArg = Type(ShahinType) | Const(i64)`.

4. **Struct-level generics bridge**: The `struct_type_args` mechanism and the TypeVar system should be unified before I7 adds const params to structs. Currently generic structs register their type args separately from the function-level TypeVar system.
