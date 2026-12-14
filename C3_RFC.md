# C3 RFC — Type Engine Completion

> **Status:** Draft v2
> **Author:** Core Team
> **Date:** 2026-08-18
> **Depends on:** C2.1-C2.6 (all done)
> **Blocks:** C4 (Authoritative Swap), Backend Audit (B1-B6)

---

## 0. Current State

```
                    Shahin Compiler
                         |
              +----------+----------+
              |                     |
        OLD Semantic             NEW Type Engine
        authoritative              shadow
              |                     |
              |              +------+------+
              |              |             |
              |          TypeTerm      Constraint
              |          Unification   Generation
              |              |             |
              |              +------+------+
              |                     |
              |                TraitRegistry
              |                Generics
              |
              +---------- comparison --------+
```

C2 built the heart of the new Type Engine. But this heart has not yet proven it can replace the old semantic type system. The problem is no longer unification or constraint generation. The problem is **semantic coverage**.

---

## 1. Motivation

C2.1-C2.6 built a new Type Engine and proved it works on a shared corpus with zero BUG_NEW/BUG_OLD. But the new engine covers ~15% of the old SemanticAnalyzer's type responsibilities:

| Area | Old Engine | New Engine | Gap |
|------|-----------|------------|-----|
| Type identity + unification | done | done | - |
| Constraint generation | done | done | - |
| Built-in trait membership | done (6 traits) | done (6 traits) | - |
| Generic instantiation (explicit) | done | done | - |
| **TypeTerm completeness** | N/A | **5 types to Unknown** | CRITICAL |
| **User-defined traits** | full | **none** | CRITICAL |
| **Associated Types** | structural | **none** | CRITICAL |
| **Super trait traversal** | recursive | **flat only** | HIGH |
| **Method resolution** | full | **none** | HIGH |
| **Type checking diagnostics** | 19 error types | **none** | HIGH |
| **Generic type inference** | unify-based | **explicit only** | MEDIUM |
| **Coherence checking** | duplicate+overlap | **none** | LOW |

C3 closes these gaps so the new engine can become **authoritative** in C4.

**Critical principle:** No ShahinType-to-TypeTerm conversion shall turn a known type into Unknown due to TypeTerm representation gaps. Unknown must mean "genuinely unresolved/unknown", not "engine lacks representation".

---

## 2. Scope

### In Scope (C3.0-C3.6)

| Phase | Name | Deliverable |
|-------|------|-------------|
| C3.0 | Contract Freeze | Formal rules for the type system transition |
| C3.1 | TypeTerm Completion | 5 missing types + NamedStruct/NamedEnum + Unknown semantics |
| C3.2 | User-defined Trait Registry | Full registry: definitions, methods, impls, super traits |
| C3.3 | Associated Types | Projection type + declaration + resolution + bounds |
| C3.4 | Super Traits + Method Resolution | Trait graph traversal + method lookup + selection |
| C3.5 | Type Checking Diagnostics | Arabic error codes matching old contract |
| C3.6 | Migration Certificate | Full SemanticAnalyzer comparison on 350+ programs |

### Out of Scope

- **Ownership analysis** -- stays in old engine, not duplicated
- **Const evaluation** -- stays in old engine
- **Import resolution** -- stays in old engine
- **Monomorphization** -- C4 concern
- **MIR/LLVM changes** -- Backend Audit concern
- **AI/Intelligence features** -- separate track, after Type System + Backend are complete

### Important: No AI in C3

The roadmap order is:

```
C2  Type Inference foundation       done
C3  New Semantic/Type Engine         NOW
C4  Authoritative migration
C5  Backend / Executable correctness
...
AI-Native Shahin                    SEPARATE TRACK
```

AI/Intelligence is a separate architectural project, not a feature to add inside the type inference system. It will be developed independently after the compiler core is solid.

### Dependency Order

```
C3.0 (Contract Freeze) -- no deps, must be first
  |
C3.1 (TypeTerm) -- foundation for all others
  |
C3.2 (User Traits) -- depends on C3.1
  |
C3.3 (Assoc Types) -- depends on C3.2 for trait registry
  |
C3.4 (Super Traits + Methods) -- depends on C3.2 + C3.3
  |
C3.5 (Diagnostics) -- depends on C3.1-C3.4 for error surfaces
  |
C3.6 (Migration Certificate) -- depends on all above
```

