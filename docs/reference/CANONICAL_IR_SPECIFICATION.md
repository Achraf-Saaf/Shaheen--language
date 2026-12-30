# Canonical IR Specification

This document defines the formal specification for Shahin MIR (Mid-Level Intermediate Representation), specifying the semantics of each instruction with preconditions, postconditions, and invariants.

## Principles

### INV-MIR-01: Well-Formed MIR
All MIR is well-formed and satisfies all invariants.

### INV-MIR-02: Type Safety
All MIR operations are type-safe.

### INV-MIR-03: Memory Safety
All MIR operations are memory-safe.

## MIR Instruction Set

### 1. Assign

#### Syntax
```
Assign(destination: Place, source: Rvalue)
```

#### Description
Assigns the result of an rvalue to a place.

#### Preconditions
- `destination` must be a valid place
- `source` must be a valid rvalue
- `destination` type must match `source` type

#### Postconditions
- `destination` contains the value of `source`
- `source` is consumed (if move semantics)

#### Invariants
- INV-MIR-04: Assign is type-safe
- INV-MIR-05: Assign does not violate ownership

### 2. Move

#### Syntax
```
Move(destination: Place, source: Place)
```

#### Description
Moves a value from one place to another.

#### Preconditions
- `destination` must be a valid place
- `source` must be a valid place
- `destination` type must match `source` type
- `source` must be movable (not borrowed)

#### Postconditions
- `destination` contains the value from `source`
- `source` is invalidated (moved)

#### Invariants
- INV-MIR-06: Move is type-safe
- INV-MIR-07: Move does not violate borrow rules
- INV-MIR-08: Move does not cause use-after-move

### 3. Copy

#### Syntax
```
Copy(destination: Place, source: Place)
```

#### Description
Copies a value from one place to another.

#### Preconditions
- `destination` must be a valid place
- `source` must be a valid place
- `destination` type must match `source` type
- `source` type must be copyable

#### Postconditions
- `destination` contains a copy of `source`
- `source` remains valid

#### Invariants
- INV-MIR-09: Copy is type-safe
- INV-MIR-10: Copy does not violate borrow rules
- INV-MIR-11: Copy is only allowed on copyable types

### 4. Borrow

#### Syntax
```
Borrow(destination: Place, source: Place, kind: BorrowKind)
```

#### Description
Creates a borrow of a place.

#### Preconditions
- `destination` must be a valid place
- `source` must be a valid place
- `destination` type must be a reference type
- `source` must satisfy borrow rules

#### Postconditions
- `destination` contains a reference to `source`
- Borrow is tracked for borrow checking

#### Invariants
- INV-MIR-12: Borrow is type-safe
- INV-MIR-13: Borrow does not violate borrow rules
- INV-MIR-14: Borrow lifetime is valid

### 5. Call

#### Syntax
```
Call(destination: Place, func: Operand, args: Vec<Operand>)
```

#### Description
Calls a function with arguments.

#### Preconditions
- `destination` must be a valid place (or None for void)
- `func` must be a valid function operand
- `args` must match function signature
- All arguments must be valid

#### Postconditions
- `destination` contains the return value (if any)
- Function is executed
- Arguments are consumed

#### Invariants
- INV-MIR-15: Call is type-safe
- INV-MIR-16: Call arguments match function signature
- INV-MIR-17: Call does not violate ABI

### 6. Branch

#### Syntax
```
Branch(target: BlockId)
```

#### Description
Unconditionally branches to a basic block.

#### Preconditions
- `target` must be a valid basic block ID

#### Postconditions
- Control flow transfers to `target`

#### Invariants
- INV-MIR-18: Branch target is valid
- INV-MIR-19: Branch does not cause unreachable code

### 7. Switch

#### Syntax
```
Switch(discriminant: Operand, targets: Vec<BlockId>, default: BlockId)
```

#### Description
Branches based on a discriminant value.

#### Preconditions
- `discriminant` must be a valid operand
- `targets` must match discriminant type
- `default` must be a valid basic block ID

#### Postconditions
- Control flow transfers to matching target or default

#### Invariants
- INV-MIR-20: Switch discriminant is valid
- INV-MIR-21: Switch targets are valid
- INV-MIR-22: Switch is exhaustive

### 8. Return

#### Syntax
```
Return(value: Option<Operand>)
```

#### Description
Returns from the current function.

#### Preconditions
- `value` must match function return type (if any)

#### Postconditions
- Function returns with `value` (if any)
- Stack is unwound

#### Invariants
- INV-MIR-23: Return value matches function signature
- INV-MIR-24: Return does not violate ownership

### 9. Drop

#### Syntax
```
Drop(place: Place)
```

#### Description
Drops a value, running its destructor.

#### Preconditions
- `place` must be a valid place
- `place` must have a destructor

#### Postconditions
- `place` is dropped
- Destructor is executed

#### Invariants
- INV-MIR-25: Drop is type-safe
- INV-MIR-26: Drop does not cause double-drop
- INV-MIR-27: Drop order is deterministic

## MIR Basic Block

### Definition
A basic block is a sequence of MIR instructions with a single entry point and a single exit point.

### Invariants
- INV-MIR-28: Basic block has single entry
- INV-MIR-29: Basic block has single exit
- INV-MIR-30: Basic block ends with terminator

## MIR Function

### Definition
A MIR function consists of:
- Locals (variables)
- Basic blocks
- Arguments
- Return type

### Invariants
- INV-MIR-31: Function has entry block
- INV-MIR-32: All locals have types
- INV-MIR-33: All basic blocks are reachable
- INV-MIR-34: No unreachable code remains

## MIR Validation

### Validation Rules
1. **Type Safety**: All operations are type-safe
2. **Memory Safety**: All operations are memory-safe
3. **Ownership**: All operations respect ownership
4. **Borrowing**: All operations respect borrowing
5. **Lifetimes**: All operations respect lifetimes
6. **Control Flow**: Control flow is well-formed
7. **Termination**: All paths terminate (or loop)

### Validation Tool
- **Tool**: `validate_mir()` in `src/pipeline_validator.rs`
- **Invariants**: INV-MIR-01 to INV-MIR-34
- **Status**: Implemented (placeholder)

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [COMPILER_SPECIFICATION.md](COMPILER_SPECIFICATION.md) - Compiler specification
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
- [COMPILER_PROOF_MAP.md](COMPILER_PROOF_MAP.md) - Compiler proof map
