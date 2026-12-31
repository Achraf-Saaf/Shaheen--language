# 09 Memory Model

## 9.1 Memory Layout

Stack: Local variables, function frames
Heap: Strings, arrays, structs with heap data
Static: Global constants, string literals

## 9.2 Allocation

Heap allocation is automatic for:
- `نص` (String)
- Arrays `[T; N]`
- Structs containing heap-allocated fields

Stack allocation for:
- Primitives
- References
- Small structs (<= 16 bytes)

## 9.3 Deallocation

RAII: Values are dropped when they go out of scope.
Drop order: Fields in declaration order, reverse of construction.

## 9.4 Zero-Cost Abstractions

Zero-cost abstractions MUST NOT introduce runtime overhead compared to equivalent unsafe code.

## 9.5 Invariants

- INV-26: Every allocation has exactly one deallocation
- INV-27: No use-after-free
- INV-28: No double-free
- INV-29: No memory leaks in safe code