---

## 3. C3.0 -- Type System Contract Freeze

Before any code changes, freeze the following contracts formally:

### 3.0.1 Who owns truth during C3?

```
SemanticAnalyzer = authoritative (keeps all type decisions)
TypeEngine       = shadow (runs alongside, comparison only)
```

No compilation decision is based on the new engine during C3.

### 3.0.2 What does Unknown mean?

```
Unknown = genuinely unresolved/unknown type

Unknown MUST NOT mean:
  - unsupported feature
  - missing TypeTerm variant
  - conversion failure
  - "the engine doesn't have a representation for this"
```

**GATE C3.0: Unknown Contract**

> If ShahinType X has a real semantic meaning, then shahin_type_to_term(X) MUST produce a TypeTerm that carries that meaning. Unknown is only for types the solver genuinely cannot determine yet (e.g., inference variables with no constraints).
>
> Using Unknown to hide a missing representation is FORBIDDEN. If you encounter a ShahinType without a TypeTerm counterpart, you MUST add the TypeTerm variant (C3.1) before proceeding.

### 3.0.3 What is TypeTerm?

TypeTerm is the **canonical representation of types** in the new type engine. It is NOT an adapter for ShahinType. The goal is:

```
AST
  |
  v
TypeTerm          <-- canonical, engine-native
  |
  v
Solver
  |
  v
TypeTerm          <-- resolved, concrete
  |
  v
canonical semantic result
```

NOT:

```
AST
  |
  v
ShahinType        <-- old, coupled
  |
  v
TypeTerm
  |
  v
Solver
  |
  v
ShahinType        <-- back to old
```

The second path keeps the new engine tethered to the old one.

### 3.0.4 Which conversions are allowed?

During C3, two conversion functions exist as bridges:

1. `shahin_type_to_term()` -- old to new (used only in shadow mode)
2. `term_to_shahin_type()` -- new to old (used only for comparison)

These are **temporary bridges**, not permanent architecture. They will be removed when the new engine becomes authoritative in C4.

### 3.0.5 Contract: no silent loss

```
RULE: shahin_type_to_term(known_type) MUST NOT produce Unknown

VIOLATION EXAMPLE (currently broken):
  ShahinType::Future(inner) => TypeTerm::Unknown  <-- FORBIDDEN

FIX REQUIRED IN C3.1:
  ShahinType::Future(inner) => TypeTerm::Compound(Future(inner))
```

---

## 4. C3.1 -- TypeTerm Completion

### 4.1 Problem

5 ShahinType variants have no TypeTerm equivalent and currently fall back to Unknown (violating C3.0 contract):

| ShahinType | Current mapping | Violation |
|------------|----------------|-----------|
| Future(Box) | Unknown | SILENT LOSS |
| EnumVariant(String, String) | Unknown | SILENT LOSS |
| Send | Unknown | SILENT LOSS |
| Sync | Unknown | SILENT LOSS |
| Region(Box) | Unknown | SILENT LOSS |

Additionally, Struct and Enum become indistinguishable after round-trip: both map to `Named(name, [])`.

### 4.2 Solution

**New TypeTerm structure:**

```rust
pub enum TypeTerm {
    Var(TypeVarKind),
    Primitive(PrimitiveType),
    Compound(CompoundType),
    Unknown,
    Marker(String),  // Send, Sync
}

pub enum CompoundType {
    // Existing:
    Function { params: Vec<TypeTerm>, ret: Box<TypeTerm> },
    Array { element: Box<TypeTerm>, len: Option<usize> },
    Reference { inner: Box<TypeTerm>, mutable: bool },
    Optional(Box<TypeTerm>),
    Named { name: String, args: Vec<TypeTerm> },
    Pointer(Box<TypeTerm>),
    TraitObject(String),
    // C3.1 additions:
    Future(Box<TypeTerm>),
    EnumVariant { enum_name: String, variant_name: String },
    Region(Box<TypeTerm>),
    NamedStruct { name: String, fields: Vec<(String, TypeTerm)> },
    NamedEnum { name: String, variants: Vec<(String, Vec<TypeTerm>)> },
}
```

