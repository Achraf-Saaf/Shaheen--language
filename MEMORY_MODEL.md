# Shahin Memory Model

This document defines the formal memory model for Shahin, specifying allocation, initialization, move, borrow, drop, escape, alias, lifetime, and destruction semantics for each type.

## Principles

### INV-MEM-01: No Undefined Behavior
All memory operations in Shahin are well-defined. There is no undefined behavior at the language level.

### INV-MEM-02: Ownership is Explicit
Every value has a single owner at any point in time. Ownership transfer is explicit.

### INV-MEM-03: Borrowing is Safe
Borrows are checked at compile time to prevent data races and use-after-free.

### INV-MEM-04: Deterministic Destruction
Drop order is deterministic and follows a well-defined contract.

## Type Categories

### 1. Primitive Types

#### Number (عدد)
- **Allocation**: Stack allocation (inline)
- **Initialization**: Zero-initialized by default
- **Move**: Copy semantics (value is copied)
- **Borrow**: Immutable borrow only
- **Drop**: No-op (no resources)
- **Escape**: Can escape freely
- **Alias**: Multiple aliases allowed
- **Lifetime**: `'static` (no lifetime constraints)
- **Destruction**: No-op

#### Boolean (منطقي)
- **Allocation**: Stack allocation (inline)
- **Initialization**: False by default
- **Move**: Copy semantics
- **Borrow**: Immutable borrow only
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Multiple aliases allowed
- **Lifetime**: `'static`
- **Destruction**: No-op

#### Character (حرف)
- **Allocation**: Stack allocation (inline)
- **Initialization**: Null character by default
- **Move**: Copy semantics
- **Borrow**: Immutable borrow only
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Multiple aliases allowed
- **Lifetime**: `'static`
- **Destruction**: No-op

### 2. String Type (نص)

#### Allocation
- Heap allocation for string data
- Stack allocation for String struct (pointer, length, capacity)

#### Initialization
- Empty string by default
- Null-terminated internally

#### Move
- Move semantics (ownership transfer)
- Source becomes invalid after move

#### Borrow
- Immutable borrow: `&str` (read-only view)
- Mutable borrow: `&mut str` (rare, requires explicit unsafe)

#### Drop
- Heap memory is deallocated
- Capacity is released

#### Escape
- Can escape freely
- Lifetime tracking ensures valid access

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time

#### Lifetime
- Non-`'static` (requires lifetime annotation)
- Lifetime tied to String owner

#### Destruction
- Deterministic: heap memory freed when String goes out of scope
- No double-free (ownership guarantees)

### 3. Array Type (مصفوفة)

#### Allocation
- Stack allocation for inline arrays (fixed size)
- Heap allocation for boxed arrays (dynamic size)

#### Initialization
- Zero-initialized by default
- Each element initialized sequentially

#### Move
- Copy semantics for inline arrays
- Move semantics for boxed arrays

#### Borrow
- Immutable borrow: `&[T]`
- Mutable borrow: `&mut [T]`

#### Drop
- Each element dropped in reverse order
- Heap memory freed for boxed arrays

#### Escape
- Can escape freely
- Lifetime tracking for element references

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time

#### Lifetime
- Non-`'static` for boxed arrays
- `'static` for inline arrays of primitives

#### Destruction
- Deterministic: elements dropped in reverse order
- No use-after-drop (ownership guarantees)

### 4. Slice Type (شريحة)

#### Allocation
- No allocation (view into existing array/string)
- Stack allocation for Slice struct (pointer, length)

#### Initialization
- Must be created from existing array/string
- Cannot be empty-initialized

#### Move
- Copy semantics (view is copied, not data)

#### Borrow
- Always a borrow (by definition)
- Immutable: `&[T]`
- Mutable: `&mut [T]`

#### Drop
- No-op (does not own data)

#### Escape
- Can escape freely
- Lifetime must not exceed original data

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time

#### Lifetime
- Non-`'static` (borrowed lifetime)
- Must not exceed original data lifetime

#### Destruction
- No-op (does not own data)

### 5. Pointer Type (مؤشر)

> **Implementation status (B28).** A bare `مؤشر`/`رمز`/`Pointer` annotation resolves to the canonical
> `Pointer(Byte)` identity, so the rules below are the ones the compiler applies: Copy, no Drop, no
> lifetime. Allocation, aliasing and use-after-free of raw pointers stay outside the guarantee — the
> pointer carries no provenance, so a freed address reused later is not rejected at compile time
> (`BOUNDARIES_E1_E2_B29.md` E2.2). Dereference remains `unsafe`.

#### Raw Pointer (مؤشر_خام)
- **Allocation**: No allocation (holds address)
- **Initialization**: Null by default
- **Move**: Copy semantics
- **Borrow**: Not applicable (raw pointer)
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Multiple aliases allowed (unsafe)
- **Lifetime**: `'static` (no lifetime tracking)
- **Destruction**: No-op
- **Safety**: Requires `unsafe` block to dereference

#### Safe Pointer (مؤشر_آمن)
- **Allocation**: No allocation (holds address)
- **Initialization**: Null by default
- **Move**: Copy semantics
- **Borrow**: Not applicable (safe pointer)
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Multiple aliases allowed
- **Lifetime**: Tracked (compile-time checked)
- **Destruction**: No-op
- **Safety**: Bounds-checked on dereference

### 6. Reference Type (مرجع)

#### Immutable Reference (&T)
- **Allocation**: No allocation (holds reference)
- **Initialization**: Must reference valid value
- **Move**: Copy semantics
- **Borrow**: Immutable borrow
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Multiple immutable references allowed
- **Lifetime**: Non-`'static` (borrowed lifetime)
- **Destruction**: No-op
- **Safety**: Compile-time borrow checking

