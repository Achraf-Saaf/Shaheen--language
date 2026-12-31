# Compiler Invariants

This document defines the architectural invariants that the Shahin compiler must maintain.

## Formal Compiler Contract

### INV-LEX-01: Token Span Completeness

Every Token produced by the Lexer must have a valid Span (start and end positions) that accurately represents its location in the source code.

**Contract:**
- Every Token has a Span
- Span.start <= Span.end
- Span positions are within source bounds
- Spans are non-overlapping for consecutive tokens

**Validation:**
- Lexer validates spans during tokenization
- Parser validates spans during AST construction
- Audit: `cargo xtask invariant-audit` checks span completeness

---

### INV-PARSE-01: AST Syntactic Validity

Every AST produced by the Parser must be syntactically valid according to the Shahin grammar.

**Contract:**
- No unmatched delimiters (parentheses, braces, brackets)
- All expressions have valid operator precedence
- All statements have valid structure
- No orphaned nodes in the AST

**Validation:**
- Parser validates syntax during parsing
- AST validator checks structure after parsing
- Audit: `cargo xtask invariant-audit` runs AST validator

---

### INV-AST-01: Identifier Symbol Binding

Every Identifier in the AST must be bound to a Symbol (or explicitly marked as unresolved for Name Resolution).

**Contract:**
- No Identifier exists without Symbol binding
- ResolvedIdentifier has valid SymbolId
- Unresolved identifiers are marked for Name Resolution
- SymbolId references are valid (not dangling)

**Validation:**
- Name Resolution validates symbol binding
- AST validator checks identifier completeness
- Audit: `cargo xtask invariant-audit` validates symbol bindings

---

### INV-SEM-01: Expression Type Completeness

Every Expression in the Semantic Analysis must have a resolved Type.

**Contract:**
- No Expression has UnknownType after Semantic Analysis
- Type inference completes for all expressions
- Type resolution succeeds for all identifiers
- Generic types are instantiated with concrete parameters

**Validation:**
- Semantic Analysis validates type completeness
- Type checker ensures no UnknownType remains
- Audit: `cargo xtask invariant-audit` checks type completeness

---

### INV-SEM-02: Semantic Type Consistency

All types in the Semantic Analysis must be internally consistent and well-formed.

**Contract:**
- No recursive type definitions without indirection
- No type cycles in trait bounds
- All type parameters are properly bound
- All generic instantiations are valid

**Validation:**
- Type checker validates type consistency
- Trait resolution validates trait bounds
- Audit: `cargo xtask invariant-audit` checks type consistency

---

### INV-MIR-01: Local Definition Completeness

Every Local in MIR must be defined before use.

**Contract:**
- No Local is used before definition
- All Local IDs are unique within a function
- Local definitions have valid types
- No dangling Local references

**Validation:**
- MIR validator checks local definitions
- SSA validator ensures definition before use
- Audit: `cargo xtask invariant-audit` validates MIR locals

---

### INV-MIR-02: SSA Form Correctness

MIR must be in valid Static Single Assignment (SSA) form.

**Contract:**
- Every Local is assigned exactly once
- All phi nodes have valid predecessors
- No use-before-def in SSA form
- Dominance tree is valid

**Validation:**
- MIR validator checks SSA properties
- Dominance validator ensures correctness
- Audit: `cargo xtask invariant-audit` validates SSA form

---

### INV-NLL-01: No Use After Move

No value may be used after it has been moved.

**Contract:**
- Move analysis tracks all moves
- No use of moved values
- Move paths are correctly computed
- Borrow checker enforces move semantics

**Validation:**
- NLL validator checks use-after-move
- Borrow checker validates move semantics
- Audit: `cargo xtask invariant-audit` validates NLL

---

### INV-LLVM-01: No TypeVar in Code Generation

No TypeVar may reach LLVM IR generation (INV-GEN-01 renamed for consistency).

**Contract:**
- All TypeVars are resolved before MIR generation
- LLVM IR contains only concrete types
- No generic types in final IR
- TypeVar fallback is forbidden

**Validation:**
- TypeVar audit counts TypeVars at each stage
- LLVM IR validator checks for TypeVars
- Audit: `cargo xtask audit-typevars` validates TypeVar resolution

---

### INV-LLVM-02: Runtime ABI Consistency

Every Runtime Call in LLVM IR must match the registered Runtime ABI.

**Contract:**
- Function names match runtime registry
- Parameter counts match ownership signatures
- Return types match runtime declarations
- Calling convention is correct

**Validation:**
- Runtime ABI validator checks calls
- Ownership signature validator matches parameters
- Audit: `cargo xtask audit-runtime-abi` validates ABI consistency

---

### INV-CODEGEN-01: IR Compilability

All generated LLVM IR must be compilable by llc without errors.

**Contract:**
- No invalid LLVM IR syntax
- No undefined references
- No type mismatches in IR
- All external declarations are present

**Validation:**
- LLVM IR validator checks syntax
- Link validator checks references
- Audit: `cargo xtask invariant-audit` validates IR compilability

---

## Cross-Stage Invariants

### INV-X-01: Symbol Identity Stability

Every SymbolId must remain identical throughout the compiler pipeline.

**Contract:**
- SymbolId created in Name Resolution never changes
- No stage recreates SymbolId from String
- SymbolId references are never invalidated
- SymbolId is the single source of truth for identity

