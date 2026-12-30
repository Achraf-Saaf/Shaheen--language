# Shahin Compiler Specification

This document defines the formal specification for the Shahin compiler, specifying the rules for identifier resolution, generic resolution, trait resolution, ownership, move, borrow, lifetime, pattern matching, and type inference.

## Principles

### INV-SPEC-01: Deterministic Resolution
All resolution (identifier, generic, trait) is deterministic and reproducible.

### INV-SPEC-02: Type Safety
All type operations are type-safe and well-defined.

### INV-SPEC-03: Memory Safety
All memory operations are memory-safe and well-defined.

## 1. Identifier Resolution

### INV-SPEC-04: Identifier Uniqueness
Each identifier in a scope must be unique.

### INV-SPEC-05: Shadowing Rules
Identifiers can shadow outer scope identifiers, but not same-scope identifiers.

### INV-SPEC-06: Resolution Order
Identifier resolution follows this order:
1. Local scope
2. Function parameters
3. Function scope
4. Module scope
5. Parent module scope
6. Global scope

### INV-SPEC-07: Use-Before-Definition
Identifiers must be defined before use, except for:
- Forward declarations (functions, structs)
- Recursive definitions (functions)

### INV-SPEC-08: Module Resolution
Module identifiers are resolved using the module graph:
1. Local module
2. Imported modules
3. Standard library modules

## 2. Generic Resolution

### INV-SPEC-09: Generic Parameter Uniqueness
Generic parameters must be unique within a generic declaration.

### INV-SPEC-10: Generic Parameter Scope
Generic parameters are in scope for the entire generic declaration.

### INV-SPEC-11: Generic Instantiation
Generic types are instantiated with concrete type arguments:
- Type arguments must satisfy trait bounds
- Type arguments must be valid types
- Type arguments must not create infinite recursion

### INV-SPEC-12: Trait Bounds
Trait bounds are checked at instantiation time:
- All trait bounds must be satisfied
- Trait bounds are checked in declaration order
- Trait bounds are transitive

### INV-SPEC-13: Generic Inference
Type arguments can be inferred from usage:
- Inference is based on function arguments and return type
- Inference is deterministic
- Inference fails if ambiguous

## 3. Trait Resolution

### INV-SPEC-14: Trait Implementation Uniqueness
Each trait can be implemented for a type at most once (coherence).

### INV-SPEC-15: Trait Implementation Visibility
Trait implementations follow the visibility rules of the trait and type.

### INV-SPEC-16: Trait Method Resolution
Trait methods are resolved using:
1. Explicit trait qualification (e.g., `Trait::method`)
2. Method lookup on trait object
3. Default implementation if available

### INV-SPEC-17: Trait Bounds Checking
Trait bounds are checked at:
- Generic instantiation time
- Function call time
- Method call time

### INV-SPEC-18: Trait Specialization
Trait implementations can be specialized:
- More specific implementations override less specific ones
- Specialization is checked for coherence
- Specialization is deterministic

## 4. Ownership Rules

### INV-SPEC-19: Single Owner
Each value has exactly one owner at any point in time.

### INV-SPEC-20: Ownership Transfer
Ownership is transferred on:
- Move assignment
- Function call (move semantics)
- Return from function
- Closure capture (move)

### INV-SPEC-21: Ownership Scope
Ownership is tied to scope:
- Owner goes out of scope → value is dropped
- Ownership cannot outlive scope
- Ownership can be transferred out of scope

### INV-SPEC-22: Copy Semantics
Types with copy semantics can be copied without ownership transfer:
- Primitive types (Number, Boolean, Character)
- Types implementing `Copy` trait
- Copy is explicit via `clone` method

### INV-SPEC-23: Move Semantics
Types with move semantics cannot be copied:
- String, Array, Struct, Enum, Trait Object
- Ownership is transferred on assignment
- Source becomes invalid after move

## 5. Move Rules

### INV-SPEC-24: Move Validity
A value can be moved only if:
- It is not borrowed
- It is not already moved
- It is not used after move

### INV-SPEC-25: Move After Borrow
A value cannot be moved while borrowed:
- Immutable borrow: move allowed after borrow ends
- Mutable borrow: move not allowed during borrow

### INV-SPEC-26: Partial Move
Partial moves are not allowed:
- Struct fields cannot be partially moved
- Array elements cannot be partially moved
- Entire value must be moved or not moved

