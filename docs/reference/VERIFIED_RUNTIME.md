# Verified Runtime

This document defines the Runtime Correctness Proof for Shahin, specifying preconditions, postconditions, memory ownership, alias rules, failure behavior, time complexity, and side effects for each runtime function.

## Runtime Functions

### 1. Allocation Functions

#### alloc(size: usize) -> *mut u8

**Purpose**: Allocate memory of given size.

**Preconditions**:
- `size > 0`
- `size <= MAX_ALLOCATION_SIZE`
- Sufficient memory available

**Postconditions**:
- Returns pointer to allocated memory
- Memory is uninitialized
- Pointer is non-null (or panic on failure)

**Memory Ownership**:
- Caller owns allocated memory
- Caller must free memory via `dealloc`

**Alias Rules**:
- No aliasing constraints
- Returned pointer is unique

**Failure Behavior**:
- Panic if allocation fails
- Panic if size exceeds limit

**Time Complexity**:
- O(1) amortized

**Side Effects**:
- Allocates memory
- Updates allocator state

**Invariant**: INV-RT-01: Allocation is safe

#### dealloc(ptr: *mut u8, size: usize)

**Purpose**: Deallocate previously allocated memory.

**Preconditions**:
- `ptr` was allocated via `alloc`
- `size` matches allocation size
- `ptr` is not already deallocated

**Postconditions**:
- Memory is deallocated
- `ptr` becomes invalid

**Memory Ownership**:
- Transfers ownership from caller to allocator
- Caller must not use `ptr` after deallocation

**Alias Rules**:
- No active references to `ptr`

**Failure Behavior**:
- Panic if `ptr` is invalid
- Panic if `size` mismatch
- Panic if double free

**Time Complexity**:
- O(1) amortized

**Side Effects**:
- Deallocates memory
- Updates allocator state

**Invariant**: INV-RT-02: Deallocation is safe

### 2. String Functions

#### string_alloc(len: usize) -> *mut String

**Purpose**: Allocate string of given length.

**Preconditions**:
- `len >= 0`
- `len <= MAX_STRING_LENGTH`

**Postconditions**:
- Returns pointer to allocated string
- String is uninitialized
- Pointer is non-null

**Memory Ownership**:
- Caller owns string
- Caller must free via `string_dealloc`

**Alias Rules**:
- No aliasing constraints

**Failure Behavior**:
- Panic if allocation fails
- Panic if length exceeds limit

**Time Complexity**:
- O(len)

**Side Effects**:
- Allocates memory for string
- Initializes string metadata

**Invariant**: INV-RT-03: String allocation is safe

#### string_dealloc(ptr: *mut String)

**Purpose**: Deallocate previously allocated string.

**Preconditions**:
- `ptr` was allocated via `string_alloc`
- `ptr` is not already deallocated

**Postconditions**:
- String is deallocated
- `ptr` becomes invalid

**Memory Ownership**:
- Transfers ownership from caller to allocator

**Alias Rules**:
- No active references to `ptr`

**Failure Behavior**:
- Panic if `ptr` is invalid
- Panic if double free

**Time Complexity**:
- O(len) for cleanup

**Side Effects**:
- Deallocates string memory
- Runs string destructor

**Invariant**: INV-RT-04: String deallocation is safe

### 3. Panic Functions

#### panic(msg: &str)

**Purpose**: Initiate unwinding with error message.

**Preconditions**:
- `msg` is valid UTF-8
- `msg` is not null

**Postconditions**:
- Unwinding begins
- Stack frames are unwound
- Destructors are called

**Memory Ownership**:
- No ownership transfer
- All local variables are dropped

**Alias Rules**:
- No aliasing constraints

**Failure Behavior**:
- If panic during panic, abort

**Time Complexity**:
- O(stack depth)

**Side Effects**:
- Unwinds stack
- Calls destructors
- Terminates program (if not caught)

**Invariant**: INV-RT-05: Panic is safe

### 4. Array Functions

#### array_alloc<T>(len: usize) -> *mut [T]

**Purpose**: Allocate array of given length.

