# 13 Visibility

## 13.1 Visibility Levels

| Modifier | Scope |
|----------|-------|
| (none) | Module-private |
| عام | Public |

## 13.2 Struct Fields

Struct fields are private by default.
Public fields are prefixed with `عام`.

```
ص نقطة {
    عام x: عدد,
    y: عدد
}
```

## 13.3 Trait Methods

Trait methods are public by default.
Implementations MUST match the trait's visibility.

## 13.4 Invariants

- INV-36: Private items are not accessible from other modules
- INV-37: Public items have stable interfaces
