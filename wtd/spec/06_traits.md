# 06 Traits

## 6.1 Trait Definition

```
trait_decl ::= 'صفة' IDENTIFIER generic_params? '{' trait_method* '}'
trait_method ::= function_decl (';' | block)
```

## 6.2 Trait Implementation

```
impl_block ::= 'تطبيق' IDENTIFIER ('for' IDENTIFIER)? '{' impl_item* '}'
impl_item ::= function_decl
```

## 6.3 Built-in Traits

| Trait | Description |
|-------|-------------|
| نسخ_مباشر | Types that can be copied bitwise |
| نسخ | Types that can be cloned |
| تصحيح | Debug formatting |
| قابل_للطباعة | Display formatting |
| حذف | Destructor |

## 6.4 Trait Bounds

Trait bounds constrain generic type parameters:

```
fn foo<T: قابل_للطباعة>(x: T) { ... }
```

## 6.5 Supertraits

```
trait B: A { ... }
```

`B` requires `A` to be implemented.

## 6.6 Default Methods

Traits may provide default implementations:

```
صفة قابل_للوصف {
    دالة وصف(ذات) كـ نص {
        ارجع "وصف افتراضي"
    }
}
```

## 6.7 Invariants

- INV-18: Every trait method has a unique name within the trait
- INV-19: A type implements a trait at most once
- INV-20: Default methods are type-checked in trait scope
