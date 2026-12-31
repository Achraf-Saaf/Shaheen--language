# 03 Types

## 3.1 Primitive Types

| Type | Description | Size |
|------|-------------|------|
| عدد | Unsigned integer (default) | 64-bit |
| صحيح32 | 32-bit signed integer | 32-bit |
| صحيح64 | 64-bit signed integer | 64-bit |
| عائم | Double-precision float | 64-bit |
| عائم32 | Single-precision float | 32-bit |
| منطق | Boolean | 8-bit |
| حرف | Unicode character | 32-bit |
| بايت | Byte | 8-bit |
| نص | UTF-8 string | heap |
| خلاء | Unit type | 0-bit |

## 3.2 Composite Types

### Structs

```
struct_type ::= IDENTIFIER '<' type_list '>'
type_list   ::= type (',' type)*
```

Structs are nominal types. Two structs are equal if and only if they have the same name and generic arguments.

### Enums

```
enum_type ::= IDENTIFIER '<' type_list '>'
```

Enums are nominal types. Each variant may carry associated data.

### References

```
ref_type ::= '&' 'متحرك'? type
```

References are either shared (`&T`) or mutable (`&mut T`).

### Pointers

```
ptr_type ::= '*' 'متحرك'? type
```

Pointers are unsafe. Dereferencing is only allowed in `unsafe` blocks.

### Arrays

```
array_type ::= '[' type ';' INTEGER ']'
```

Arrays have fixed size known at compile time.

### Option

```
optional_type ::= type '؟'
```

Equivalent to `Option<T>`.

### Function Types

```
fn_type ::= 'دالة' '(' type_list ')' '->' type
```

## 3.3 Type Inference

The compiler MUST infer types for:
- `let` bindings without explicit type annotation
- Closure return types
- Generic type arguments when they can be uniquely determined

The compiler MUST reject ambiguous inference.

## 3.4 Type Coercion

Implicit coercions are NOT permitted except:
- `&T` to `&U` when `T: Deref<Target = U>`
- Integer literals to any numeric type if the value fits

## 3.5 Invariants

- INV-09: All types have a canonical representation in the type table
- INV-10: Type equality is structural for primitives, nominal for structs/enums
- INV-11: No type alias creates a new type; it is transparent
