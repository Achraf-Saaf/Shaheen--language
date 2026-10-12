# Ownership Specification Freeze

## Version: 1.0
## Status: FROZEN
## Date: 2026-08-07

This document defines the ownership model for the Shahin programming language.
It is a **formal contract**. Any change to these rules requires:
1. A formal proposal document
2. Migration guide for existing code
3. Approval from project maintainers
4. Update to this specification version

---

## 1. Core Principles

### 1.1 Move Semantics
All values are moved by default when assigned or passed as arguments.
There is no implicit copy unless the type implements `نسخ_مباشر`.

### 1.2 Borrowing
References are either:
- **Shared** (`&T`): read-only, multiple allowed
- **Mutable** (`&mut T`): read-write, exclusive

### 1.3 Lifetimes
Every reference has a lifetime that must not outlive its owner.
Lifetime elision rules apply automatically when annotations are omitted.

---

## 2. Formal Rules

### RULE 1: Single Owner
Every value has exactly one owner at any point in time.
```
let a = String::new()  // a owns the string
let b = a              // ownership moves to b, a is no longer valid
```

### RULE 2: Borrow Exclusivity
At any point in time, either:
- One mutable borrow (`&mut T`), OR
- Any number of shared borrows (`&T`)

Both are NOT allowed simultaneously.

### RULE 3: Lifetime Bounds
A reference `&'a T` is valid only for the duration of `'a`.
`'a` must not outlive `T`'s owner.

### RULE 4: No Use After Move
After a value is moved, the source location MUST NOT be accessed.

### RULE 5: No Dangling References
References MUST NOT outlive their referent.

### RULE 6: Copy Types
Types implementing `نسخ_مباشر` are copied instead of moved.
Built-in copy types: `عدد`, `صحيح32`, `صحيح64`, `عائم`, `عائم32`, `عائم64`, `منطق`, `بايت`, `حرف`.

---

## 3. Implementation Guarantees

### 3.1 Borrow Checker
The borrow checker MUST enforce RULE 2 at compile time.
No runtime checks are performed for borrow violations.

### 3.2 Lifetime Inference
The compiler MUST infer lifetimes according to elision rules.
Explicit annotations MAY override inferred lifetimes.

### 3.3 Move Tracking
The compiler MUST track moves at the MIR level.
Move errors are reported as semantic errors.

---

## 4. Verification Targets

The following properties MUST be formally verified:

| Property | Verification Method | Status |
|----------|---------------------|--------|
| No use-after-free | Type system + borrow checker | ✅ Enforced |
| No double-free | Drop semantics | ✅ Enforced |
| No data races | Ownership + borrowing | ✅ Enforced |
| Memory safety | Formal verification (future) | ⏳ Planned |
| No null references | Option type system | ✅ Enforced |

---

## 5. Change History

| Version | Date | Changes |
|---------|------|---------|
| 1.0 | 2026-08-07 | Initial frozen specification |

---

## 6. Rationale

This specification is frozen to provide:
1. **Stability**: ABI and semantics are guaranteed for this version
2. **Trust**: Users can rely on ownership guarantees
3. **Formal foundation**: Basis for future formal verification
4. **Migration path**: Clear rules for future evolution

Any future changes to ownership semantics MUST:
- Increment this version
- Provide migration tooling
- Maintain backward compatibility or provide clear upgrade path
