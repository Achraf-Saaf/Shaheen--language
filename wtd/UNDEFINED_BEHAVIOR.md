# Undefined Behavior Specification

This document defines what constitutes Undefined Behavior (UB) in Shahin, classifying each potential UB as Compile Error, Runtime Panic, Undefined, or Implementation Defined.

## Principles

### INV-UB-01: No Silent Undefined Behavior
All undefined behavior is either caught at compile time or results in a runtime panic. No silent UB exists.

### INV-UB-02: Explicit UB Classification
Every potential UB is explicitly classified as Compile Error, Runtime Panic, Undefined, or Implementation Defined.

### INV-UB-03: Minimal Undefined Behavior
Shahin minimizes undefined behavior. Most operations are well-defined.

## Undefined Behavior Categories

### 1. Compile Error
Behavior that is caught at compile time and prevents compilation.

### 2. Runtime Panic
Behavior that causes a controlled runtime panic with unwinding.

### 3. Undefined
Behavior that is truly undefined (should be avoided).

### 4. Implementation Defined
Behavior that is defined by the implementation (documented).

## Undefined Behaviors

### 1. Dangling Reference

#### Definition
Using a reference that points to invalid memory.

#### Classification
**Runtime Panic** (INV-UB-04)

#### Detection
- Compile-time: Borrow checker prevents dangling references
- Runtime: Panic if borrow checker fails

#### Example
```shahin
// Compile-time error (borrow checker prevents)
دع x: عدد = 5;
دع r = &x;
drop(x);  // Error: cannot drop x while borrowed
```

#### Mitigation
- Borrow checker enforces lifetime rules
- Lifetime annotations for complex cases

### 2. Double Move

#### Definition
Moving a value that has already been moved.

#### Classification
**Compile Error** (INV-UB-05)

#### Detection
- Compile-time: Ownership system prevents double move

#### Example
```shahin
// Compile-time error
دع x: نص = "hello";
دع y = x;  // Move
دع z = x;  // Error: x was moved
```

#### Mitigation
- Ownership system enforces move semantics
- Explicit clone for copy

### 3. Double Drop

#### Definition
Dropping a value that has already been dropped.

#### Classification
**Runtime Panic** (INV-UB-06)

#### Detection
- Compile-time: Ownership system prevents most double drops
- Runtime: Panic if double drop occurs

#### Example
```shahin
// Compile-time error (ownership prevents)
دع x: نص = "hello";
drop(x);
drop(x);  // Error: x was dropped
```

#### Mitigation
- Ownership system enforces drop semantics
- RAII ensures single drop

### 4. Invalid Cast

#### Definition
Casting between incompatible types.

#### Classification
**Compile Error** (INV-UB-07)

#### Detection
- Compile-time: Type system prevents invalid casts

#### Example
```shahin
// Compile-time error
دع x: عدد = 5;
دع y: نص = x as نص;  // Error: invalid cast
```

#### Mitigation
- Type system enforces cast validity
- Safe cast functions with error handling

### 5. Null Pointer

#### Definition
Dereferencing a null pointer.

#### Classification
**Runtime Panic** (INV-UB-08)

#### Detection
- Compile-time: Type system prevents null in safe pointers
- Runtime: Panic on null dereference

#### Example
```shahin
// Runtime panic
دع p: مؤشر_آمن<عدد> = null;
دع x = *p;  // Panic: null pointer dereference
```

#### Mitigation
- Safe pointers cannot be null
- Option type for nullable values

### 6. Out of Bounds

#### Definition
Accessing array/slice outside valid bounds.

#### Classification
**Runtime Panic** (INV-UB-09)

#### Detection
- Compile-time: Bounds checking when provably safe
- Runtime: Bounds check on all access

#### Example
```shahin
// Runtime panic
دع arr: [عدد; 3] = [1, 2, 3];
دع x = arr[5];  // Panic: out of bounds
```

#### Mitigation
- Bounds checking on all array/slice access
- Compile-time elision when provably safe

### 7. Integer Overflow

#### Definition
Arithmetic operation that overflows integer bounds.

#### Classification
**Runtime Panic** (INV-UB-10)

#### Detection
- Compile-time: Checked when provably safe
- Runtime: Checked on all arithmetic

#### Example
```shahin
// Runtime panic
دع x: عدد = 2147483647;
دع y = x + 1;  // Panic: integer overflow
```

