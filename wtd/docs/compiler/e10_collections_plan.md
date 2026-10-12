# E1.10 Collections — Architecture Plan

**Scope:** `مصفوفه<ت>` / `قائمة<ت>` / `خريطة<ت، ق>` as builtin generic types
**Principle:** Foundation only (create/push/get/set/len/remove/iterate), NOT full API
**Gate target:** 9–12 tests proving monomorphization, ownership, dedup, ABI, Option/Result integration

---

## THE ONE QUESTION

> هل تُولّد `مصفوفه<عدد>` و `مصفوفه<نص>` كنوعين مختلفين حقيقيين — مع نسخ（monomorphization）صحيح، وملكية صحيحة للعناصر، وتمثيل ABI واضح في C runtime — دون ثغرات؟

---

## Key design decisions

### D1: Three names, one runtime
All three collections map to the **existing** `ShahinArray` struct in `runtime.c`:
```c
typedef struct {
    int64_t length;
    int64_t capacity;
    int64_t element_size;
    uint8_t* data;
} ShahinArray;
```
- `مصفوفه<ت>` — primary; element_size = `sizeof(T)`
- `قائمة<ت>` — alias; same runtime, different display name
- `خريطة<ت، ق>` — element_size = `sizeof(Key) + sizeof(Val)` (tuple-like)

The compiler tracks the generic type parameters to compute correct element sizes. The C runtime sees only raw bytes.

### D2: ArenaTypeKind reuse (no new variants)
| Collection | ArenaTypeKind | Notes |
|---|---|---|
| `مصفوفه<عدد>` | `Array(Number, None)` | Existing variant, already dynamic |
| `قائمة<نص>` | `Array(Str, None)` | Same variant, different display |
| `خريطة<نص، عدد>` | `Array(Struct(key,val), None)` | Struct-valued elements |

The `Generic` wrapper (`Generic(SymbolId("مصفوفه"), [Number])`) is used for the **user-facing named type** and for the `struct_type_args` lookup. But the **inner representation** is always `Array(element_tid, None)`.

### D3: Registration pattern (mirrors enums)
`register_builtin_generic_collections()` in `semantic_arena.rs`:
1. Register generic params: `["ت"]` for مصفوفه/قائمة, `["ت","ق"]` for خريطة
2. Register struct methods: `push`, `get`, `set`, `len`, `remove`
3. Register type names: `"مصفوفه"`, `"قائمة"`, `"خريطة"` as SymbolKind::Type
4. Register the `Array(element, None)` as the base type
5. NO instantiation request pushed ([INV-E10-1]: collection instances generate NO instantiation requests — they have no user code to monomorphize)

### D4: Constructor dispatch (new path in visit_call_expression)
When `visit_call_expression` sees identifier `مصفوفه` or `انشئ_مصفوفه`:
1. Evaluate argument (initial capacity or element count)
2. Return type = `Array(argument_type, None)` — if called as `مصفوفه(5)`, type is `Array(Unknown, None)`
3. If called with explicit type param: `مصفوفه<عدد>(10)` → `Array(Number, None)`

When used as annotation: `متغير س: مصفوفه<عدد>` → resolves to `Array(Number, None)`.

### D5: Method dispatch (new builtin method path)
Add a **Path E** to `visit_method_call` for builtin collections:
```
Path E (builtin collection method):
  if receiver type is Array(...) or Generic("مصفوفه"|"قائمة"|"خريطة", _):
    1. Store MethodResolution::BuiltinCollectionMethod(name)
    2. Set return type from method signature table
    3. NO instantiation request (runtime handles it)
```

### D6: MIR lowering (builtin collection → C runtime)
In `arena_to_mir.rs`, detect `MethodResolution::BuiltinCollectionMethod` and emit C function calls directly:

| Shahin call | C runtime call |
|---|---|
| `م.-push(قيمة)` | `shahin_array_push_copy(m, &value, element_size)` |
| `م.-get(مؤشر)` | `shahin_array_copy_out(m, index, &dst, element_size)` |
| `م-set(مؤشر, قيمة)` | `shahin_array_copy_in(m, index, &src, element_size)` |
| `م-len()` | `shahin_array_length(m)` |
| `م-remove(مؤشر)` | `shahin_array_remove(m, index, element_size)` |

