# TypeVar Flow Audit Report

## Test Case
`tests/reproducers/array_generic.sha`
```shahin
هيكل صندوق<ت> {
    قيمة: ت
}

دالة رئيسي() {
    متغير ص = صندوق { قيمة: 42 }
    اطبع(ص.قيمة)
}
```

## Audit Results

### Stage 1: Semantic Analysis (struct literal)
- **TypeVar Count**: 1
- **TypeVar IDs**: [0]
- **Status**: TypeVar present (expected in generic definition)

### Stage 2: Instantiation (instantiated_struct_types)
- **TypeVar Count**: Not logged
- **Status**: Struct literal `صندوق` does not contain `<` in name, so not stored in `instantiated_struct_types`

### Stage 3: MIR Construction
- **TypeVar Count**: 0
- **Status**: TypeVar not detected (may be due to TypeId conversion limitations)

### Stage 4: LLVM IR Generation
- **TypeVar Count**: 1
- **TypeVar IDs**: [0]
- **Status**: INV-MD40 VIOLATION - TypeVar reached LLVM IR

## Root Cause Analysis

### Problem
The struct literal `صندوق { قيمة: 42 }` does not specify type parameters, so:
1. `string_to_type("صندوق")` returns the generic definition with TypeVar(0)
2. Since the name doesn't contain `<`, it's not stored in `instantiated_struct_types`
3. The TypeVar propagates through the pipeline to LLVM IR

### Architectural Gap
The current pipeline expects explicit type parameters in struct literals (e.g., `صندوق<عدد>`), but:
- Type inference should resolve TypeVars based on field values
- If type inference fails, the compiler should require explicit parameters
- Currently, TypeVars leak through without resolution

## Recommended Fix

### Option 1: Require Explicit Type Parameters
Force users to specify type parameters in struct literals:
```shahin
متغير ص = صندوق<عدد> { قيمة: 42 }
```

### Option 2: Implement Type Inference for Struct Literals
Add type inference to resolve TypeVars based on field values:
- Analyze field value types
- Unify with generic parameter constraints
- Substitute TypeVars with concrete types

### Option 3: Error on Unresolved TypeVars
Add validation to reject struct literals with unresolved TypeVars:
```rust
if let ShahinType::Struct(name, fields) = resolved_type {
    if fields.iter().any(|(_, t)| contains_typevar(t)) {
        self.add_error("Struct literal has unresolved TypeVar - specify type parameters explicitly");
    }
}
```

## INV-MD40 Compliance

### Current Status
❌ **VIOLATED**: TypeVar(0) reached LLVM IR Generation

### Required Action
TypeVars must be resolved during Instantiation, before MIR Construction.

### Target Pipeline
```
Generic Definition (TypeVar allowed)
    ↓
Instantiation (TypeVar resolved to concrete types)
    ↓
MIR Construction (TypeVar forbidden)
    ↓
LLVM IR Generation (TypeVar forbidden)
```

## Next Steps

1. Choose fix strategy (Option 1, 2, or 3)
2. Implement fix in Semantic Analysis
3. Verify with TypeVar Flow Audit
4. Confirm INV-MD40 compliance

## Last Updated
2026-08-04
