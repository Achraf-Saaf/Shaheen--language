# Safe FFI Contract

This document defines the safe FFI (Foreign Function Interface) contract for Shahin, specifying ownership across FFI, ABI stability, lifetime transfer, exception boundaries, panic boundaries, and allocator ownership.

## FFI Principles

### INV-FFI-01: Safe FFI
All FFI calls are safe and well-defined.

### INV-FFI-02: No Undefined Behavior
FFI does not introduce undefined behavior.

### INV-FFI-03: Memory Safety
FFI maintains memory safety guarantees.

## Ownership Across FFI

### INV-FFI-04: Ownership Transfer
Ownership transfer across FFI is explicit and well-defined.

#### Shahin → C
- **Move**: Ownership transferred to C
- **Borrow**: Reference borrowed by C
- **Copy**: Value copied to C

#### C → Shahin
- **Move**: Ownership transferred to Shahin
- **Borrow**: Reference borrowed by Shahin
- **Copy**: Value copied to Shahin

### INV-FFI-05: Ownership Clarity
Ownership is always clear at FFI boundaries.

#### Example
```shahin
// Shahin → C (move)
دع s: نص = "hello";
extern "C" fn c_function(ptr: *mut u8);
c_function(s.as_ptr());  // Ownership unclear - error

// Correct: explicit ownership transfer
extern "C" fn c_function_take(ptr: *mut u8);
c_function_take(s.into_raw(), s.len());  // Ownership transferred
```

## ABI Stability

### INV-FFI-06: ABI Compatibility
FFI ABI is stable and compatible.

#### C ABI
- **Calling Convention**: C calling convention
- **Parameter Passing**: Stack or registers (platform-specific)
- **Return Values**: Registers or stack (platform-specific)
- **Struct Layout**: C-compatible layout
- **Enum Layout**: C-compatible enum layout

#### Shahin Types to C Types
| Shahin Type | C Type |
|-------------|--------|
| عدد | int32_t |
| منطقي | bool |
| حرف | char |
| نص | const char* |
| [T; N] | T[N] |
| *mut T | T* |
| &T | const T* |

### INV-FFI-07: ABI Versioning
ABI versioning is explicit and documented.

#### ABI Version
- **Current ABI**: ABI-1.0.0
- **Breaking Changes**: Require major version bump
- **Backward Compatibility**: Maintained within major version

## Lifetime Transfer

### INV-FFI-08: Lifetime Safety
Lifetimes are safe across FFI boundaries.

#### Lifetime Rules
- **Static Lifetime**: Can be transferred across FFI
- **Bounded Lifetime**: Cannot be transferred across FFI (must copy)
- **Anonymous Lifetime**: Cannot be transferred across FFI

#### Example
```shahin
// Static lifetime - safe
extern "C" fn c_function_static(s: &'static str);

// Bounded lifetime - unsafe
extern "C" fn c_function_bounded(s: &str);  // Error: lifetime not static

// Copy - safe
extern "C" fn c_function_copy(s: String);
c_function_copy(s.clone());  // Copy, not transfer
```

### INV-FFI-09: Lifetime Annotations
Lifetimes are explicitly annotated for FFI.

#### Annotation Rules
- All FFI functions must have lifetime annotations
- Lifetimes must be 'static for transfer
- Bounded lifetimes must be copied

## Exception Boundaries

### INV-FFI-10: No Exception Propagation
Exceptions do not propagate across FFI boundaries.

#### Exception Handling
- **Shahin → C**: Exceptions converted to error codes
- **C → Shahin**: C errors converted to Results

#### Example
```shahin
// Shahin → C
extern "C" fn shahin_to_c() -> i32 {
    // If panic, return error code instead
    match panic::catch_unwind(|| {
        // ... code that may panic
    }) {
        Ok(result) => 0,
        Err(_) => -1,  // Error code
    }
}

// C → Shahin
extern "C" fn c_to_shahin() -> Result<(), Error> {
    let result = unsafe { c_function() };
    if result != 0 {
        Err(Error::FFIError(result))
    } else {
        Ok(())
    }
}
```

