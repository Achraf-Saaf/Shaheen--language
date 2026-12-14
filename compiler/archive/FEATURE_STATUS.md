# Feature Status - Compiler Reliability Initiative

This document tracks the maturity status of each language feature through the graduation pipeline.

## Graduation Pipeline

```
Unsupported → Experimental → Beta → Stable → Production
```

## Graduation Criteria

### Unsupported
- Feature is not implemented
- No tests exist
- Not planned for current release

### Experimental
- Basic implementation exists
- Some unit tests pass
- No Golden Program
- No Reproducer coverage
- May have known bugs
- API may change significantly

### Beta
- Implementation is mostly complete
- 80%+ unit tests pass
- At least 1 Golden Program
- Reproducer coverage for main use cases
- No critical bugs
- API is mostly stable
- Documentation exists

### Stable
- 100% unit tests pass
- Multiple Golden Programs
- Comprehensive Reproducer coverage
- Large regression coverage
- No known critical debt
- No regressions in last 3 releases
- API is stable
- Complete documentation
- Performance is acceptable

### Production
- All Stable criteria met
- No critical debt open
- No known regressions in last stabilization cycle
- Golden Program covering the feature
- At least one reproducer for any historical bugs related to the feature
- Extensive real-world usage
- Performance optimized
- Security audited
- Long-term support commitment

## Feature Status Matrix

| Feature | Status | Unit Tests | Golden Programs | Reproducers | Critical Debt | Regressions | Notes |
|---------|--------|------------|-----------------|-------------|---------------|-------------|-------|
| **Basic Types** | | | | | | | |
| Variables | Stable | 28/28 | 1 | 2 | 0 | 0 | |
| Integer (Number) | Stable | 34/34 | 1 | 3 | 0 | 0 | |
| Float (Decimal) | Stable | 15/15 | 1 | 2 | 0 | 0 | |
| Boolean | Stable | 12/12 | 1 | 2 | 0 | 0 | |
| Char | Stable | 8/8 | 1 | 1 | 0 | 0 | |
| String | Beta | 18/22 | 0 | 2 | 0 | 0 | Runtime issues |
| **Control Flow** | | | | | | | |
| If/Else | Stable | 24/24 | 1 | 3 | 0 | 0 | |
| While Loop | Stable | 18/18 | 1 | 2 | 0 | 0 | |
| For Loop | Stable | 21/21 | 1 | 2 | 0 | 0 | |
| Match/Switch | Beta | 28/31 | 0 | 3 | 0 | 0 | Edge cases |
| Break/Continue | Stable | 14/14 | 1 | 2 | 0 | 0 | |
| **Functions** | | | | | | | |
| Function Definition | Stable | 19/19 | 1 | 2 | 0 | 0 | |
| Function Call | Stable | 27/27 | 1 | 3 | 0 | 0 | |
| Return Values | Stable | 16/16 | 1 | 2 | 0 | 0 | |
| Parameters | Stable | 18/18 | 1 | 2 | 0 | 0 | |
| Closures | Beta | 18/22 | 0 | 2 | 0 | 0 | Runtime issues |
| Nested Functions | Beta | 12/15 | 0 | 1 | 0 | 0 | |
| **Data Structures** | | | | | | | |
| Structs | Stable | 36/36 | 1 | 4 | 0 | 0 | |
| Struct Field Access | Stable | 24/24 | 1 | 2 | 0 | 0 | |
| Struct Literal | Stable | 18/18 | 1 | 2 | 0 | 0 | |
| Enums | Beta | 23/25 | 0 | 2 | 0 | 0 | Edge cases |
| Enum Variants | Stable | 14/14 | 1 | 1 | 0 | 0 | |
| Arrays | Beta | 27/41 | 1 | 4 | 0 | 0 | Ownership signatures |
| Array Indexing | Beta | 8/12 | 0 | 2 | 0 | 0 | Bounds checking |
| Array Length | Stable | 8/8 | 1 | 1 | 0 | 0 | |
| Array Set | Beta | 6/10 | 0 | 2 | 0 | 0 | Runtime issues |
| Array Push | Experimental | 3/6 | 0 | 1 | 0 | 0 | |
| **Ownership** | | | | | | | |
| Move Semantics | Stable | 22/22 | 1 | 3 | 0 | 0 | |
| Borrow Checker | Beta | 16/18 | 0 | 2 | 0 | 0 | NLL validation |
| Use After Move | Stable | 14/14 | 1 | 2 | 0 | 0 | |
| **Advanced Features** | | | | | | | |
| Generics (Types) | Experimental | 12/28 | 0 | 1 | 0 | 0 | TypeVar resolution |
| Generics (Functions) | Experimental | 15/33 | 0 | 1 | 0 | 0 | TypeVar resolution |
| Traits | Experimental | 34/52 | 0 | 3 | 0 | 0 | Trait resolution |
| Trait Bounds | Beta | 14/19 | 0 | 2 | 0 | 0 | |
| Trait Implementation | Beta | 16/24 | 0 | 2 | 0 | 0 | |
| Method Dispatch | Experimental | 10/18 | 0 | 1 | 0 | 0 | Vtable generation |
| Pattern Matching | Experimental | 8/15 | 0 | 1 | 0 | 0 | |
| **Modules & Imports** | | | | | | | |
| Module System | Stable | 16/16 | 1 | 2 | 0 | 0 | |
| Imports | Stable | 14/14 | 1 | 2 | 0 | 0 | |
| Visibility | Stable | 12/12 | 1 | 1 | 0 | 0 | |
| **Standard Library** | | | | | | | |
| I/O (print, read) | Beta | 14/19 | 0 | 2 | 0 | 0 | Runtime issues |
| File Operations | Experimental | 8/15 | 0 | 1 | 0 | 0 | Runtime issues |
| Math Functions | Beta | 10/12 | 0 | 2 | 0 | 0 | |
| String Operations | Experimental | 6/18 | 0 | 1 | 0 | 0 | Runtime issues |
| Time Functions | Experimental | 4/8 | 0 | 1 | 0 | 0 | |