#### Mutable Reference (&mut T)
- **Allocation**: No allocation (holds reference)
- **Initialization**: Must reference valid value
- **Move**: Copy semantics
- **Borrow**: Mutable borrow
- **Drop**: No-op
- **Escape**: Can escape freely
- **Alias**: Exclusive (no other references)
- **Lifetime**: Non-`'static` (borrowed lifetime)
- **Destruction**: No-op
- **Safety**: Compile-time borrow checking

### 7. Struct Type (هيكل)

#### Allocation
- Stack allocation for struct fields (inline)
- Heap allocation for boxed fields

#### Initialization
- Fields initialized in declaration order
- Default values if not specified

#### Move
- Move semantics if any field has move semantics
- Copy semantics if all fields have copy semantics

#### Borrow
- Immutable borrow: `&Struct`
- Mutable borrow: `&mut Struct`
- Field-level borrows tracked

#### Drop
- Fields dropped in reverse declaration order
- Heap memory freed for boxed fields

#### Escape
- Can escape freely
- Lifetime tracking for field references

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time
- Field-level aliasing rules

#### Lifetime
- Non-`'static` if any field has non-`'static` lifetime
- `'static` if all fields have `'static` lifetime

#### Destruction
- Deterministic: fields dropped in reverse order
- No use-after-drop (ownership guarantees)

### 8. Enum Type (تعداد)

#### Allocation
- Stack allocation for enum discriminant and variant data
- Heap allocation for boxed variant data

#### Initialization
- Must initialize with specific variant
- Discriminant set based on variant

#### Move
- Move semantics if any variant has move semantics
- Copy semantics if all variants have copy semantics

#### Borrow
- Immutable borrow: `&Enum`
- Mutable borrow: `&mut Enum`
- Variant-specific borrows tracked

#### Drop
- Variant data dropped based on discriminant
- Heap memory freed for boxed variant data

#### Escape
- Can escape freely
- Lifetime tracking for variant field references

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time
- Variant-specific aliasing rules

#### Lifetime
- Non-`'static` if any variant field has non-`'static` lifetime
- `'static` if all variant fields have `'static` lifetime

#### Destruction
- Deterministic: variant data dropped based on discriminant
- No use-after-drop (ownership guarantees)

### 9. Trait Object (كائن_صفة)

#### Allocation
- Heap allocation for vtable and data
- Stack allocation for Trait Object struct (fat pointer)

#### Initialization
- Must be created from concrete type implementing trait
- Vtable pointer set based on concrete type

#### Move
- Move semantics (ownership transfer)
- Source becomes invalid after move

#### Borrow
- Immutable borrow: `&dyn Trait`
- Mutable borrow: `&mut dyn Trait`

#### Drop
- Concrete type's drop called via vtable
- Heap memory freed for vtable and data

#### Escape
- Can escape freely
- Lifetime tracking for data references

#### Alias
- Multiple immutable borrows allowed
- Only one mutable borrow at a time

#### Lifetime
- Non-`'static` (borrowed lifetime)
- Must not exceed concrete type lifetime

#### Destruction
- Deterministic: concrete type's drop called via vtable
- No use-after-drop (ownership guarantees)

## Memory Operations

### Allocation
- **Stack Allocation**: Automatic, scoped to function/block
- **Heap Allocation**: Explicit via `new` or type constructors
- **Deallocation**: Automatic when owner goes out of scope

### Initialization
- **Default Initialization**: All types have default values
- **Explicit Initialization**: Can specify initial values
- **Partial Initialization**: Not allowed (all fields must be initialized)

### Move
- **Move Semantics**: Ownership transfer, source invalid
- **Copy Semantics**: Value copied, source valid
- **Clone**: Explicit deep copy (requires `Clone` trait)

### Borrow
- **Immutable Borrow**: Read-only access, multiple allowed
- **Mutable Borrow**: Read-write access, exclusive
- **Borrow Checker**: Compile-time enforcement of borrow rules

### Drop
- **Deterministic Order**: Reverse of initialization order
- **RAII**: Resources tied to lifetime
- **Manual Drop**: Not allowed (automatic only)

### Escape
- **Lifetime Tracking**: Compiler ensures references don't outlive data
- **Escape Analysis**: Compiler determines if data escapes scope
- **Closure Capture**: Explicit capture of variables

### Alias
- **No Data Races**: Borrow checker prevents concurrent mutable access
- **Aliasing Rules**: Defined per type
- **Unsafe Aliasing**: Possible with raw pointers (requires `unsafe`)

### Lifetime
- **Lifetime Annotations**: Required for references
- **Lifetime Elision**: Compiler infers lifetimes in simple cases
- **Lifetime Subtyping**: Longer lifetimes can substitute shorter ones

### Destruction
- **Drop Order**: Deterministic, reverse of initialization
- **Drop Glue**: Compiler-generated cleanup code
- **Custom Drop**: Can implement `Drop` trait for custom cleanup

## Invariants

### INV-MEM-05: No Use-After-Move
Using a value after it has been moved is a compile-time error.

### INV-MEM-06: No Use-After-Drop
Using a value after it has been dropped is a compile-time error.

### INV-MEM-07: No Data Races
Concurrent mutable access to the same data is prevented at compile time.

### INV-MEM-08: No Memory Leaks
All allocated memory is freed when its owner goes out of scope.

### INV-MEM-09: No Double-Free
Ownership guarantees prevent double-free errors.

### INV-MEM-10: No Dangling Pointers
Lifetime tracking ensures pointers always point to valid data.

## References
- [Rustonomicon: The Rust Reference](https://doc.rust-lang.org/nomicon/)
- [Rust Reference: Memory Model](https://doc.rust-lang.org/reference/memory-model.html)
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