## Panic Boundaries

### INV-FFI-11: No Panic Propagation
Panics do not propagate across FFI boundaries.

#### Panic Handling
- **Shahin → C**: Panics converted to error codes
- **C → Shahin**: C aborts converted to panics

#### Example
```shahin
// Shahin → C
extern "C" fn shahin_to_c() -> i32 {
    match panic::catch_unwind(|| {
        // ... code that may panic
    }) {
        Ok(result) => 0,
        Err(_) => -1,  // Error code
    }
}

// C → Shahin
extern "C" fn c_to_shahin() {
    unsafe { c_function() };  // If C aborts, Shahin panics
}
```

## Allocator Ownership

### INV-FFI-12: Allocator Ownership
Allocator ownership is clear at FFI boundaries.

#### Allocation Rules
- **Shahin Allocates**: Shahin owns memory, C must not free
- **C Allocates**: C owns memory, Shahin must not free
- **Shared Allocator**: Explicit allocator parameter

#### Example
```shahin
// Shahin allocates, C uses
extern "C" fn shahin_allocates() -> *mut u8;
let ptr = shahin_allocates();
// C uses ptr, but must not free
// Shahin must free via shahin_dealloc

// C allocates, Shahin uses
extern "C" fn c_allocates() -> *mut u8;
let ptr = unsafe { c_allocates() };
// Shahin uses ptr, but must not free
// C must free via c_dealloc

// Shared allocator
extern "C" fn with_allocator(alloc: *mut Allocator);
```

### INV-FFI-13: Allocator Compatibility
Allocators are compatible across FFI boundaries.

#### Allocator Compatibility
- **System Allocator**: Compatible with C malloc/free
- **Custom Allocator**: Must be explicitly managed
- **No Allocator Mixing**: Do not mix allocators

## FFI Safety Levels

### Level 1: Safe FFI
- **Definition**: FFI that cannot cause undefined behavior
- **Requirements**: 
  - No raw pointers
  - No unsafe code
  - Explicit ownership
  - Explicit lifetimes
- **Example**: FFI to safe C functions

### Level 2: Unsafe FFI
- **Definition**: FFI that may cause undefined behavior if misused
- **Requirements**:
  - Raw pointers
  - Unsafe code
  - Explicit ownership
  - Explicit lifetimes
- **Example**: FFI to unsafe C functions

### Level 3: Prohibited FFI
- **Definition**: FFI that is inherently unsafe
- **Requirements**: None (prohibited)
- **Example**: FFI to unknown/untrusted code

## FFI Guidelines

### 1. Prefer Safe FFI
- Use safe FFI when possible
- Avoid raw pointers
- Use safe abstractions

### 2. Document Ownership
- Document ownership transfer
- Document lifetime requirements
- Document allocator ownership

### 3. Validate Input
- Validate all input from FFI
- Check for null pointers
- Check for buffer overflows

### 4. Handle Errors
- Convert exceptions to error codes
- Convert panics to error codes
- Convert C errors to Results

### 5. Test FFI
- Test FFI boundaries
- Test error handling
- Test memory safety

## FFI Verification

### Static Analysis
- **Tool**: Clippy
- **Coverage**: All FFI code
- **Status**: Partial

### Runtime Checks
- **Tool**: Runtime checks
- **Coverage**: All FFI calls
- **Status**: Partial

### Fuzzing
- **Tool**: Fuzzer
- **Coverage**: All FFI functions
- **Status**: Future work

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [TRUSTED_COMPUTING_BASE.md](TRUSTED_COMPUTING_BASE.md) - Trusted Computing Base
- [UNDEFINED_BEHAVIOR.md](UNDEFINED_BEHAVIOR.md) - Undefined behavior specification
