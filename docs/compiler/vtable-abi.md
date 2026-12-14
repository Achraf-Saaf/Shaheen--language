# VTable ABI Specification (I10.3)

## Overview

This document specifies the ABI (Application Binary Interface) for VTables used in trait object dynamic dispatch in Shahin. The VTable layout is fixed and deterministic to ensure compatibility across compiler versions and enable safe dynamic dispatch.

## Invariants

### INV-VT1: VTable Layout is Deterministic

**Description:** The VTable layout for a given trait must be identical across all compilations. The order of function pointers in the VTable must match the declaration order of methods in the trait definition, not any internal HashMap ordering or implementation detail.

**Owner:** Trait System Team

**Layer:** VTable Generation (I10.3)

**Depends On:**
- I10.1 — Trait Object Type Representation
- I10.2 — Object Safety Checker

**Protects:**
- ABI stability — same trait produces same VTable layout
- Cross-version compatibility — trait objects work across compiler versions
- INV-DO1 — ensures VTable dispatch is separate from static specialization

**Related SPEC:**
- ADR-023 — Trait Object and Dynamic Dispatch Architecture

**Related Tests:**
- `test_vtable_layout_deterministic` — same trait produces same layout
- `test_vtable_method_order_matches_declaration` — order matches trait definition
- `test_vtable_hashmap_independence` — layout independent of internal ordering

**Status:** Active — To be enforced

**Confidence:** 100%

**Certification:** Enforced

**Violations:** 0

**Last Failure:** None (I10.3 implementation will enforce this)

**Affected Features:**
- VTable generation
- Dynamic dispatch
- Trait object ABI

---

## VTable Structure

### Memory Layout

```
VTable (read-only, per-trait)
────────────────────────────────────────────────────────────

+0x00: drop_fn      (*mut u8) -> ()
+0x08: size         usize
+0x10: align        usize
+0x18: method_0     fn(*mut u8, ...) -> ...
+0x20: method_1     fn(*mut u8, ...) -> ...
+0x28: method_2     fn(*mut u8, ...) -> ...
...
```

### Fields

1. **drop_fn** (`fn(*mut u8) -> ()`)
   - Destructor function for the concrete type
   - Called when trait object is dropped
   - Must handle cleanup of the concrete type's resources

2. **size** (`usize`)
   - Size of the concrete type in bytes
   - Used for allocation and deallocation
   - Must match `std::mem::size_of::<T>()` for the concrete type

3. **align** (`usize`)
   - Alignment requirement of the concrete type
   - Used for proper memory allocation
   - Must match `std::mem::align_of::<T>()` for the concrete type

4. **method_N** (function pointers)
   - One entry per method in the trait
   - Order MUST match trait declaration order
   - Each pointer points to the monomorphized concrete implementation

### Trait Object Layout

```
TraitObject (per-instance)
────────────────────────────────────────────────────────────

+0x00: data_ptr     *mut u8  (pointer to concrete instance)
+0x08: vtable       *const VTable (pointer to trait's VTable)
```

Total size: 16 bytes (2 pointers on 64-bit systems)

---

## VTable Generation Rules

### Rule 1: Method Order Matches Declaration Order

The order of function pointers in the VTable MUST match the order in which methods are declared in the trait definition.

**Example:**

```rust
صفة قابل_للوصف {
    دالة وصف(&self) -> نص;        // method_0
    دالة سطر(&self) -> نص;        // method_1
    دالة تفاصيل(&self) -> نص;     // method_2
}
```

VTable layout:
```
+0x00: drop_fn
+0x08: size
+0x10: align
+0x18: وصف
+0x20: سطر
+0x28: تفاصيل
```

**Invariant:** INV-VT1 ensures this ordering is deterministic.

### Rule 2: VTable Points to Monomorphized Functions

VTable entries point to the final monomorphized concrete functions, NOT to trait methods or generic templates.

**Flow:**

```
Trait Method (generic)
        │
        ▼
I9 Specialization (if applicable)
        │
        ▼
Monomorphization (I8)
        │
        ▼
Concrete Function
        │
        ▼
VTable Entry
```

**Example:**

```rust
impl Display for Number {
    fn show(&self) -> String { ... }
}
```

VTable entry for `show` points to `Number#show` (the monomorphized function), NOT to the generic `Display::show`.

### Rule 3: VTable is Independent of Specialization

The VTable generation happens AFTER specialization is complete. The VTable contains pointers to the final selected implementations.

**Correct Flow:**

```
Trait Method
      │
      ▼
I9 Specialization (selects winner)
      │
      ▼
Concrete Function
      │
      ▼
VTable Generation (points to winner)
```

**Incorrect Flow (MUST NOT HAPPEN):**

```
Trait Method
      ▼
VTable (points to trait method)
      ▼
Specialization (at call site)
```

**Invariant:** INV-DO1 ensures trait objects never participate in static specialization, preventing this incorrect flow.

### Rule 4: VTable is Read-Only