**Unknown semantics (per C3.0):**

```rust
// BEFORE (FORBIDDEN):
ShahinType::Future(inner) => TypeTerm::Unknown  // silent loss

// AFTER (REQUIRED):
ShahinType::Future(inner) => TypeTerm::Compound(Future(
    Box::new(shahin_type_to_term(&inner))
))
```

**NamedStruct vs NamedEnum:**

```rust
// Struct: preserves field info
ShahinType::Struct("Point", fields) =>
    TypeTerm::Compound(NamedStruct {
        name: "Point",
        fields: vec![("s", Number), ("w", Number)]
    })

// Enum: preserves variant info
ShahinType::Enum("Shape", variants) =>
    TypeTerm::Compound(NamedEnum {
        name: "Shape",
        variants: vec![("circle", [Number]), ("rect", [Number, Number])]
    })

// Generic: keeps args
ShahinType::Generic("قائمة", [Number]) =>
    TypeTerm::Compound(Named { name: "قائمة", args: [Number] })
```

**GATE C3.1: Semantic Type Distinction**

> NamedStruct, NamedEnum, and Named (generic) MUST be distinguishable at all times:
>
> - `NamedStruct("Point", fields)` can NEVER equal `NamedEnum("Point", variants)`
> - `NamedStruct("Point", fields)` can NEVER equal `Named("Point", [])`
> - Round-trip: ShahinType::Struct -> TypeTerm -> ShahinType::Struct preserves field info
> - Round-trip: ShahinType::Enum -> TypeTerm -> ShahinType::Enum preserves variant info
>
> Tests must prove: after round-trip, struct is still struct, enum is still enum, generic is still generic. No collapse.

### 4.3 Files Changed

| File | Change |
|------|--------|
| `src/type_inference/error.rs` | Add Future, EnumVariant, Region, NamedStruct, NamedEnum, Marker |
| `src/type_inference/constraint_generator.rs` | Handle 5+ new variants in shahin_type_to_term() |
| `src/type_inference/pipeline_bridge.rs` | Handle new variants in term_to_shahin_type() |
| `src/type_inference/constraint_solver.rs` | Unification for new variants |
| `src/type_inference/constraint_gen.rs` | Constraint generation for Future, EnumVariant |

### 4.4 Tests

- `test_c31_future_roundtrip` -- Future<Number> survives conversion
- `test_c31_enum_variant_roundtrip` -- EnumVariant preserved
- `test_c31_marker_send_sync` -- Send, Sync as TypeTerm
- `test_c31_named_struct_preserves_fields` -- struct field info survives
- `test_c31_named_enum_preserves_variants` -- enum variant info survives
- `test_c31_no_unknown_for_known_types` -- C3.0 contract enforcement
- Gate: `g_c31_*` -- all new variants unify correctly
- Gate: `g_c31_struct_enum_distinguishable` -- NamedStruct != NamedEnum

### 4.5 Estimate: 2-3 days

---

## 5. C3.2 -- User-defined Trait Registry

### 5.1 Problem

The current TraitRegistry only knows 6 built-in traits with primitive type implementations. When a user writes a custom trait and implements it, the new engine has no idea.

### 5.2 Solution

**Extend TraitRegistry to be a full trait knowledge base:**

```rust
pub struct TraitRegistry {
    // Built-in (existing):
    definitions: HashMap<String, TraitDefinition>,
    impls: HashMap<String, HashSet<String>>,

    // C3.2 additions:
    user_definitions: HashMap<String, TraitDefinition>,
    user_impls: HashMap<String, HashMap<String, TraitImplInfo>>,
    trait_methods: HashMap<String, HashMap<String, MethodInfo>>,
}

pub struct TraitDefinition {
    pub name: String,
    pub methods: Vec<MethodInfo>,
    pub has_default_impl: bool,
    pub super_traits: Vec<String>,  // C3.4
}

pub struct TraitImplInfo {
    pub trait_name: String,
    pub type_name: String,
    pub methods: HashMap<String, MethodInfo>,
}

pub struct MethodInfo {
    pub name: String,
    pub params: Vec<TypeTerm>,
    pub return_type: TypeTerm,
}
```

