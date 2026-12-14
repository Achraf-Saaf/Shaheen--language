# Compiler Capability Matrix

This matrix tracks the stability of each language feature across all compiler stages.

## Legend
- ✅ Stable: Fully implemented and tested
- 🟡 Partial: Partially implemented or has known issues
- 🔴 Broken: Not working or has critical bugs
- ❌ Not Implemented: Feature not yet implemented
- 🟢 Experimental: Implemented but not production-ready

## Capability Matrix

| Capability | Parser | Semantic | MIR | LLVM | Runtime | Status | Notes |
|------------|--------|----------|-----|------|---------|--------|-------|
| **Basic Types** | | | | | | | |
| Integer (Number) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Float (Decimal) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Boolean | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Char | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| String | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | Runtime issues |
| **Control Flow** | | | | | | | |
| If/Else | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| While Loop | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| For Loop | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Match/Switch | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Break/Continue | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| **Functions** | | | | | | | |
| Function Definition | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Function Call | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Return Values | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Parameters | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Closures | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | Runtime issues |
| **Data Structures** | | | | | | | |
| Structs | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Struct Field Access | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Struct Literal | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Enums | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Enum Variants | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Arrays | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | Debt-002, runtime issues |
| Array Indexing | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | Ownership signatures missing |
| Array Length | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | Runtime issues |
| Array Set | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | Ownership signatures missing |
| **Ownership** | | | | | | | |
| Move Semantics | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Borrow Checker | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | NLL validation |
| Use After Move | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | Detected correctly |
| **Advanced Features** | | | | | | | |
| Generics (Types) | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | TypeVar resolution issues |
| Generics (Functions) | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | TypeVar resolution issues |
| Traits | ✅ | ✅ | 🟡 | 🟡 | 🔴 | Experimental | Trait resolution WIP |
| Trait Bounds | ✅ | ✅ | 🟡 | 🟡 | 🔴 | Experimental | |
| Trait Implementation | ✅ | ✅ | 🟡 | 🟡 | 🔴 | Experimental | |
| Method Dispatch | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Partial | Vtable generation |
| Pattern Matching | ✅ | 🟡 | 🟡 | 🟡 | 🔴 | Under Investigation | |
| **Operators** | | | | | | | |
| Arithmetic (+, -, *, /) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Comparison (<, >, <=, >=) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | Fixed bug in mir_to_ir.rs |
| Equality (==, !=) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Logical (&&, \|\|, !) | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| **Modules & Imports** | | | | | | | |
| Module System | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Imports | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| Visibility | ✅ | ✅ | ✅ | ✅ | ✅ | Stable | |
| **Standard Library** | | | | | | | |
| I/O (print, read) | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | Runtime issues |
| File Operations | ✅ | ✅ | ✅ | ✅ | 🔴 | Partial | Runtime issues |
| Math Functions | ✅ | ✅ | ✅ | ✅ | 🟡 | Partial | Runtime issues |
| String Operations | ✅ | ✅ | ✅ | ✅ | 🔴 | Partial | Runtime issues |
| Time Functions | ✅ | ✅ | ✅ | ✅ | 🔴 | Partial | Runtime issues |

## Critical Issues Blocking Stability

1. **Array Operations** - Missing ownership signatures for `array_set` and `array_get`
2. **Generics** - TypeVar resolution not working in MIR/LLVM stages
3. **Runtime** - Multiple runtime crashes with complex operations
4. **String Operations** - Runtime crashes in string manipulation

## Stabilization Priorities

1. **High Priority** (blocks basic functionality):
   - Fix array ownership signatures
   - Fix runtime crashes in basic operations

2. **Medium Priority** (blocks advanced features):
   - Complete TypeVar resolution for generics
   - Fix trait resolution and vtable generation

3. **Low Priority** (nice to have):
   - Complete standard library runtime
   - Optimize performance

## Last Updated
2026-08-03