**Validation:**
- Identity validator tracks SymbolId lifecycle
- Audit: `cargo xtask invariant-audit` checks symbol identity stability
- Proof Obligation: `symbol_identity.rs`

---

### INV-X-02: Type Identity Stability

Every TypeId must refer to the same semantic type through every stage.

**Contract:**
- TypeId created in Semantic Analysis never changes
- No stage recreates TypeId from String
- TypeId references are never invalidated
- TypeId is the single source of truth for types

**Validation:**
- Type validator tracks TypeId lifecycle
- Audit: `cargo xtask invariant-audit` checks type identity stability
- Proof Obligation: `type_id.rs`

---

### INV-X-03: No Semantic Identity Recreation

No stage may recreate semantic identity (SymbolId, TypeId, TraitId, FunctionId) after Name Resolution.

**Contract:**
- All semantic identities are created in Name Resolution or Semantic Analysis
- No `lookup(name)` → new_id after Semantic Analysis
- No String-based identity creation in later stages
- All identity operations use canonical IDs only

**Validation:**
- Identity audit detects String-based identity creation
- Audit: `cargo xtask audit-name-lookups` validates identity recreation
- Proof Obligation: `identity_audit.rs`

---

### INV-X-04: Lowering Semantics Preservation

Lowering transformations (AST → MIR → LLVM) must preserve program semantics.

**Contract:**
- AST → MIR is a representational transformation only
- MIR → LLVM is a representational transformation only
- No semantic meaning is lost during lowering
- All optimizations preserve observable behavior

**Validation:**
- Lowering validator checks semantic preservation
- Audit: `cargo xtask invariant-audit` validates lowering correctness
- Proof Obligation: `lowering_validator.rs`

---

### INV-X-05: LLVM Value Traceability

Every generated LLVM value must be traceable back to a MIR value.

**Contract:**
- Each LLVM IR value has a corresponding MIR local
- Debug metadata links LLVM to MIR
- No orphaned LLVM values without source
- Traceability is preserved through optimization

**Validation:**
- Debug validator checks traceability
- Audit: `cargo xtask invariant-audit` validates LLVM traceability
- Proof Obligation: `debug_validator.rs`

---

## Identity

### INV-ID-01: Universal Semantic Decision Invariant (formerly INV-MD35)

Every semantic decision MUST be derived exclusively from canonical identities or canonical semantic artifacts (e.g. ResolvedIdentifier). Textual names may only be used for parsing, diagnostics, serialization, debugging, and developer tooling.

This invariant applies to ALL stages after Name Resolution, not just individual files.

## Generics

### INV-GEN-01: TypeVar Resolution Invariant (formerly INV-MD40, now INV-LLVM-01)

No unresolved TypeVar may reach LLVM IR generation.

#### Rationale

TypeVars represent type parameters in generic definitions. They must be resolved to concrete types during instantiation before code generation. If a TypeVar reaches LLVM IR generation, it means type information was lost in the pipeline, which can lead to:
- Incorrect ABI
- Wrong return types
- Runtime bugs
- Silent type mismatches

#### Contract

```
Parser
    ↓
Semantic Analysis
    TypeVars allowed in generic definitions
    ↓
Instantiation
    TypeVars resolved to concrete types
    ↓
MIR Construction
    No unresolved TypeVars allowed
    ↓
LLVM IR Generation
    No TypeVars allowed (ERROR if found)
```

#### Allowed TypeVar Locations

- Generic struct definitions: `هيكل صندوق<ت> { القيمة: ت }`
- Generic function definitions: `دالة دالة_عام<ت>(x: ت) -> ت`
- Generic trait definitions: `سمة قابل_للطباعة<ت>`

#### Disallowed TypeVar Locations

- Struct instances: `صندوق<عدد>` must have concrete types, not TypeVars
- MIR locals: All locals must have concrete types
- MIR function signatures: All parameters and returns must have concrete types
- LLVM IR types: All types must be concrete

#### Validation

The compiler must validate that no TypeVar reaches LLVM IR generation. If a TypeVar is found, it must:
1. Emit an ERROR (not warning)
2. Identify the source of the TypeVar
3. Provide context about where it should have been resolved

#### Audit

TypeVar Flow Audit must count and log TypeVars at each stage:
- Semantic Analysis: Count TypeVars in generic definitions
- Instantiation: Count TypeVars after instantiation
- MIR Construction: Count TypeVars in MIR
- LLVM IR Generation: Count TypeVars (must be 0)

## Runtime

### INV-RT-01: Runtime Function Declaration Completeness

Every runtime function registered in the Runtime ABI Registry must have a non-empty LLVM IR declaration.

### INV-RT-02: Runtime Function Signature Consistency

For every runtime function, the number of parameter types must equal the number of ownership entries.

### INV-RT-03: Runtime Arabic Name Uniqueness

No two runtime functions may share the same Arabic name.

### INV-RT-04: Runtime Sanitized Prefix Uniqueness

No two runtime functions may share the same sanitized name prefix.

### INV-RT-05: IR Declaration Coverage

Every runtime function in the registry must appear in generated LLVM IR declarations.

### INV-RT-06: Extern Signature Consistency

Extern declarations in Shahin source must match the parameter count registered in the runtime ABI.

## Ownership

### INV-OWN-01: Function Ownership Signature Coverage

Every discovered function must have a registered `FunctionOwnershipSignature`.

## Future Invariants

Additional invariants will be added as the compiler architecture evolves.
