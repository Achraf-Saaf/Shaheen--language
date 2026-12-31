# 10 ABI

## 10.1 Calling Convention

The Shahin ABI follows the C ABI on each target platform:
- x86_64: System V AMD64 ABI
- aarch64: AAPCS64

## 10.2 Function Calls

Arguments are passed in registers according to platform convention.
Return values are passed in `rax`/`x0` or via sret pointer for structs.

## 10.3 Data Layout

| Type | Alignment | Size |
|------|-----------|------|
| عدد/صحيح64 | 8 | 8 |
| صحيح32 | 4 | 4 |
| عائم/عائم64 | 8 | 8 |
| عائم32 | 4 | 4 |
| منطق | 1 | 1 |
| حرف | 4 | 4 |
| بايت | 1 | 1 |
| نص | 8 | 16 (ptr+len) |
| خلاء | 1 | 0 |

## 10.4 Struct Layout

Structs are laid out in declaration order with natural alignment.
The compiler MAY insert padding for alignment.

## 10.5 Enum Layout

Enums use a discriminant + data layout.
The discriminant is the first field.

## 10.6 Invariants

- INV-30: ABI is stable across compiler versions for the same target
- INV-31: FFI symbols use the C ABI naming convention
