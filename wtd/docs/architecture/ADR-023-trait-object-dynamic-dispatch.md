# ADR-023: Trait Object and Dynamic Dispatch Architecture

**Status:** RFC (Under Review)

**Date:** 2026-07-31

**Context:** I9 Specialization is complete. The compiler now has a deterministic static specialization engine. The next logical step is I10 — Runtime Polymorphism via Trait Objects and Dynamic Dispatch.

## Problem Statement

Shahin currently supports static trait dispatch (I9), where the concrete implementation is selected at compile time. This is insufficient for scenarios where the concrete type is unknown until runtime:

- Heterogeneous collections (e.g., `Vec<dyn Display>`)
- Plugin systems
- Runtime type erasure
- Callback patterns with unknown concrete types

## Decision

### 1. Static vs Dynamic Dispatch Boundary

**Static Trait Dispatch (I9):**

```
Concrete Type (known at compile time)
    ↓
Specialization (I9.4.3)
    ↓
Concrete Implementation
    ↓
Direct Function Call
```

Example:
```shahin
let x: Number = 5;
x.name();  // Static: call @Number_name
```

MIR:
```
Call { target: FunctionId(Number_name) }
```

**Dynamic Trait Dispatch (I10):**

```
Trait Object (erased type)
    ↓
VTable Lookup
    ↓
Indirect Function Call
```

Example:
```shahin
let x: dyn Describable = /* unknown concrete */;
x.name();  // Dynamic: load vtable, indirect call
```

MIR:
```
VirtualCall { trait_id: Describable, method_slot: 0 }
```

**Architectural Rule:**
- I9 = Compile-time selection (type known)
- I10 = Runtime selection (type erased)
- No mixing: a trait object cannot use I9 specialization at runtime

### 2. Syntax Decision

**Adopted Syntax:** `dyn Trait`

**Rationale:**
- Short and familiar (Rust/C++ convention)
- No generic parsing required
- No conflict with generic parameters
- Clear semantic separation: `dyn` = dynamic

**Examples:**

```shahin
// Trait object type
let obj: dyn Describable = /* ... */;

// Function parameter
fn print(obj: dyn Describable) {
    obj.display();
}

// Return type
fn create() -> dyn Describable {
    /* ... */
}

// Generic vs Dynamic
fn static_dispatch<T: Describable>(x: T) {  // I9
    x.display();
}

fn dynamic_dispatch(x: dyn Describable) {  // I10
    x.display();
}
```

**Rejected Syntax:** `ديناميكي<Trait>` — too verbose, requires generic parsing.

### 3. Trait Object Representation

**Type System Extension:**

Add `TraitObject` to `ArenaTypeKind`:

```rust
pub enum ArenaTypeKind {
    // ... existing variants ...
    
    TraitObject {
        trait_id: TraitId,
    },
}
```

**Important:** TraitObject is NOT a struct. It is a distinct type kind because:
- It has a fixed size (2 pointers)
- It cannot be instantiated directly
- It carries vtable metadata

**Internal Representation:**

```rust
struct TraitObject {
    data_ptr: *mut u8,      // Points to the concrete data
    vtable_ptr: *const VTable,  // Points to the vtable
}
```

**Size:** Always 2 pointers (16 bytes on 64-bit).

### 4. VTable ABI

**VTable Layout:**

```rust
struct VTable {
    // Metadata (fixed order)
    drop_fn: fn(*mut u8),      // Slot 0
    size: usize,               // Slot 1
    align: usize,              // Slot 2
    
    // Methods (in trait declaration order)
    methods: [fn(*mut u8, ...)],  // Slots 3+
}
```

**Deterministic Ordering:**
- Methods are ordered by trait declaration order
- NOT by registration order
- NOT by HashMap iteration
- This ensures ABI stability

**Example:**

```shahin
trait Describable {
    fn name(&self) -> Text;      // Slot 3
    fn display(&self);           // Slot 4
}
```

VTable for `Number`:
```
[0] Number::drop
[1] sizeof(Number)
[2] alignof(Number)
[3] Number::name
[4] Number::display
```

**VTable Generation:**
- Generated once per (Trait, ConcreteType) pair
- Stored in a global vtable registry
- Referenced by TraitObject's vtable_ptr

### 5. Object Safety Rules

A trait can become a trait object ONLY if:

**Allowed:**
- Methods with `&self` or `&mut self` receiver
- Methods with no generic type parameters
- Methods that do not return `Self`

**Forbidden:**

**Generic Methods:**
```shahin
trait BadTrait {
    fn convert<T>(&self) -> T;  // ❌ VTable doesn't know T
}
```