Element size is computed from the concrete type at MIR time:
- `Number` → 8, `Boolean` → 1, `Str` → 8 (pointer), `Char` → 4
- Nested generic → sum of field sizes
- `خيار<ت>` → 16 (tag + data slot)

### D7: Ownership for collection elements
- **مصفوفه<عدد>**: elements are Copy — `get` returns a copy, `remove` drops the slot
- **مصفوفه<نص>**: elements are owned — `get` returns a reference (borrow), `remove` drops the string
- **مصفوفه<خيار< عدد>>**: enum instances are Copy (fixed-size struct) — returns by value
- Drop of the array itself calls `shahin_array_drop_elements` (frees each owned element)

### D8: sret convention
Collection methods that return elements use the **same sret convention** as structs/enums:
- `م.get(i)` returns element by value (if Copy) or by sret (if large struct)
- `م.push(v)` returns void
- `م.len()` returns i64

### D9: Instance dedup
Collection types reuse the **existing** instance cache:
- `مصفوفه<عدد>` and `مصفوفه<عدد>` → same TypeId (dedup via `named_types` map)
- `مصفوفه<عدد>` and `مصفوفه<نص>` → different TypeIds

No new dedup mechanism needed — `intern_type(Array(Number, None))` already deduplicates.

### D10: No unresolved TypeVars in MIR
At IR emission time, every collection type must have all TypeVars resolved:
- `مصفوفه<ت>` (annotation only) → TypeVar remains → MIR emission skips (template, per E1.7-E)
- `مصفوفه<عدد>` (after inference/call) → TypeVar resolved to Number → MIR emits with element_size=8

---

## Files to change

| File | Changes |
|------|---------|
| `src/semantic_arena.rs` | `register_builtin_generic_collections()`; collection ctor dispatch in `visit_call_expression`; Path E in `visit_method_call`; `is_collection_base()` helper; method signature table for collections |
| `src/arena_to_mir.rs` | `lower_builtin_collection_method()` — maps collection methods to C runtime calls; element_size computation |
| `src/mir_to_ir.rs` | No major changes — existing C function call lowering handles the runtime calls |
| `src/builtin_registry.rs` | Collection method signatures (ownership + return types) |
| `src/parser.rs` | No changes needed — `parse_type_name` already handles `مصفوفه<ت>` via angular syntax |
| `tests/e10_collection_contracts.rs` | Gate tests (9-12) |

---

## Gate tests plan

| Gate | What it proves |
|------|---------------|
| e10_01 | `مصفوفه<عدد>` MIR has typed array ops (element_size=8) |
| e10_02 | `مصفوفه<نص>` MIR has pointer ops (element_size=8) — different from number |
| e10_03 | Executable: push + get + len works for مصفوفه<عدد> |
| e10_04 | Executable: push + get + len works for مصفوفه<نص> |
| e10_05 | `مصفوفه<خيار< عدد>>` — nested generic inside collection |
| e10_06 | `خريطة<نص، عدد>` — two-parameter collection |
| e10_07 | Ownership: مصفوفه<نص> drop frees strings (no leak) |
| e10_08 | Dedup: two `مصفوفه<عدد>` annotations produce same TypeId |
| e10_09 | Capstone: real program using collections → correct executable output |

---

## Adversarial testing contract (Team 2)

Test categories to attempt AFTER Team 1 implementation:

1. **Generic nesting**: `مصفوفه<مصفوفه< عدد>>`, `مصفوفه<خيار< قائمة<نص>>>`
2. **Ownership inside collections**: `مصفوفه<نص>` move semantics, `مصفوفه<خيار<نص>>` drop
3. **Dedup correctness**: `مصفوفه<عدد>` × 3 calls → 1 instance; `مصفوفه<نص>` → separate
4. **Mixed types**: `خريطة<خيار<نص>, قائمة< عدد>>`
5. **Option<Result<...>> in collections**: `مصفوفه<نتيجه<نص، عدد>>`
6. **ABI correctness**: element_size matches actual type layout
7. **Empty collections**: `مصفوفه<عدد>.len()` == 0

---

## Implementation order

1. Register collections (semantic_arena)
2. Ctor dispatch (visit_call_expression)
3. Method resolution (visit_method_call Path E)
4. MIR lowering (arena_to_mir)
5. Element size computation
6. Ownership tracking
7. Gate tests
8. Regression