### INV-SPEC-27: Move Inference
Move semantics are inferred from type:
- Copy types: copy semantics
- Non-copy types: move semantics
- Explicit move via `move` keyword

## 6. Borrow Rules

### INV-SPEC-28: Borrow Validity
A borrow is valid only if:
- The borrowed value exists
- The borrowed value is not mutably borrowed
- The borrowed value is not moved during borrow

### INV-SPEC-29: Borrow Exclusivity
- Multiple immutable borrows allowed
- Only one mutable borrow at a time
- Mutable and immutable borrows cannot coexist

### INV-SPEC-30: Borrow Lifetime
Borrow lifetime is determined by:
- Explicit lifetime annotation
- Lifetime elision rules
- Borrow scope

### INV-SPEC-31: Borrow Escape
Borrows cannot escape their scope unless:
- Lifetime is explicitly extended
- Borrowed value has `'static` lifetime
- Borrow is returned from function

### INV-SPEC-32: Borrow Checker
Borrow checker enforces:
- No data races
- No use-after-free
- No dangling pointers
- No use-after-move

## 7. Lifetime Rules

### INV-SPEC-33: Lifetime Annotation
Lifetimes must be annotated for:
- Function parameters (references)
- Function return values (references)
- Struct fields (references)
- Enum variants (references)

### INV-SPEC-34: Lifetime Elision
Lifetimes can be elided when:
- Single reference parameter (elided to output)
- Multiple reference parameters with same lifetime
- Methods with `self` reference

### INV-SPEC-35: Lifetime Subtyping
Longer lifetimes can substitute shorter lifetimes:
- `'static` can substitute any lifetime
- Longer lifetime can substitute shorter lifetime
- Subtyping is transitive

### INV-SPEC-36: Lifetime Variance
Lifetime variance is:
- Covariant for immutable references
- Invariant for mutable references
- Invariant for types with mutable references

### INV-SPEC-37: Lifetime Bounds
Lifetime bounds specify:
- Minimum lifetime requirements
- Lifetime relationships
- Lifetime constraints

## 8. Pattern Matching Rules

### INV-SPEC-38: Pattern Exhaustiveness
Pattern matching must be exhaustive:
- All enum variants must be covered
- All possible values must be covered
- Wildcard pattern `_` covers remaining cases

### INV-SPEC-39: Pattern Uniqueness
Patterns must be unique:
- No overlapping patterns
- No redundant patterns
- Order matters (first match wins)

### INV-SPEC-40: Pattern Binding
Pattern bindings follow these rules:
- Bindings are immutable by default
- Bindings can be mutable with `mut`
- Bindings are scoped to match arm

### INV-SPEC-41: Pattern Guards
Pattern guards are:
- Boolean expressions
- Evaluated after pattern match
- Can reference bindings

### INV-SPEC-42: Pattern Refutability
Patterns can be:
- Irrefutable (always matches): `x`, `_`
- Refutable (may not match): `Some(x)`, `1`

## 9. Type Inference Rules

### INV-SPEC-43: Type Inference Determinism
Type inference is deterministic:
- Same code → same inferred types
- Inference order does not affect result
- Inference is reproducible

### INV-SPEC-44: Type Inference Scope
Type inference is scoped to:
- Function body
- Block scope
- Expression scope

### INV-SPEC-45: Type Inference Algorithm
Type inference uses:
- Hindley-Milner type system
- Unification-based inference
- Constraint solving

### INV-SPEC-46: Type Inference Failure
Type inference fails when:
- Types are ambiguous
- Types are contradictory
- Types cannot be unified

### INV-SPEC-47: Type Inference Limits
Type inference has limits:
- Recursive types require explicit annotation
- Generic types may require explicit annotation
- Complex expressions may require explicit annotation

## 10. Error Handling Rules

### INV-SPEC-48: Error Propagation
Errors are propagated explicitly:
- `Result<T, E>` type for fallible operations
- `?` operator for error propagation
- Explicit error handling required

### INV-SPEC-49: Error Types
Error types must:
- Implement `Error` trait
- Provide error context
- Support error chaining

### INV-SPEC-50: Panic Behavior
Panics are:
- Unrecoverable errors
- Stack unwinding
- Resource cleanup via `Drop`

## References
- [MEMORY_MODEL.md](MEMORY_MODEL.md) - Formal memory model
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [TRUSTED_COMPUTING_BASE.md](TRUSTED_COMPUTING_BASE.md) - Trusted Computing Base
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
