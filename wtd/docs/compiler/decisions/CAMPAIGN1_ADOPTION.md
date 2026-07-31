# Campaign 1 — Semantic Ownership Adoption Tracker

> آخر تحديث: 2026-07-21
> النموذج المعماري الآن: Producer / Owner (انظر C2-B2)

## Producer/Owner Adoption Tracker

| # | Knowledge Type | Producer | Owner | API Surface | Production Path | Legacy Fallback | Status |
|---|---------------|----------|-------|-------------|-----------------|-----------------|--------|
| 1 | Function Signatures | `SemanticAnalyzer` | `function_registry` ✅ | `register_function_legacy`, `lookup_function_legacy`, `has_function_legacy`, `iter_function_registry` | `main.rs` via `iter_function_registry()` | `defined_functions` (PR-4) | ✅ Migrated (Arena owner) |
| 2 | Struct Definitions | `SemanticAnalyzer` | `types` (Struct variant) ✅ | `register_struct_legacy`, `lookup_struct_legacy`, `has_struct_legacy`, `iter_structs_legacy` | `main.rs` via `iter_structs_legacy()` | `structs` → **محذوف (PR-3)** | ✅ Migrated (Producer only) |
| 3 | Enum Definitions | `SemanticAnalyzer` | `types` (Enum variant) ✅ | `register_enum_legacy`, `lookup_enum_legacy`, `has_enum_legacy`, `iter_enums_legacy` | `main.rs` via `iter_enums_legacy()` | `enums` (PR-6) | ✅ Migrated (Arena owner) |
| 4 | Struct Methods | `SemanticAnalyzer` | `struct_methods` ✅ | `register_struct_method_legacy`, `lookup_struct_method_legacy`, `has_struct_methods_legacy`, `iter_struct_methods_legacy` | Not consumed externally | `struct_methods` (PR-5) | ✅ Migrated (Arena owner) |
| 5 | Function Return Types | `SemanticAnalyzer` | `function_registry.return_type` ✅ | `lookup_function_return_type_legacy` | `main.rs` via `iter_function_registry()` | `function_return_types` (يُترك B) | ✅ Migrated (View) |
| 6 | Custom Destructors | `SemanticAnalyzer` | `custom_destructors` ✅ | `register_destructor`, `lookup_destructor`, `has_destructor` | Not consumed externally (write-only) | `custom_destructors` | ✅ Migrated (Arena owner) |
| 7 | Traits | `SemanticAnalyzer` | ❌ Not migrated | N/A | N/A | `traits` (PR-7) | ❌ Campaign 2 |
| 8 | Trait Impls | `SemanticAnalyzer` | ❌ Not migrated | N/A | N/A | `trait_impls` (PR-7) | ❌ Campaign 2 |
| 9 | Generics | `SemanticAnalyzer` | ❌ Not migrated | N/A | N/A | `generic_structs` (PR-7) | ❌ Campaign 2 |
| 10 | Type Aliases | `SemanticAnalyzer` | ❌ Not migrated | N/A | N/A | N/A | ❌ Campaign 2 |
| 11 | Imports | `SemanticAnalyzer` | ❌ Not migrated | N/A | N/A | `imported_programs` | ❌ Out of scope |
| 12 | Ownership | `N/A` | ❌ Not migrated | N/A | N/A | `ownership` | ❌ Out of scope |

*\* function_return_types is Execution Context, not pure Knowledge. SSOT is `function_registry.return_type`.*

## Producer vs Owner Status

| المقياس | قبل Campaign 2 | بعد PR-3 |
|---------|----------------|----------|
| Producer = Owner (قديم) | 12/12 | **11/12** |
| Producer ≠ Owner (جديد) | 0/12 | **1/12 (structs)** |
| Registration Queue (INV-12) | 0 | **1 (pending_structs)** |

## Arena Adoption %

```
Arena Adoption = Migrated Knowledge Types / Total Knowledge Types
               = 6 / 12
               = 50%
```

**Production Path Adoption** (types read by downstream consumers via Arena):
```
Production Adoption = 4 / 12 = 33%
```
(Struct Methods + Custom Destructors are not consumed externally)

## KPI: SemanticArena Adoption

| KPI | Before Campaign | After C1 | After C2-B1 (PR-3) | C2-B Target |
|-----|----------------|----------|---------------------|-------------|
| Arena Adoption % | 0% (0/12) | **50% (6/12)** | **50% (6/12)** | 100% (12/12) |
| Production Path Adoption | 0% (0/12) | **33% (4/12)** | **33% (4/12)** | 100% (12/12) |
| Producer/Owner Separation | 0/12 | 0/12 | **1/12** | 12/12 |
| Duplicate Sources of Truth | Many | **1** (function_registry) | **0** (structs محذوف) | 0 |
| Legacy Fields in Analyzer (Class A) | 12 | 12 | **11** | 0 |
| Active Invariants (INV-05–08, INV-12, INV-13) | 0 | **4** | **5** | لكل A |
| Registration Queue Elimination (INV-13) | N/A | N/A | **pending_structs فارغ** | 0 pending بعد نهاية Semantic |

## The Three Concepts: Owner / View / Cache

### Owner
The SemanticArena is the **Owner** of all migrated knowledge. It holds the single storage and provides the API. No other component may store a parallel copy.

**Examples:**
- `SemanticArena.function_registry` — Owner of function signatures
- `SemanticArena.types` — Owner of type definitions (struct, enum, etc.)
- `SemanticArena.custom_destructors` — Owner of destructor relationships

### View
A **View** is a read-only projection of Arena data built for a specific consumer. Views are constructed in `main.rs` (or by the consumer) and are thrown away after use. They are never the SSOT.

**Examples:**
- `structs_view` in `main.rs` — built via `iter_structs_legacy()`
- `enums_view` in `main.rs` — built via `iter_enums_legacy()`
- `function_return_types_view` in `main.rs` — built via `iter_function_registry()`

### Cache
A **Cache** is a performance optimization that stores Arena data in a different format. Caches are invalidated when the Arena changes. Currently no formal cache layer exists — all views are rebuilt each compilation.

## Events
- **2026-07-21**: PR-3 منجز. `SemanticAnalyzer` أصبح Producer (ليس Owner) لـ structs. `pending_structs` هو أول Registration Queue (INV-12).
