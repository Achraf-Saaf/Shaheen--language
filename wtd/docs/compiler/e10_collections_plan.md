# E1.10 Collections — Architecture Plan

**Scope:** `مصفوفه<ت>` / `قائمة<ت>` / `خريطة<ت، ق>` as builtin generic types
**Principle:** Foundation only (create/push/get/set/len/remove/iterate), NOT full API
**Gate target:** 9–12 tests proving monomorphization, ownership, dedup, ABI, Option/Result integration

---

## THE ONE QUESTION

> هل تُولّد `مصفوفه<عدد>` و `مصفوفه<نص>` كنوعين مختلفين حقيقيين — مع نسخ（monomorphization）صحيح، وملكية صحيحة للعناصر، وتمثيل ABI واضح في C runtime — دون ثغرات؟

---

## Key design decisions

### D1: Three semantic types, shared runtime representation
The compiler preserves three distinct semantic collection types. Their runtime
representation may share the **existing** `ShahinArray` struct in `runtime.c`:
```c
typedef struct {
    int64_t length;
    int64_t capacity;
    int64_t element_size;
    uint8_t* data;
} ShahinArray;
```
- `مصفوفه<ت>` — array type; element_size = `sizeof(T)`
- `قائمة<ت>` — distinct list type, not a semantic alias for Array
- `خريطة<ت، ق>` — distinct map type; element_size = `sizeof(Key) + sizeof(Val)` (tuple-like)

The compiler tracks the generic type parameters to compute correct element sizes. The C runtime sees only raw bytes.

### D2: Dedicated semantic identity
| Collection | ArenaTypeKind | Notes |
|---|---|---|
| `مصفوفه<عدد>` | `Array(Number, None)` | Existing variant, already dynamic |
| `قائمة<نص>` | `List(Str)` | Dedicated list variant |
| `خريطة<نص، عدد>` | `Map(Str, Number)` | Dedicated map variant |

List and Map preserve their own semantic identity through type resolution.
At the MIR boundary they are represented as named generic types, so later
lowering must continue to distinguish them by normalized name and arity.

### D3: Registration pattern (mirrors enums)
`register_builtin_generic_collections()` in `semantic_arena.rs`:
1. Register generic params: `["ت"]` for مصفوفه/قائمة, `["ت","ق"]` for خريطة
2. Register struct methods: `push`, `get`, `set`, `len`, `remove`
3. Register type names: `"مصفوفه"`, `"قائمة"`, `"خريطة"` as SymbolKind::Type
4. Register the appropriate dedicated collection type as the base type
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
| `م.-push(قيمة)` | `shahin_array_push_move(m, &value, element_size)` |
| `م.-get(مؤشر)` | `shahin_array_copy_out(m, index, &dst, element_size)` |
| `م-set(مؤشر, قيمة)` | `shahin_array_copy_in(m, index, &src, element_size)` |
| `م-len()` | `shahin_array_length(m)` |
| `م-remove(مؤشر)` | `shahin_array_remove(m, index, element_size)` |

Element size is computed from the concrete type at MIR time:
- `Number` → 8, `Boolean` → 1, `Str` → 8 (pointer), `Char` → 4
- Nested generic → sum of field sizes
- `خيار<ت>` → 16 (tag + data slot)

### D7: Ownership for collection elements
- The runtime's copy-in, copy-out, push, and remove primitives move raw bytes; they do not implement `Copy`, move, borrow, or element-replacement drop semantics.
- Array/List handle destruction now walks elements in compiler-generated IR and recursively drops owned fields before releasing the backing buffer. Borrowed `Ref` fields are not destroyed.
- This final-handle destruction does not by itself make mutation or retrieval of owning elements safe. Those operations must remain unsupported for owning element types until the compiler enforces a move/borrow contract and drops replaced/removed values exactly once.
- `shahin_array_drop_elements` cannot infer ownership from raw bytes and therefore only frees the array storage. Do not use it as a typed element destructor.
- The runtime now also exposes explicit ownership primitives: `shahin_array_push_move`, `shahin_array_replace_move`, `shahin_array_take`, `shahin_array_remove_drop`, and `shahin_array_free_with_drop`. `push_move` reports success and clears the source only after a successful append; replacement/take/remove similarly report success and preserve the source on failure. Callers must pass a compiler-generated element destructor where applicable; legacy raw-copy primitives are only valid for `Copy` elements.
- The direct `مصفوفه_اضف` builtin records an owning argument as a canonical `Move` and lowers it to `Operand::Move`. Its current pointer-sized runtime wrapper verifies that append succeeded and aborts on failure because this legacy ABI cannot report a recoverable transfer failure. The callback-aware typed push API remains the target for general typed lowering.
- Semantic analysis rejects raw `مصفوفه_احصل` and `مصفوفه_عين` access when element ownership is required or the element type is unresolved. This is a safety gate, not a borrow/take/replace implementation; Copy elements remain supported by the legacy operations.
- `shahin_dict_new_owned` installs a type-specific destructor used on replacement, deletion, and final dictionary destruction. `shahin_dict_add_owned` consumes the value on all paths, destroying it if insertion fails. The current `void*` value representation is limited to pointer-valued entries; generic non-pointer `Map<K,V>` operations are not yet wired to this ABI.
- These callback-enabled APIs are a runtime contract, not yet the source-level Array/List/Map lowering path. Until lowering is connected to them, do not treat owning-element mutation or retrieval as supported.

**Current limitation:** Map handles use the runtime dictionary destructor, which frees dictionary-owned keys and entries. Its values are opaque `void*` handles, so recursive value destruction remains unsupported until the Map value ownership and representation contract is implemented.

### D8: sret convention
Collection methods that return elements use the **same sret convention** as structs/enums:
- `م.get(i)` returns element by value (if Copy) or by sret (if large struct)
- `م.push(v)` returns void
- `م.len()` returns i64

### D9: Instance identity
Concrete collection types retain their element/key/value types. Array, List,
and Map remain distinct semantic types; identical annotations of the same
collection and parameters should resolve consistently.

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