**Self Return:**
```shahin
trait Clone {
    fn clone(&self) -> Self;  // ❌ Size unknown at vtable construction
}
```

**Static Methods:**
```shahin
trait Factory {
    fn new() -> Self;  // ❌ No receiver
}
```

**ObjectSafeChecker:**
- Implemented as a trait analysis pass
- Runs during semantic analysis
- Emits error if trait is used as object but violates rules

### 6. Interaction with I9 Specialization

**Architectural Separation:**

```
Before Trait Object Creation:
    Concrete Type (Number)
        ↓
    I9 Specialization
        ↓
    Concrete Impl (Number::name)
        ↓
    Static Call

After Trait Object Creation:
    Trait Object (dyn Describable)
        ↓
    VTable Lookup (no I9)
        ↓
    Indirect Call
```

**Rule:** I9 specialization does NOT apply to trait objects. Once type is erased, dispatch is purely dynamic.

**Coherence:**
- I9 invariants (SP1-SP4) apply to static dispatch only
- I10 will have its own invariants (to be defined in I10.5)
- No cross-contamination between static and dynamic paths

### 7. MIR Boundary

**Static Call (existing):**

```rust
enum Rvalue {
    // ... existing variants ...
    
    Call {
        func: FunctionId,
        args: Vec<Operand>,
    },
}
```

**Dynamic Call (new):**

```rust
enum Rvalue {
    // ... existing variants ...
    
    VirtualCall {
        trait_id: TraitId,
        method_slot: usize,
        receiver: Operand,
        args: Vec<Operand>,
    },
}
```

**Lowering:**

Static:
```
Call { func: Number_name }
    ↓
call @Number_name
```

Dynamic:
```
VirtualCall { trait_id: Describable, method_slot: 3, receiver: obj }
    ↓
load vtable from obj
load method from vtable[3]
indirect call
```

**Important:** VirtualCall is NOT resolved to FunctionId during MIR lowering. It remains as a virtual call until codegen.

### 8. Implementation Phases

**I10.0 (this RFC):**
- Define syntax, ABI, object safety rules
- Define MIR boundary
- Define I9/I10 separation
- **No code changes**

**I10.1 — Trait Object Design:**
- Add `dyn Trait` syntax to parser
- Add `TraitObject` to type system
- Add TraitObject to AST and SemanticArena

**I10.2 — Object Safety:**
- Implement ObjectSafeChecker
- Run during semantic analysis
- Emit errors for unsafe traits

**I10.3 — VTable Generation:**
- Implement VTable layout
- Generate vtables per (Trait, ConcreteType)
- Add vtable registry

**I10.4 — MIR Integration:**
- Add VirtualCall to MIR
- Lower trait object calls to VirtualCall
- Keep static calls as Call

**I10.5 — Tests:**
- Object creation
- Method call through object
- Multiple implementations
- Lifetime safety
- Object safety rejection
- VTable determinism

## Acceptance Criteria

I10.0 is accepted when:

1. ✅ Syntax is fixed: `dyn Trait`
2. ✅ TraitObject representation is fixed in type system
3. ✅ VTable ABI layout is fixed (metadata + methods in declaration order)
4. ✅ Object safety rules are fixed (no generics, no Self return, no static methods)
5. ✅ I9/I10 separation is clear (compile-time vs runtime)
6. ✅ MIR boundary is defined (Call vs VirtualCall)
7. ✅ No impact on existing 958 I9 tests
8. ✅ ADR-023 is documented and reviewed

## Alternatives Considered

**Syntax:**
- `ديناميكي<Trait>` — rejected (too verbose, requires generic parsing)
- `TraitObject<Trait>` — rejected (confusing with generics)

**VTable Layout:**
- HashMap-based — rejected (non-deterministic)
- Registration order — rejected (unstable)

**Object Safety:**
- Allow generic methods with monomorphization — rejected (complex, defeats purpose of trait objects)
- Allow Self return with boxing — rejected (adds complexity, not needed for MVP)

## Consequences

**Positive:**
- Enables runtime polymorphism
- Clear separation from I9 static dispatch
- Deterministic ABI
- Familiar syntax for Rust/C++ developers

**Negative:**
- Adds complexity to type system
- Requires vtable generation infrastructure
- Requires object safety checking

**Neutral:**
- No impact on existing I9 code
- New MIR variant (VirtualCall)
- New type kind (TraitObject)

## References

- I9 — Static Specialization
- ADR-016 — Canonical Type System
- ADR-017 — Translation Layers Never Own Semantic Knowledge
- INV-SP1 to INV-SP4 — Specialization Invariants
