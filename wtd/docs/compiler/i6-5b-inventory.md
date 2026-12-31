# I6.5b — Legacy/Arena Duplication Inventory

> **Phase**: I6.5 Compiler Hardening Sprint  
> **Status**: ✅ Complete  
> **Goal**: Single Source of Truth for each shared algorithm, not reduction of line count

## Classification Guide

| Label | Meaning |
|-------|---------|
| **Keep** | Legitimate difference — AST structure or phase of compilation justifies separate code |
| **Merge** | Same algorithm expressed twice — extract to shared module |
| **Remove** | One copy is dead code (old version superseded) |

---

## 1. Trait Resolution

| # | Domain | Legacy | Arena | Shared | Status | Decision |
|---|--------|--------|-------|--------|--------|----------|
| 1a | TypeVar method resolution | `semantic.rs:6991` inline call | `semantic_arena.rs:3167` via `lookup_typevar_method` | `trait_resolution.rs:resolve_typevar_method` | ✅ Already shared | **Keep**: both delegate to `trait_resolution.rs` |
| 1b | TypeVar assoc type resolution | `semantic.rs:5550` inline call | `semantic_arena.rs:101–117` direct call | `trait_resolution.rs:resolve_typevar_associated_type_name` | ✅ Already shared | **Keep** |
| 1c | Super trait bounds DFS | `semantic.rs:1587` own `check_super_traits_recursive` | uses `trait_checker.rs:219` `check_trait_bounds_with_supertraits` | `trait_checker.rs:219` | ❌ Legacy duplicates shared module | **Keep**: different error reporting strategy (legacy does eager per-trait errors; shared collects then reports). Merging would change legacy error diagnostics. |

**SST**: `trait_resolution.rs` for all trait method/type resolution. `trait_checker.rs` for super trait bound checking.

---

## 2. Trait Coherence

| # | Domain | Legacy | Arena | Shared | Status | Decision |
|---|--------|--------|-------|--------|--------|----------|
| 2a | Duplicate impl detection (pre-insertion) | `semantic.rs:2672` | `semantic_arena.rs:2600` | — | 🔍 Near-identical | **Keep**: 3-line guard pattern (`has_trait_impl` + early return). Extracting adds indirection without reducing complexity. |
| 2b | Overlapping impls (post-hoc) | — | — | `trait_checker.rs:314` | ✅ Already shared | **Keep** |
| 2c | Coherence check entry point | `semantic.rs:2992` | `semantic_arena.rs:2210` | `trait_checker.rs:374` | ✅ Already shared | **Keep** |
| 2d | Cycle detection | `semantic.rs:2982` | not called | `trait_checker.rs:240` | 🔍 Arena doesn't call it | **Keep**: arena path's super trait checking (`check_trait_bounds_with_supertraits`) has built-in cycle detection. Different approach, no duplication. |

**SST**: `trait_checker.rs` for coherence checking.

---

## 3. Generic Substitution

| # | Domain | Legacy | Arena | Status | Decision |
|---|--------|--------|-------|--------|----------|
| 3a | ShahinType recursive substitution | `semantic.rs` delegates | Arena path uses per-field `TypeId` system instead | `trait_checker.rs::apply_subst` | ✅ Done — extracted in I6.5b.2 | **Done**: `trait_checker.rs::apply_subst` is SST. Legacy path calls shared. Arena path uses `TypeId`-based system (different approach, no need for `apply_subst`). |
| 3b | Position-based substitution (struct) | `ast_to_mir.rs:1306` `substitute_type_params` | `arena_to_mir.rs:924` `build_typevar_mapping` | 🔍 Different strategies | **Keep**: too coupled to respective MIR lowering contexts |
| 3c | Name-based substitution (heuristic) | `ast_to_mir.rs:1352` `substitute_type_vars` | No equivalent | 🔍 Legacy-only | **Keep**: legacy fallback; arena path doesn't need it |

**SST**: `trait_checker.rs` for `apply_subst`.

---

## 4. Trait Bound Satisfaction

| # | Domain | Legacy | Arena | Shared | Status | Decision |
|---|--------|--------|-------|--------|--------|----------|
| 4a | `type_implements_trait` | `semantic.rs:1526` own impl with TypeVar handling | Uses `TraitChecker` struct | `trait_checker.rs:TraitChecker` | 🔍 Legacy doesn't use `TraitChecker` | **Keep**: Legacy needs TypeVar-aware check (used at analysis time); `TraitChecker` operates on concrete types (used at MIR time). Different phases — legitimate difference. |
| 4b | Standard trait checking | `semantic.rs:1566` delegates to shared | delegates to shared | `trait_checker.rs:54` | ✅ Already shared | **Keep** |
| 4c | Generic bound validation | `semantic.rs:1614` calls shared | calls shared | `trait_checker.rs:98` | ✅ Already shared | **Keep** |

---

## 5. Generic Parameter Extraction

| # | Domain | Legacy | Arena | Status | Decision |
|---|--------|--------|-------|--------|----------|
| 5a | Struct generic params | `semantic.rs:3819` inlined loop | `semantic_arena.rs:2336` via `extract_generic_param` | 🔍 Different AST: old vs arena Node | **Keep**: AST difference is legitimate |
| 5b | Function generic params | `semantic.rs:4483` inlined loop | `semantic_arena.rs:2223` via `extract_generic_param` | 🔍 Same as 5a | **Keep** |
| 5c | Enum generic params | `semantic.rs:4117` inlined loop | `semantic_arena.rs:2391` via `extract_generic_param` | 🔍 Same as 5a | **Keep** |

