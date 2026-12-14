# 14 Macros

## 14.1 Status

Macros are planned but not yet implemented.

## 14.2 Planned Design

```
macro_rules! اسم {
    (pattern) => { expansion };
}
```

## 14.3 Constraints

- Macros MUST be hygienic
- Macros MUST expand before type checking
- Macros MUST NOT break source mapping

## 14.4 Invariants

- INV-38: Macro expansion is deterministic
- INV-39: Macro names do not conflict with variable names
