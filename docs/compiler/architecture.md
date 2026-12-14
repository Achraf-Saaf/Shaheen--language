# Shahin Compiler Architecture

> **Last updated**: I8 (Generic Functions & Full Monomorphization) — 2026-07-31

## Pipeline Overview

```
Source Code
    │
    ▼
Lexer ──────────────────────────────────┐
    │                                    │
    ▼                                    │
Parser (old AST)          Normalizer     │
    │                                    │
    ├──► semantic.rs (Legacy) ──────► MIR (ast_to_mir.rs) ──► LLVM IR
    │                                    │
    ▼                                    │
Convert (to arena AST)    SemanticArena  │
    │                      (Arena)       │
    └──► semantic_arena.rs ────► MIR (arena_to_mir.rs) ──► LLVM IR
```

The legacy path (`semantic.rs` → `ast_to_mir.rs`) is the original implementation. The arena path (`semantic_arena.rs` → `arena_to_mir.rs`) is the new implementation. Both currently coexist; the arena path is primary for new development.

## Already-Shared Modules

These modules contain logic used by BOTH pipelines — this is the SST model:

| Module | Responsibility | Consumed by |
|--------|---------------|-------------|
| `trait_checker.rs` | Trait coherence checking, `GenericParamInfo`, `ImplOrigin`, trait bound checking, super trait DFS, `apply_subst`, `is_numeric_type` | Both pipelines |
| `trait_resolution.rs` | `resolve_typevar_method`, `resolve_typevar_associated_type_name` — pure functions for trait-bound method/type resolution | Both pipelines |
| `associated_types.rs` | Associated type resolution logic | Both pipelines |
| `mangling.rs` | `shahin_type_encoding`, `type_name_to_encoding`, `mangle_name`, `mangle_name_from_map` | Both pipelines (arena uses directly; legacy has own legacy mangling but delegates to `mangling.rs` for NEW work) |
| `error_reporter.rs` | Error code mapping and formatting | Both pipelines |

## Single Source of Truth (SST) Map

Every shared algorithm lives in exactly ONE module:

| Algorithm | SST Location | Created in |
|-----------|-------------|------------|
| TypeVar method resolution | `trait_resolution.rs::resolve_typevar_method` | I3 |
| TypeVar associated type resolution | `trait_resolution.rs::resolve_typevar_associated_type_name` | I3 |
| Trait coherence checking | `trait_checker.rs::check_trait_coherence` | I3 |
| Trait cycle detection | `trait_checker.rs::detect_trait_cycle` | I3 |
| Super trait bound checking | `trait_checker.rs::check_trait_bounds_with_supertraits` | I3 |
| ShahinType recursive substitution | `trait_checker.rs::apply_subst` | I6.5b |
| Numeric type classification | `trait_checker.rs::is_numeric_type` | I6.5b |
| Type-to-encoding (mangling) | `mangling.rs::shahin_type_encoding` | I6.5b |
| Name mangling from type map | `mangling.rs::mangle_name_from_map` | I6.5b |

## Registry Bridge Pattern

The legacy `SemanticAnalyzer` wraps `SemanticArena` through `arena_for_analysis: Option<*mut SemanticArena>`. When the arena is active, every registry lookup delegates:

```
semantic.rs::get_trait(name)
    │
    ├── arena exists? ──► unsafe { (*arena).lookup_trait_legacy(name) }
    │
    └── no arena? ──► iterate self.pending_traits
```

This applies to: `get_trait`, `has_trait`, `get_trait_impl`, `has_trait_impl`, `get_generic_function`, `has_generic_function`, `get_generic_struct`, `has_generic_struct`, `get_struct_method`.

### What the arena adds (not bridged)

These arena-specific lookups have no legacy equivalent because they operate on arena-only data structures:

- `lookup_trait_method_typeids` — TypeId-based trait method lookup
- `lookup_trait_impl_typeids` — TypeId-based impl lookup
- `lookup_method_resolution` — node-based method resolution cache
- `lookup_typevar_method` — TypeVar trait-bound method resolution

## Remaining Duplication (Keep — Legitimate Reasons)

| Domain | What differs | Why it stays duplicated | Locations |
|--------|-------------|------------------------|-----------|
| **Generic param loops** | Legacy inlines the "iterate params → create TypeVar → push GenericParamInfo" loop 3×; arena has `extract_generic_param` method | Different AST types (`TypeParam` vs `Node::GenericParam`) prevent sharing at the iteration level | `semantic.rs` ×3 vs `semantic_arena.rs` ×3 |
| **Method call lowering** | Entirely different handling of self parameter, auto-deref, enum constructors | Different MIR structures (old MIR vs new MIR) | `ast_to_mir.rs:5713` vs `arena_to_mir.rs:540` |
| **Type unification vs equality** | Legacy has 120-line `unify` (numeric coercion chains, occurs check, auto-ref); arena has 20-line `check_type_compatible` (equality + basic numeric) | Different phases: legacy unify is during semantic analysis (pre-monomorphization, needs coercion); arena equality is during MIR lowering (post-monomorphization, concrete types only) | `semantic.rs:1642` vs `semantic_arena.rs:2129` |
| **Trait bound satisfaction** | Legacy `type_implements_trait` handles TypeVar bounds; `TraitChecker` works on concrete types only | Different phases: legacy checks during analysis (TypeVars exist); `TraitChecker` operates on concrete types at MIR time | `semantic.rs:1526` vs `trait_checker.rs:TraitChecker` |
| **Pre-insertion duplicate check** | Inline `has_trait_impl` check before registry insert in both paths | Simple 3-line guard pattern — extracting it to a shared module would add indirection without reducing complexity | `semantic.rs:2626` and `semantic_arena.rs:2600` |
| **MIR-level default method cloning** | Arena has explicit `default_trait_mirs` HashMap with clone-and-patch; legacy doesn't do MIR-level cloning | Too coupled to respective MIR lowering contexts | `arena_to_mir.rs:615` default MIR handling vs `ast_to_mir.rs` |

## Roadmap

> **ملاحظة**: الترقيم حسب ADR-020 (Roadmap Renumbering). I8 = Generic Functions & Full Monomorphization. راجع `decisions/ARCHITECTURE_DECISIONS.md`.

| Phase | Focus | Status |
|-------|-------|--------|
| I6 | Traits — registry, coherence, super traits, default methods | ✅ Done |
| I6.5 | Hardening — ProgressGuard, Monomorphization Audit, Unified Trait Diagnostics | ✅ Done |
| I7 | Const Generics — `Array<T, N>` and const parameter support | ✅ Done |
| I8 | Generic Functions & Full Monomorphization — turbofish, substitution, trait bounds, instance cache, queue, dep graph | ✅ Done |
| I9 | Specialization — default impl override with specialization | 📋 Next |
| I10 | Dynamic Dispatch — trait objects and vtables | 📋 Planned |
| I11 | Modules / Packages | 📋 Planned |
| I12 | Self-host polishing / Beta | 📋 Planned |