#### Mitigation
- Checked arithmetic by default
- Wrapping functions for explicit overflow

### 8. Invalid UTF-8

#### Definition
String contains invalid UTF-8 sequences.

#### Classification
**Runtime Panic** (INV-UB-11)

#### Detection
- Compile-time: String literals validated
- Runtime: Validation on string operations

#### Example
```shahin
// Runtime panic
دع bytes: [بايت; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
دع s = نص_من_بايت(bytes);  // Panic: invalid UTF-8
```

#### Mitigation
- UTF-8 validation on all string operations
- Lossy conversion functions

### 9. Uninitialized Read

#### Definition
Reading from uninitialized memory.

#### Classification
**Compile Error** (INV-UB-12)

#### Detection
- Compile-time: All variables must be initialized

#### Example
```shahin
// Compile-time error
دع x: عدد;
دع y = x + 1;  // Error: x is uninitialized
```

#### Mitigation
- All variables must be initialized
- Default values for all types

### 10. Data Race

#### Definition
Concurrent mutable access to the same data.

#### Classification
**Runtime Panic** (INV-UB-13)

#### Detection
- Compile-time: Borrow checker prevents data races
- Runtime: Panic if data race occurs

#### Example
```shahin
// Compile-time error (borrow checker prevents)
// (requires concurrency, not yet implemented)
```

#### Mitigation
- Borrow checker prevents concurrent mutable access
- Mutex for explicit synchronization

### 11. Use After Free

#### Definition
Using memory after it has been freed.

#### Classification
**Runtime Panic** (INV-UB-14)

#### Detection
- Compile-time: Ownership system prevents use after free
- Runtime: Panic if use after free occurs

#### Example
```shahin
// Compile-time error (ownership prevents)
دع x: نص = "hello";
drop(x);
دع len = x.طول();  // Error: x was dropped
```

#### Mitigation
- Ownership system enforces lifetime rules
- RAII ensures valid access

### 12. Invalid Enum Variant

#### Definition
Using an invalid enum discriminant.

#### Classification
**Runtime Panic** (INV-UB-15)

#### Detection
- Compile-time: Enum validity checked
- Runtime: Panic on invalid discriminant

#### Example
```shahin
// Runtime panic (requires unsafe cast)
دع x: تعداد = unsafe { transmute(5u8) };
```

#### Mitigation
- Enum validity checked at compile time
- Safe enum constructors

## Implementation Defined Behaviors

### 1. Pointer Size
- **Classification**: Implementation Defined
- **Definition**: Size of pointers depends on architecture
- **Documentation**: Documented per platform

### 2. Integer Size
- **Classification**: Implementation Defined
- **Definition**: Size of integers depends on architecture
- **Documentation**: Documented per type

### 3. Alignment
- **Classification**: Implementation Defined
- **Definition**: Alignment requirements depend on architecture
- **Documentation**: Documented per type

### 4. Endianness
- **Classification**: Implementation Defined
- **Definition**: Byte order depends on architecture
- **Documentation**: Documented per platform

### 5. Panic Behavior
- **Classification**: Implementation Defined
- **Definition**: Panic unwinding behavior
- **Documentation**: Documented in runtime

## Undefined Behaviors Prevented by Design

### 1. Null Dereference
- **Prevention**: Safe pointers cannot be null
- **Alternative**: Option<T> for nullable values

### 2. Buffer Overflow
- **Prevention**: Bounds checking on all access
- **Alternative**: Safe slice operations

### 3. Memory Leaks
- **Prevention**: RAII ensures cleanup
- **Alternative**: Explicit memory management (unsafe)

### 4. Use After Free
- **Prevention**: Ownership system
- **Alternative**: Explicit lifetime management (unsafe)

### 5. Data Races
- **Prevention**: Borrow checker
- **Alternative**: Mutex for synchronization

## Verification

### 1. Compile-Time Checks
- **Tool**: Compiler
- **Coverage**: All Compile Error UBs
- **Status**: Implemented

### 2. Runtime Checks
- **Tool**: Runtime
- **Coverage**: All Runtime Panic UBs
- **Status**: Partially implemented

### 3. Fuzzing
- **Tool**: Fuzzer
- **Coverage**: All UBs
- **Status**: Partially implemented

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [COMPILER_SPECIFICATION.md](COMPILER_SPECIFICATION.md) - Compiler specification
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