VTables are immutable and read-only. Once generated for a trait, they never change. Different concrete types of the same trait share the same VTable layout but with different function pointers.

**Per-Type VTable:**

Each concrete type that implements a trait gets its own VTable instance with function pointers to its specific implementations.

```
Trait: Display

impl Display for Number  → VTable_A (points to Number methods)
impl Display for String  → VTable_B (points to String methods)
impl Display for Bool    → VTable_C (points to Bool methods)
```

All three VTables have the same layout (same method order), but different function pointers.

---

## VTable Representation in Shahin

### Rust Representation

```rust
pub struct VTableEntry {
    name: String,
    fn_ptr: *const u8,  // Function pointer
}

pub struct VTable {
    trait_name: String,
    drop_fn: fn(*mut u8),
    size: usize,
    align: usize,
    methods: Vec<VTableEntry>,
}
```

### Generation Process

1. **Object Safety Check** (I10.2)
   - Verify trait is object-safe
   - Reject if: generic methods, self by value, Self return, associated types

2. **Collect Methods**
   - Iterate through trait methods in declaration order
   - For each method, find the concrete implementation

3. **Monomorphize**
   - Generate concrete function for each method
   - Apply specialization if applicable (I9)

4. **Build VTable**
   - Create VTable struct with:
     - drop_fn (from concrete type's destructor)
     - size (from concrete type's size)
     - align (from concrete type's alignment)
     - methods (in declaration order)

5. **Emit**
   - Emit VTable as read-only data section
   - Emit trait object creation code (data_ptr + vtable_ptr)

---

## Integration with MIR (I10.4)

### VirtualCall Variant

A new MIR variant will be added for dynamic dispatch:

```rust
pub enum RValue {
    // ... existing variants ...
    
    /// Dynamic dispatch via trait object
    VirtualCall {
        receiver: Place,
        vtable: Place,
        method_index: usize,
        args: Vec<RValue>,
    },
}
```

**Key Points:**
- `vtable` is loaded from the trait object's second pointer
- `method_index` is the index into the VTable (determined at compile time)
- Function pointer is loaded from VTable at runtime
- Call is indirect through the loaded pointer

### Lowering Process

```
MIR: VirtualCall { receiver, vtable, method_index, args }
        │
        ▼
IR:  load vtable_ptr from trait_object + 8
        │
        ▼
IR:  load fn_ptr from vtable_ptr + (0x18 + method_index * 8)
        │
        ▼
IR:  call fn_ptr(receiver, args)
```

---

## Testing Strategy (I10.3)

### Structural Tests

1. **VTable Layout Determinism**
   - Same trait produces identical VTable layout across compilations
   - Test: compile same trait twice, compare VTable layouts

2. **Method Order Matches Declaration**
   - VTable method order equals trait declaration order
   - Test: define trait with methods A, B, C; verify VTable has A, B, C in that order

3. **HashMap Independence**
   - VTable layout independent of internal HashMap ordering
   - Test: use different HashMap seeds, verify VTable layout unchanged

4. **Method Removal Does Not Affect Preceding Order**
   - Removing a method does not change order of methods before it
   - Test: remove method B from trait A, B, C; verify A and C remain in order

5. **Same Trait Same Layout**
   - Same trait definition always produces same layout
   - Test: compile same trait in different contexts, verify identical layouts

### Integration Tests (I10.5)

1. **Object Creation**
   - Create trait object from concrete type
   - Verify data_ptr and vtable_ptr are set correctly

2. **Method Call**
   - Call method through trait object
   - Verify correct concrete implementation is called

3. **Drop Behavior**
   - Drop trait object
   - Verify concrete type's destructor is called via VTable

---

## ABI Stability Guarantees

### Version Compatibility

- **Same trait, same layout:** Trait definitions with same methods in same order produce identical VTable layouts
- **Method addition:** Adding methods to the end of a trait is ABI-compatible (new methods at higher indices)
- **Method removal:** Removing methods is ABI-breaking (changes indices of subsequent methods)
- **Method reordering:** Reordering methods is ABI-breaking (changes indices)

### Cross-Language Compatibility

The VTable ABI is designed to be compatible with common C++ and Rust vtable conventions:
- 64-bit systems: 16-byte trait objects (2 pointers)
- Function pointers: 8 bytes each
- Alignment: natural alignment (8 bytes on 64-bit)

---

## Future Extensions

### Multiple Traits (Not in I10)

Future work may support trait objects with multiple supertraits:

```
dyn Trait1 + Trait2 + Trait3
```

This would require:
- Multiple VTables in the trait object
- VTable chaining or flattening
- Additional INV-VT invariants for multi-trait layout

### Associated Types (Not in I10)

When associated types are supported, the VTable may need:
- Associated type metadata
- Type ID information
- Additional invariants for associated type layout

---

## References

- ADR-023: Trait Object and Dynamic Dispatch Architecture
- INV-DO1: Trait Objects Never Participate in Static Specialization
- I10.1: Trait Object Design
- I10.2: Object Safety Checker
- I9: Trait Specialization