## Status Summary

| Status | Count | Percentage |
|--------|-------|------------|
| Stable | 24 | 48% |
| Beta | 12 | 24% |
| Experimental | 14 | 28% |
| Unsupported | 0 | 0% |
| **Total** | 50 | 100% |

## Graduation Roadmap

### Q3 2026 (Current Quarter)
**Target: Move 5 features from Experimental to Beta**
1. Array Push → Beta
2. Generics (Types) → Beta
3. Generics (Functions) → Beta
4. Traits → Beta
5. Pattern Matching → Beta

**Target: Move 3 features from Beta to Stable**
1. String → Stable
2. Match/Switch → Stable
3. Enums → Stable

### Q4 2026
**Target: Move 5 features from Experimental to Beta**
1. Method Dispatch → Beta
2. String Operations → Beta
3. File Operations → Beta
4. Time Functions → Beta
5. Nested Functions → Stable

**Target: Move 3 features from Beta to Stable**
1. Arrays → Stable
2. Closures → Stable
3. Borrow Checker → Stable

### Q1 2027
**Target: Move remaining Experimental features to Beta**
1. All remaining Experimental → Beta

**Target: Move 5 features from Beta to Stable**
1. Trait Bounds → Stable
2. Trait Implementation → Stable
3. I/O → Stable
4. Math Functions → Stable
5. Array Indexing → Stable

### Q2 2027
**Target: Achieve 80% Stable features**
- Goal: 40/50 features Stable
- Remaining 10 features in Beta

## Blocking Issues

### High Priority (Block Beta → Stable)
1. **Array Operations** - Missing ownership signatures for array_set
2. **String Operations** - Runtime crashes in string manipulation
3. **Generics** - TypeVar resolution not working in MIR/LLVM stages
4. **Traits** - Trait resolution and vtable generation incomplete
5. **Runtime** - Multiple runtime crashes with complex operations

### Medium Priority (Block Experimental → Beta)
1. **Method Dispatch** - Vtable generation not implemented
2. **Pattern Matching** - Complex pattern matching not implemented
3. **File Operations** - Runtime issues with file I/O
4. **Time Functions** - Runtime issues with time operations

## Last Updated
2026-08-03
