# 08 Pattern Matching

## 8.1 Match Expression

```
match_expr ::= 'طابق' expr '{' match_arm* '}'
match_arm  ::= pattern ('|' pattern)* ('إذا' expr)? '->' block
```

## 8.2 Patterns

```
pattern ::= literal_pattern
         | identifier_pattern
         | wildcard_pattern
         | struct_pattern
         | enum_pattern
         | tuple_pattern
         | slice_pattern
         | range_pattern
         | guard_pattern
```

## 8.3 Pattern Types

| Pattern | Syntax | Binds |
|---------|--------|-------|
| Literal | `42`, `"مرحبا"` | nothing |
| Identifier | `x`, `نقاط` | binds value to `x`/`نقاط` |
| Wildcard | `_` | nothing |
| Struct | `Point { x, y }` | binds fields |
| Enum | `Some(val)` | binds variant data |
| Tuple | `(a, b, c)` | binds elements |
| Slice | `[first, ..rest]` | binds first and tail |
| Range | `0..10` | nothing |
| Guard | `x إذا x > 0` | binds `x`, tests guard |

## 8.4 Exhaustiveness

Match expressions MUST be exhaustive.
The compiler reports non-exhaustive patterns as errors.

## 8.5 Refutability

- Irrefutable patterns: bindings, wildcards, struct patterns with all fields
- Refutable patterns: literal matches, Some/None, guards

## 8.6 Invariants

- INV-24: Every match expression covers all possible values of the scrutinee type
- INV-25: No pattern variable is bound more than once in the same arm