**The trait solver does NOT hardcode trait names:**

```rust
// BEFORE (FORBIDDEN):
if trait_name == "قابل_للجمع" { ... }

// AFTER (REQUIRED):
registry.check_type_term(&resolved, trait_name)
// TraitRegistry decides, not the solver
```

**Registration flow:**

```
AST: trait declaration
  |
  v
ConstraintGen: visit trait node
  |
  v
TraitRegistry.register_user_trait(name, methods)
  |
  v
AST: impl block
  |
  v
ConstraintGen: visit impl node
  |
  v
TraitRegistry.register_user_impl(trait, type, methods)
```

### 5.3 Files Changed

| File | Change |
|------|--------|
| `src/type_inference/trait_registry.rs` | Extend TraitDefinition, add registration API |
| `src/type_inference/trait_aware_solver.rs` | Query user traits in verify_traits() |
| `src/type_inference/constraint_gen.rs` | Feed trait/impl data to registry |
| `src/shadow_mode.rs` | Extract user trait facts from new engine |

### 5.4 Tests

- `test_c32_register_user_trait`
- `test_c32_register_user_impl`
- `test_c32_check_user_trait_satisfied`
- `test_c32_check_user_trait_unsatisfied`
- `test_c32_user_trait_in_solver`
- `test_c32_multiple_impls_same_trait`
- Gate: `g_c32_*`

### 5.5 Estimate: 3-4 days

---

## 6. C3.3 -- Associated Types

### 6.1 Problem

The old engine has a complete associated type infrastructure (declarations, registry, resolver, bounds checker) in src/associated_types/. The new engine has nothing. This blocks generics from working with traits that have associated types (e.g., Iterator).

### 6.2 Solution

**Add Projection to TypeTerm:**

```rust
pub enum CompoundType {
    // ... existing ...
    Projection {
        base: Box<TypeTerm>,
        trait_name: String,
        associated_name: String,
    },
}
```

**Example:**

```
Iterator::Item for قائمة<Number>
  =>
  Projection {
      base: Named("قائمة", [Number]),
      trait_name: "iterator",
      associated_name: "Item",
  }
  =>
  resolves to: Number
```

**Resolution chain:**

```
Projection { base, trait, assoc }
  |
  v
TraitRegistry: find impl of trait for base type
  |
  v
TraitImplInfo: find associated type mapping
  |
  v
Concrete TypeTerm
```

**Reuse from old engine:**
- `src/associated_types/definitions.rs` -- AssociatedTypeDecl, AssociatedTypeImpl
- `src/associated_types/registry.rs` -- AssociatedTypeRegistry (wrap)
- `src/associated_types/resolver.rs` -- adapt to TypeTerm

### 6.3 Files Changed

| File | Change |
|------|--------|
| `src/type_inference/error.rs` | Add Projection to CompoundType |
| `src/type_inference/trait_registry.rs` | Store associated type mappings |
| `src/type_inference/constraint_gen.rs` | Emit projection constraints |
| `src/type_inference/constraint_solver.rs` | Resolve projections after unification |
| `src/associated_types/resolver.rs` | Adapt to use TypeTerm |

### 6.4 Tests

- `test_c33_projection_basic`
- `test_c33_projection_resolution`
- `test_c33_projection_in_generic`
- `test_c33_associated_type_bounds`
- Gate: `g_c33_*`

**GATE C3.3: Projection Must Be a First-Class Type**

> Projection is NOT an AST-like container. It MUST be:
>
> - **Unifiable:** `Projection { base: قائمّة<Number>, trait: "قائمة", assoc: "نوع_العنصر" }` unifies with `Number` if the impl says so
> - **Substitutable:** When T = قائمّة<Number>, Projection { base: T, ... } substitutes T correctly
> - **Resolvable:** solver.resolve(Projection) MUST produce a concrete TypeTerm or fail, never leave Projection unresolved
>
> Tests must prove all three properties. If Projection can't unify/substitute/resolve, it's not an associated type — it's a type annotation wrapper.

### 6.5 Estimate: 3-4 days

---

## 7. C3.4 -- Super Traits + Method Resolution

### 7.1 Problem

