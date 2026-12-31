# Campaign 1.5 — API Convergence

> آخر تحديث: 2026-07-19
> Transition: SemanticAnalyzer → SemanticArena as the canonical API surface

## C1.5-S1: API Surface Audit

### SemanticArena Public API

| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `new()` | Construction | — | `Self` | ✅ Stable |
| `analyze(arena, root, pool)` | Analysis | `&Arena<Node>, NodeId, &InternPool` | `()` | ✅ Stable |
| `type_of(node)` | Resolution | `NodeId` | `Option<TypeId>` | ✅ Stable |
| `resolve(name)` | Resolution | `SymbolId` | `Option<&Declaration>` | ✅ Stable |

**Type System (modern, TypeId-based):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `intern_type(kind)` | Type Write | `ArenaTypeKind` | `TypeId` | ✅ Stable |
| `register_type(kind)` | Type Write | `ArenaTypeKind` | `TypeId` | ✅ Stable |
| `lookup_type(name, pool)` | Type Read | `&str, &InternPool` | `Option<&ArenaTypeKind>` | ✅ Stable |

**Type System (legacy conversion):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `shahin_type_to_type_id(ty, pool)` | Conversion | `&ShahinType, &mut InternPool` | `TypeId` | ⚠️ Campaign 2 |
| `type_id_to_shahin_type(id, pool)` | Conversion | `TypeId, &InternPool` | `ShahinType` | ⚠️ Campaign 2 |

**Functions:**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `register_function_legacy(name, params, ret, pool)` | Write | `&str, Vec<ShahinType>, ShahinType, &mut InternPool` | `()` | ⚠️ Legacy |
| `lookup_function_legacy(name, pool)` | Read | `&str, &InternPool` | `Option<(Vec<ShahinType>, ShahinType)>` | ⚠️ Legacy |
| `has_function_legacy(name, pool)` | Query | `&str, &InternPool` | `bool` | ⚠️ Legacy |
| `register_function_id(symbol, sig)` | Write | `SymbolId, FunctionSignature` | `()` | ✅ Stable |
| `lookup_function_id(symbol)` | Read | `SymbolId` | `Option<&FunctionSignature>` | ✅ Stable |
| `has_function_id(symbol)` | Query | `SymbolId` | `bool` | ✅ Stable |
| `iter_function_registry()` | View | — | `impl Iterator<Item=(&SymbolId, &FunctionSignature)>` | ✅ Stable |
| `lookup_function_return_type_legacy(name, pool)` | Read | `&str, &InternPool` | `Option<ShahinType>` | ⚠️ Legacy |

**Structs (legacy wrappers):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `register_struct_legacy(name, fields, pool)` | Write | `&str, Vec<(String, ShahinType)>, &mut InternPool` | `()` | ⚠️ Legacy |
| `lookup_struct_legacy(name, pool)` | Read | `&str, &InternPool` | `Option<Vec<(String, ShahinType)>>` | ⚠️ Legacy |
| `has_struct_legacy(name, pool)` | Query | `&str, &InternPool` | `bool` | ⚠️ Legacy |
| `iter_structs_legacy(pool)` | View | `&InternPool` | `Vec<(String, Vec<(String, ShahinType)>)>` | ⚠️ Legacy |

**Enums (legacy wrappers):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `register_enum_legacy(name, variants, pool)` | Write | `&str, Vec<EnumVariantInfo>, &mut InternPool` | `()` | ⚠️ Legacy |
| `lookup_enum_legacy(name, pool)` | Read | `&str, &InternPool` | `Option<Vec<EnumVariantInfo>>` | ⚠️ Legacy |
| `has_enum_legacy(name, pool)` | Query | `&str, &InternPool` | `bool` | ⚠️ Legacy |
| `iter_enums_legacy(pool)` | View | `&InternPool` | `Vec<(String, Vec<EnumVariantInfo>)>` | ⚠️ Legacy |

**Struct Methods (legacy):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `register_struct_method_legacy(...)` | Write | `&str, &str, Vec<ShahinType>, ShahinType` | `()` | ⚠️ Legacy |
| `register_struct_methods_bulk_legacy(...)` | Write | `&str, HashMap<...>` | `()` | ⚠️ Legacy |
| `lookup_struct_method_legacy(...)` | Read | `&str, &str` | `Option<&(Vec<ShahinType>, ShahinType)>` | ⚠️ Legacy |
| `has_struct_methods_legacy(name)` | Query | `&str` | `bool` | ⚠️ Legacy |
| `get_struct_methods_legacy(name)` | Read | `&str` | `Option<&HashMap<...>>` | ⚠️ Legacy, naming exception |
| `iter_struct_methods_legacy()` | View | — | `Vec<(String, HashMap<...>)>` | ⚠️ Legacy |

**Custom Destructors (new API, already follows convention):**
| Method | Category | Parameters | Returns | Status |
|--------|----------|------------|---------|--------|
| `register_destructor(type, func)` | Write | `&str, &str` | `()` | ✅ Stable |
| `lookup_destructor(type)` | Read | `&str` | `Option<&str>` | ✅ Stable |
| `has_destructor(type)` | Query | `&str` | `bool` | ✅ Stable |

### Naming Exceptions to Fix
1. `get_struct_methods_legacy` → should be `lookup_struct_methods_legacy` (uses `get` instead of `lookup`)
2. `register_struct_method_legacy` (singular) → consistent with field name `struct_methods` (plural)