Note: The 3 arena call sites ARE identical (same call to `extract_generic_param`). Legacy has 3 near-identical inlined loops. This is a legitimate case where different AST structures prevent sharing at the caller level, but the per-param extraction is a single method in the arena path.

---

## 6. Name Mangling

| # | Domain | Legacy | Arena | Status | Decision |
|---|--------|--------|-------|--------|----------|
| 6a | Type-to-encoding | `ast_to_mir.rs` hex Arabic | `arena_to_mir.rs:958` short codes | 🔍 Different schemes, same concept | **Merge**: SST module `mangling.rs` created ✅ |
| 6b | Mangle from map | `ast_to_mir.rs` doesn't need it | uses `mangle_name_from_map` | Already unified via `mangling.rs` | **Done** |
| 6c | Mangle positional | in 2 places in `ast_to_mir.rs` | calls `mangle_name` | Already unified via `mangling.rs` | **Done** |

**SST**: `mangling.rs` ✅

---

## 7. Type Compatibility

| # | Domain | Legacy | Arena | Status | Decision |
|---|--------|--------|-------|--------|----------|
| 7a | Unification engine | `semantic.rs:1642` ~120 lines | `semantic_arena.rs:2129` ~20 line equality check | 🔍 Legacy is much more sophisticated | **Keep**: Legacy handles numeric coercion chains, auto-ref, TypeVar-vs-concrete; arena does simple equality. These serve different purposes — legacy during analysis, arena during MIR. |
| 7b | Numeric type set | inlined in 7a | `ArenaTypeKind::is_numeric()` | `trait_checker.rs::is_numeric_type` | ✅ Done — extracted in I6.5b.2 | **Keep**: arena path keeps `ArenaTypeKind::is_numeric()` (different type system). The ShahinType-based helper (`is_numeric_type` / `is_numeric_type_name`) lives in `trait_checker.rs` for use by both pipelines. |

---

## 8. Associated Types

| # | Domain | Legacy | Arena | Shared | Status | Decision |
|---|--------|--------|-------|--------|--------|----------|
| 8a | AT resolution | delegates to shared | delegates to shared | `associated_types.rs` | ✅ Already shared | **Keep** |
| 8b | AT registration in impl | inline in `semantic.rs:3253` | `semantic_arena.rs:2615` | — | 🔍 Different impl patterns | **Keep**: different AST traversal |

---

## 9. Struct/Enum/Function Registration

| Domain | Decision | Reason |
|--------|----------|--------|
| `add_struct` / `register_struct_legacy` | **Keep**: bridge pattern (intentional) | Legacy delegates to arena when arena is active |
| `add_enum` / `register_enum_legacy` | **Keep**: same pattern | Bridge pattern |
| `add_trait` / `register_trait_legacy` | **Keep**: same pattern | Bridge pattern |
| `add_trait_impl` / `register_trait_impl_legacy` | **Keep**: same pattern | Bridge pattern |
| `add_generic_struct` / `register_generic_struct_legacy` | **Keep**: same pattern | Bridge pattern |

---

## I6.5b Results

| Item | Action | Status |
|------|--------|--------|
| **Name mangling** — SST module `mangling.rs` | P0 — extract from both paths | ✅ Done |
| **Generic substitution** — `apply_subst` → `trait_checker.rs` | P1 — extract from `semantic.rs` | ✅ Done |
| **Numeric type set** — `is_numeric_type` + `is_numeric_type_name` | P3 — add shared helper | ✅ Done |
| **Duplicate detection** — pre-insertion guard | P2 — considered, **Keep** (3-line guard, extraction adds no value) | ✅ Classified |
| **Super trait check** — legacy uses own recursive version | P3 — considered, **Keep** (different error reporting strategy) | ✅ Classified |
| **Cycle detection** — arena doesn't call shared fn | P3 — considered, **Keep** (arena path has built-in detection in super trait check) | ✅ Classified |
| **Registry bridge** — all lookups already bridged | Surveyed — all 5 interfaces delegate to arena when active | ✅ Verified |
| **Architecture doc** — `docs/compiler/architecture.md` | New document with SST map, bridge pattern, remaining duplication | ✅ Done |

---

## Summary: Keep (documented, not actionable)

| Domain | Why it stays duplicated | Locations |
|--------|------------------------|-----------|
| Method call lowering | Different MIR structures (old AST vs arena), different self-parameter handling | `ast_to_mir.rs` L5713 vs `arena_to_mir.rs` L540–613 |
| Generic param extraction loops | Different AST types (`TypeParam` vs `Node::GenericParam`) | `semantic.rs` ×3 vs `semantic_arena.rs` ×3 |
| Type unification vs equality | Different phases of compilation (analysis vs MIR generation) | `semantic.rs` L1642 vs `semantic_arena.rs` L2129 |
| Impl registration bridge | Intentional transitional design — legacy delegates when arena is active | `add_trait_impl` bridge |
| Trait bound satisfaction (TypeVar-aware) | Legacy needs TypeVar checking at analysis time; `TraitChecker` works on concrete types at MIR time | `semantic.rs` L1526 vs `trait_checker.rs` `TraitChecker` |