The new engine only does flat membership check. It cannot:
- Traverse super trait chains
- Resolve methods on types
- Handle diamond inheritance

### 7.2 Solution

**Super Traits:**

```rust
impl TraitRegistry {
    /// Check if type implements trait, including super trait chain.
    fn check_with_supertraits(
        &self,
        type_name: &str,
        trait_name: &str,
        visited: &mut HashSet<String>,
    ) -> bool {
        if visited.contains(trait_name) { return false; }
        visited.insert(trait_name);

        // Direct check
        if self.check_impl(type_name, trait_name) { return true; }

        // Super trait check
        if let Some(def) = self.get_definition(trait_name) {
            for super_trait in &def.super_traits {
                if self.check_with_supertraits(type_name, super_trait, visited) {
                    return true;
                }
            }
        }
        false
    }
}
```

**Method Resolution:**

```
x.method(args)
  |
  v
Resolve type of x
  |
  v
Search inherent methods on type
  |
  v (if not found)
Search trait methods on type's trait impls
  |
  v (if not found)
Search super trait methods
  |
  v
Select best candidate (signature match)
  |
  v
Emit call constraint with resolved signature
```

### 7.3 Files Changed

| File | Change |
|------|--------|
| `src/type_inference/trait_registry.rs` | Super traits, method resolution API |
| `src/type_inference/trait_aware_solver.rs` | Super trait traversal |
| `src/type_inference/constraint_gen.rs` | Method call resolution |

### 7.4 Tests

- `test_c34_super_trait_basic`
- `test_c34_super_trait_chain`
- `test_c34_super_trait_cycle_detection`
- `test_c34_method_resolution_concrete`
- `test_c34_method_resolution_typevar`
- `test_c34_method_inherent_before_trait`
- Gate: `g_c34_*`

### 7.5 Estimate: 4-5 days

---

## 8. C3.5 -- Type Checking Diagnostics

### 8.1 Problem

The new engine produces no user-facing error messages. All type errors go through the old SemanticAnalyzer.

### 8.2 Solution

**New error types matching old contract:**

```rust
pub enum TypeError {
    // Matching old SemanticErrorType:
    TypeMismatch { expected: String, found: String, span: NodeId },
    UndefinedType { name: String, span: NodeId },
    UndefinedVariable { name: String, span: NodeId },
    TraitNotImplemented { type_name: String, trait_name: String, span: NodeId },
    SuperTraitNotImplemented { type_name: String, super_trait: String, span: NodeId },
    MethodNotFound { type_name: String, method_name: String, span: NodeId },
    AmbiguousMethod { candidates: Vec<String>, span: NodeId },
    GenericArityMismatch { expected: usize, found: usize, span: NodeId },
    GenericBoundFailure { type_name: String, trait_name: String, span: NodeId },
    AssociatedTypeMissing { trait_name: String, assoc_name: String, span: NodeId },
    AssociatedTypeMismatch { expected: String, found: String, span: NodeId },
    InvalidMethodSignature { trait_name: String, method_name: String, reason: String, span: NodeId },
    DuplicateImpl { trait_name: String, type_name: String, span: NodeId },
}
```

**Every error includes:**
- Arabic error message
- Stable error code (TE0001, TE0002, ...)
- Source span (NodeId -> source location)

**Integration:**

```
TypeEngine errors
  |
  v
Diagnostic { code, message, span }
  |
  v
CompilerSession (alongside old engine errors)
```

### 8.3 Files Changed

| File | Change |
|------|--------|
| `src/type_inference/error.rs` | Extend TypeError with 13 new variants |
| `src/type_inference/constraint_gen.rs` | Collect errors during generation |
| `src/type_inference/constraint_solver.rs` | Produce errors on failure |
| `src/type_inference/trait_aware_solver.rs` | Produce errors on trait failure |
| `src/lib.rs` | Surface new engine errors |

### 8.4 Tests

- `test_c35_type_mismatch_error`
- `test_c35_undefined_type_error`
- `test_c35_trait_not_implemented_error`
- `test_c35_arabic_error_messages`
- `test_c35_error_codes_stable`
- Gate: `g_c35_*`

### 8.5 Estimate: 2-3 days

---

## 9. C3.6 -- Migration Certificate

