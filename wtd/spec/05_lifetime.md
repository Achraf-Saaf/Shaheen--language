# 05 Lifetime

## 5.1 Lifetime Annotations

```
lifetime ::= '\'' IDENTIFIER
```

Lifetime annotations describe the relationship between the lifetimes of references.

## 5.2 Lifetime Bounds

```
lifetime_bound ::= lifetime ':' lifetime
```

A lifetime bound `'a: 'b` means `'a` outlives `'b`.

## 5.3 Lifetime Elision

See 04_ownership.md 4.3 for elision rules.

## 5.4 Static Lifetime

The `'ثابت` lifetime lasts for the entire program execution.

## 5.5 Invariants

- INV-16: All references point to valid memory for their entire lifetime
- INV-17: Lifetime subtyping is a partial order