**Preconditions**:
- `len >= 0`
- `len <= MAX_ARRAY_LENGTH`
- `T` has valid size

**Postconditions**:
- Returns pointer to allocated array
- Array elements are uninitialized
- Pointer is non-null

**Memory Ownership**:
- Caller owns array
- Caller must free via `array_dealloc`

**Alias Rules**:
- No aliasing constraints

**Failure Behavior**:
- Panic if allocation fails
- Panic if length exceeds limit

**Time Complexity**:
- O(len)

**Side Effects**:
- Allocates memory for array
- Initializes array metadata

**Invariant**: INV-RT-06: Array allocation is safe

#### array_dealloc<T>(ptr: *mut [T])

**Purpose**: Deallocate previously allocated array.

**Preconditions**:
- `ptr` was allocated via `array_alloc`
- `ptr` is not already deallocated

**Postconditions**:
- Array is deallocated
- `ptr` becomes invalid

**Memory Ownership**:
- Transfers ownership from caller to allocator

**Alias Rules**:
- No active references to `ptr`

**Failure Behavior**:
- Panic if `ptr` is invalid
- Panic if double free

**Time Complexity**:
- O(len) for cleanup

**Side Effects**:
- Deallocates array memory
- Runs element destructors

**Invariant**: INV-RT-07: Array deallocation is safe

### 5. Box Functions

#### box_alloc<T>(value: T) -> *mut T

**Purpose**: Allocate box with given value.

**Preconditions**:
- `T` has valid size
- `value` is valid

**Postconditions**:
- Returns pointer to allocated box
- Box contains `value`
- Pointer is non-null

**Memory Ownership**:
- Caller owns box
- Caller must free via `box_dealloc`

**Alias Rules**:
- No aliasing constraints

**Failure Behavior**:
- Panic if allocation fails

**Time Complexity**:
- O(1)

**Side Effects**:
- Allocates memory for box
- Initializes box with value

**Invariant**: INV-RT-08: Box allocation is safe

#### box_dealloc<T>(ptr: *mut T)

**Purpose**: Deallocate previously allocated box.

**Preconditions**:
- `ptr` was allocated via `box_alloc`
- `ptr` is not already deallocated

**Postconditions**:
- Box is deallocated
- `ptr` becomes invalid

**Memory Ownership**:
- Transfers ownership from caller to allocator

**Alias Rules**:
- No active references to `ptr`

**Failure Behavior**:
- Panic if `ptr` is invalid
- Panic if double free

**Time Complexity**:
- O(1) for cleanup

**Side Effects**:
- Deallocates box memory
- Runs value destructor

**Invariant**: INV-RT-09: Box deallocation is safe

## Runtime Invariants

### INV-RT-01: Allocation Safety
All allocations are safe and valid.

### INV-RT-02: Deallocation Safety
All deallocations are safe and valid.

### INV-RT-03: String Safety
All string operations are safe and valid.

### INV-RT-04: Array Safety
All array operations are safe and valid.

### INV-RT-05: Panic Safety
All panics are safe and unwind correctly.

### INV-RT-06: Box Safety
All box operations are safe and valid.

### INV-RT-07: No Memory Leaks
All allocated memory is eventually freed.

### INV-RT-08: No Double Free
No memory is freed twice.

### INV-RT-09: No Use After Free
No freed memory is used after deallocation.

### INV-RT-10: No Null Dereference
No null pointer is dereferenced.

## Verification

### Static Verification
- **Tool**: Rust compiler
- **Coverage**: All runtime functions
- **Status**: Partial

### Runtime Verification
- **Tool**: Runtime checks
- **Coverage**: All runtime functions
- **Status**: Partial

### Formal Verification
- **Tool**: Formal verification tool
- **Coverage**: Critical functions
- **Status**: Future work

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [TRUSTED_COMPUTING_BASE.md](TRUSTED_COMPUTING_BASE.md) - Trusted Computing Base
- [UNDEFINED_BEHAVIOR.md](UNDEFINED_BEHAVIOR.md) - Undefined behavior specification