### 9.1 Problem

C2.6 validated on 19 programs. After C3.1-C3.5, we need to validate on 350+ programs.

### 9.2 Solution

This is NOT a regression test. This is a **Migration Certificate**.

**What we prove:**

```
Old SemanticAnalyzer          New Type Engine
       |                            |
       | decisions                  | decisions
       v                            v
    Canonical result  <===>  Canonical result
```

**We compare semantic decisions, NOT implementation details:**

```
OLD: ShahinType::Struct("Point", fields)
NEW: TypeTerm::Compound(NamedStruct { name: "Point", ... })

Does NOT matter that the structures differ.

What matters:
  - Point is a struct
  - Point.s : Number
  - Point has field "s"
  - 5 + 3 : Number
  - function signature matches
```

**Classification categories:**

| Class | Meaning | Count allowed |
|-------|---------|---------------|
| SAME | Both engines agree exactly | N (good) |
| EXPECTED | Documented architectural difference | N (good, each with reason) |
| UNSUPPORTED | New engine lacks feature | N (tracked, deferred to C4) |
| BUG_NEW | Regression in new engine | **MUST be 0** |
| BUG_OLD | Bug in old engine | N (informational) |

**Certificate format:**

```
C3.6 MIGRATION CERTIFICATE
Shared-feature programs: 350+
SAME:              N
EXPECTED:          N  (each with documented reason)
UNSUPPORTED:       N
BUG_NEW:           0  (hard gate)
BUG_OLD:           N  (informational)
Unclassified:      0  (hard gate)
CERTIFICATE: PASS/FAIL
```

**Gate:**
- BUG_NEW must be 0
- Unclassified must be 0
- If FAIL: analyze each BUG_NEW, fix before proceeding to C4

**GATE C3.6: Every Diff Must Be Classified and Explained**

> A green test suite is NOT sufficient. The Migration Certificate is only PASS if:
>
> 1. EVERY difference between old and new engine is classified (SAME / EXPECTED / UNSUPPORTED / BUG_NEW / BUG_OLD)
> 2. EVERY EXPECTED difference has a written reason (one sentence minimum)
> 3. EVERY UNSUPPORTED difference is tracked for future work
> 4. Zero Unclassified entries remain
> 5. Zero BUG_NEW entries remain
>
> If any diff is unclassified, C4 cannot start. You must classify it first, even if the classification is "UNSUPPORTED — deferred to C4".

### 9.3 Files Changed

| File | Change |
|------|--------|
| `tests/c36_migration_certificate.rs` | New test file |
| `src/shadow_mode.rs` | Extended classification |

### 9.4 Estimate: 2-3 days

---

## 10. Roadmap: Two Independent Tracks

```
TRACK A -- Compiler Core
=========================
C1                  done
C2.1 Type Identity  done
C2.2 ConstraintGen  done
C2.3 Traits         done
C2.4 Generics       done
C2.5 Integration    done
C2.6 Differential   done
 |
C3.0 Contract Freeze
C3.1 TypeTerm Completion
C3.2 User Traits
C3.3 Associated Types
C3.4 SuperTraits + Method Resolution
C3.5 Diagnostics
C3.6 Migration Certificate
 |
C4 Migration
Type Engine becomes authoritative
 |

TRACK B -- Backend Audit (independent, after C4)
================================================
B1 Runtime representation (Number, Struct, Enum, Array, Ref)
B2 MIR correctness (expressions, assignment, loops, match, functions, return)
B3 LLVM lowering (scalar, struct, array, enum, pointer, calls)
B4 Runtime ABI (allocation, array runtime, string runtime, memory management)
B5 Control flow (if, else, match, for, while, break/continue)
B6 Differential executable tests (source -> compiler -> executable -> output)
 |
Executable Conformance
source -> compiler -> LLVM IR -> executable -> actual output == expected output
```

**Rule: do not mix the tracks.**

Track B problems (ArrayLiteral, for-each, array-as-struct, LLVM IR issues) are real but do not block Track A. They are collected for Backend Audit.

---

## 11. Testing Strategy

### Per-Phase Gates

Each C3.x phase has:
1. **Unit tests** -- test new functionality in isolation
2. **Gate tests** -- named `g_c3x_*`, must all pass
3. **Regression** -- `cargo test --lib` must remain green