---

## C1.5-S2: Helper Classification

### SemanticAnalyzer Helpers — Classification

#### Category 1: Pure Wrappers (delete now — no added logic)
Helpers that delegate to arena with no branching, no legacy fallback, no business logic.

| Helper | Call | Reason |
|--------|------|--------|
| `get_function_type(name)` | `with_arena().flatten()` | Only arena, no legacy. **Also dead code.** |
| `get_function_return_type(name)` | arena + legacy fallback | **Dead code** (warning: unused) |
| `for_each_enum(f)` | arena iter + legacy iter | **Dead code** (warning: unused) |
| `get_struct_methods_owned(name)` | arena lookup + legacy lookup | **Dead code** (warning: unused) |
| `iter_struct_methods()` | arena iter + legacy iter | **Dead code** (warning: unused) |
| `has_destructor(name)` | arena check + legacy check | **Dead code** (warning: unused) |
| `lookup_destructor(name)` | arena lookup + legacy lookup | **Dead code** (warning: unused) |

#### Category 2: Compatibility Wrappers (keep until C5 — TD-032)
Helpers that branch between arena and legacy fallback with no additional business logic.

| Helper | Arena API | Legacy Fallback |
|--------|-----------|-----------------|
| `add_function(name, params, ret)` | `register_function_legacy` | `defined_functions.insert` |
| `get_function(name)` | `lookup_function_legacy` | `defined_functions.get` |
| `has_function(name)` | `has_function_legacy` | `defined_functions.contains_key` |
| `add_struct(name, fields)` | `register_struct_legacy` | `structs.insert` |
| `get_struct(name)` | `lookup_struct_legacy` | `structs.get` |
| `has_struct(name)` | `has_struct_legacy` | `structs.contains_key` |
| `for_each_struct(f)` | `iter_structs_legacy` | `structs.iter` |
| `add_enum(name, variants)` | `register_enum_legacy` | `enums.insert` |
| `get_enum(name)` | `lookup_enum_legacy` | `enums.get` |
| `has_enum(name)` | `has_enum_legacy` | `enums.contains_key` |
| `add_struct_method(...)` | `register_struct_method_legacy` | `struct_methods.entry.insert` |
| `set_struct_methods(...)` | `register_struct_methods_bulk_legacy` | `struct_methods.insert` |
| `get_struct_method(...)` | `lookup_struct_method_legacy` | `struct_methods.get.get` |
| `has_struct_methods_for_struct(name)` | `has_struct_methods_legacy` | `struct_methods.contains_key` |
| `register_destructor(type, func)` | `register_destructor` | `custom_destructors.insert` |

#### Category 3: Business Logic (keep — adds validation, transformation, or dual semantics)
Helpers that do more than delegate.

| Helper | Added Logic | Reason to Keep |
|--------|-------------|----------------|
| `add_function_return_type(name, ret)` | Dual write: always writes to legacy `function_return_types` regardless of arena mode | Execution Context, not pure Knowledge |
| `has_function_return_type(name)` | Checks `@name` prefix logic in addition to arena/legacy | Complex query semantics |

---

## C1.5-S3: Removal Candidates

### Immediate Deletions (Pure Wrappers + Dead Code)
The following helpers are unused and/or pure wrappers. They will be removed:

1. `get_function_type` — Category 1, dead code
2. `get_function_return_type` — Category 1, dead code
3. `for_each_enum` — Category 1, dead code
4. `get_struct_methods_owned` — Category 1, dead code
5. `iter_struct_methods` — Category 1, dead code
6. `has_destructor` — Category 1, dead code
7. `lookup_destructor` — Category 1, dead code

Total: 7 removals. Legacy field count: 14 → 14 (helpers are not fields, but the unused code shrinks).
Post-C5 removals (all Category 2): ~15 helpers eliminated when old pipeline is removed.

### Renames (API Consistency)
- `get_struct_methods_legacy` → `lookup_struct_methods_legacy` (rename, no semantic change)

---

## C1.5-S4: API Freeze Declaration

After S3 is complete, the following APIs are declared **SemanticArena API v1 — Stable**:

### Modern API (TypeId-based, SymbolId-based)
```
intern_type(kind) → TypeId
register_type(kind) → TypeId
lookup_type(name, pool) → Option<&ArenaTypeKind>
register_function_id(symbol, sig)
lookup_function_id(symbol) → Option<&FunctionSignature>
has_function_id(symbol) → bool
iter_function_registry() → impl Iterator
type_of(node) → Option<TypeId>
resolve(name) → Option<&Declaration>
```

### Destructor API (stable convention)
```
register_destructor(type, func)
lookup_destructor(type) → Option<&str>
has_destructor(type) → bool
```

### Legacy API (frozen, not to be extended — removed in C5)
All `_legacy` methods: frozen. No new `_legacy` methods may be added without Architecture Board approval.

**Freeze Rules:**
1. No existing API method may be renamed or have its signature changed without Architecture Board approval.
2. No new `_legacy` methods may be added.
3. New API methods must follow the `{verb}_{noun}` convention:
   - `register_*` for writes
   - `lookup_*` for reads (single item)
   - `has_*` for existence checks
   - `iter_*` for collection iteration
4. All new API methods must be backed by TypeId (not ShahinType).
5. Direct field access (`arena.field`) from outside `semantic_arena.rs` is forbidden (INV-08).
