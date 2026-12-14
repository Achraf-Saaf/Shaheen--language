# MIR Instruction Set

## Overview
The Mid-Level Intermediate Representation (MIR) is the core representation for optimizations in the Shahin compiler.

## Instructions

### Assignment
```
Assign(place, rvalue)
```
- **Purpose**: Bind a value to a place
- **Inputs**: place (destination), rvalue (source)
- **Outputs**: place receives the value
- **Side Effects**: None (pure binding)

### Storage Operations
```
StorageLive(local)
StorageDead(local)
```
- **Purpose**: Mark variable initialization and destruction
- **Inputs**: local variable ID
- **Outputs**: None
- **Side Effects**: Affects liveness analysis

### Control Flow
```
Goto(target)
SwitchInt { discr, targets, otherwise }
Return { value }
Break { target }
Continue { target }
Call { func, args, destination, target, unwind }
```

### Movement
```
Move(place)
Copy(place)
```
- **Move**: Transfers ownership (place becomes uninitialized)
- **Copy**: Copies value (place remains valid)

## Optimization Properties

Each instruction can be:
- **Pure**: No side effects, referentially transparent
- **Const**: Can be evaluated at compile time
- **Invariant**: Value does not change in loop

## Example

```mir
block0:
    StorageLive(0)
    Assign(_1, Use(Constant(5)))
    StorageLive(1)
    Assign(_2, Use(Constant(3)))
    Assign(_3, BinaryOp(Add, _1, _2))
    Goto(block1)

block1:
    Return(Some(_3))
```