### C3.6 Final Gate

- Run full regression after C3.6
- Run migration certificate on 350+ programs
- Zero BUG_NEW is a hard requirement
- Zero Unclassified is a hard requirement

### Shadow Mode Remains Throughout C3

```
Old engine = authoritative (all compilation decisions)
New engine = shadow (comparison only)
```

No compilation decision is based on the new engine during C3. This changes only in C4.

---

## 12. Rollout Plan

```
Week 1:  C3.0 (Contract Freeze) + C3.1 (TypeTerm)
Week 2:  C3.2 (User Traits)
Week 3:  C3.3 (Associated Types)
Week 4:  C3.4 (SuperTraits + Methods)
Week 5:  C3.5 (Diagnostics) + C3.6 (Migration Certificate)
Week 6:  Buffer for fixes if C3.6 reveals issues
```

### Risk Mitigation

| Risk | Mitigation |
|------|------------|
| C3.6 reveals many BUG_NEW | Fix each before proceeding; never auto-classify as EXPECTED |
| New engine too slow for 350+ | Profile; optimize constraint generation |
| Old engine features hard to replicate | Document as UNSUPPORTED; handle in C4 |
| Associated types too complex | Implement minimal version first; defer complex cases |
| Generic inference interacts with traits | Design after C3.2/C3.3 complete |

---

## 13. Ownership

| Phase | Owner | Reviewer |
|-------|-------|----------|
| C3.0 | Core Team | User |
| C3.1 | Core Team | User |
| C3.2 | Core Team | User |
| C3.3 | Core Team | User |
| C3.4 | Core Team | User |
| C3.5 | Core Team | User |
| C3.6 | Core Team | User + Certificate |

---

## 14. Success Criteria

C3 is complete when:

1. **C3.0:** Contracts frozen and documented
2. **C3.1:** Zero ShahinType maps to Unknown; NamedStruct != NamedEnum
3. **C3.2:** User-defined traits work through the new engine
4. **C3.3:** Associated type projections resolve correctly
5. **C3.4:** Super trait chains resolve with cycle detection; method resolution works
6. **C3.5:** All type errors produce Arabic messages with stable codes
7. **C3.6:** Migration certificate PASSes on 350+ programs with 0 BUG_NEW

Then C4 can begin: new engine becomes authoritative, old engine becomes shadow (type responsibilities only), eventually removed.

---

## 15. C4 Authoritative Gate

Before the new Type Engine becomes authoritative, ALL of the following must pass:

```
New Engine (C3.6 Migration Certificate PASS)
    |
    v
GATE 1: Semantic Decision Certificate
    All type decisions match or are documented differences
    |
    v
GATE 2: Ownership Regression
    All existing tests pass with new engine as authoritative
    |
    v
GATE 3: MIR Regression
    MIR output unchanged or documented differences only
    |
    v
GATE 4: LLVM Regression
    LLVM IR output unchanged or documented differences only
    |
    v
GATE 5: Executable Conformance
    source -> compiler -> executable -> expected output
    |
    v
ONLY THEN: New Engine = Authoritative
```

**Why this matters:**

Type system tests can be green while the real pipeline (MIR → LLVM → executable) carries hidden problems. This happened with Backend (ArrayLiteral, for-each, array-as-struct issues). We must not repeat that pattern.

**The C4 gate is a FULL PIPELINE gate, not just a type system gate.**

---

## 16. What Comes After C3

```
C3.6 done (Migration Certificate PASS)
  |
C4   Authoritative Swap
  |   New Type Engine -> authoritative
  |   Old SemanticAnalyzer -> shadow (type responsibilities only)
  |   Remove duplicated type logic
  |   Remove shahin_type_to_term / term_to_shahin_type bridges
  |   350+ regression tests prove nothing broke
  |
  +---- Semantic Migration (continues in background)
  |
  +---- TRACK B: Backend Audit B1-B6
         |
         Executable Conformance
         source -> compiler -> executable -> expected output
```

Only after BOTH tracks complete:

```
Type System    complete
Semantic       migrated
Backend        audited
Executables    conformant
  |
Certification
```
