# Architecture Glossary

> **Official terminology for the Shahin compiler architecture.**
> Every term here has exactly one meaning. If a term is used in code review, ADR, or invariant, this is the definition.

---

## Core Concepts

| Term | Definition |
|------|------------|
| **Identity** | A compiler-wide stable reference representing one logical entity. Created once, never reconstructed. |
| **Producer** | The single stage/entity allowed to create a new identity for the first time. |
| **Owner** | The single stage/entity that owns canonical storage for a set of identities. Provides the query API. |
| **Registration** | The act of moving a pending entity into canonical storage, producing an identity. |
| **SSOT** | Single Source of Truth — the one canonical storage that holds the authoritative copy of data. |
| **Canonical Knowledge** | The single authoritative representation of a fact. All other representations are caches or derivatives. |

## Operations

| Term | Definition |
|------|------------|
| **Query API** | A read-only interface to the Owner. Consumers use this to observe identities. Does not mutate state. |
| **Intern** | Register an entity in a storage and return its identity. Deduplicates: same entity → same identity. |
| **Lookup** | Query by identity → get the stored entity. |
| **Find** | Query by content → get the identity. Inverse of lookup. |
| **Iterate** | Enumerate all stored entities. Read-only. |
| **Append-Only** | Storage only grows. No removal, no renumbering, no reordering. |

## Anti-Patterns (Forbidden)

| Term | Definition |
|------|------------|
| **Reconstruction** | Creating a new identity from an existing one (e.g., `TypeId(old_id.0)`). Violates Single Producer. |
| **Duplicate Storage** | Two separate stores holding the same data independently (e.g., TypeContext + SemanticArena for primitives). Violates Single Owner. |
| **Renumbering** | Changing the index of an existing identity. Violates Identity Immutability. |
| **Raw Access** | Direct pointer access (`*const`, `transmute`) bypassing the query API. Violates Query Only. |
| **Identity Mismatch** | Two different entities mapped to the same identity index in different stores. Consequence of Duplicate Storage. |

## Compiler Stages

| Term | Definition |
|------|------------|
| **Semantic Analysis** | Phase that resolves types, scopes, and meaning from AST. Populates SemanticArena. |
| **Lowering** | Phase that converts high-level AST to lower-level MIR. Two paths: AstToMir (legacy) and ArenaToMir (canonical). |
| **Translation Layer** | Any phase that converts between representations (AstToMir, MirToIr). May cache but may NOT own knowledge. |
| **Codegen** | Final phase converting MIR to target code (LLVM IR via mir_to_ir.rs). |

## Data Structures

| Term | Definition |
|------|------------|
| **SemanticArena** | The canonical type storage. Producer and Owner of all CompilerTypeIds. |
| **TypeContext** | Legacy type storage. Being eliminated in Phase E. Only used as fallback during transition. |
| **InternPool** | String interning pool. Canonical storage for all strings. Producer and Owner of SymbolIds. |
| **AstArena** | AST node storage. Producer and Owner of NodeIds. |
| **MirFunction** | MIR function representation. Contains locals (with TypeIds) and basic blocks. |

## Quality Gates

| Term | Definition |
|------|------------|
| **Architecture CI** | Automated tests that verify architectural invariants. Run on every PR. |
| **Invariant** | A formal property that must hold at all times. Enforced by Architecture CI. |
| **ADR** | Architecture Decision Record. A document capturing a significant architectural decision. |
| **Constitutional ADR** | An ADR that establishes a general principle applicable to all future decisions (e.g., ADR-018). |
| **Identity Review Checklist** | Mandatory checklist in ADR-018 Section 9.5. Required for every PR that adds a new identity type. |
| **Legacy Backend Counter** | Count of remaining TypeContext entry points. Target: 0. |
| **Identity Authority Coverage** | Percentage of type creation authority transferred to SemanticArena per category. |

## Invariant Naming Convention

| Prefix | Domain |
|--------|--------|
| `INV-P*` | Parser |
| `INV-S*` | Semantic Analysis |
| `INV-M*` | MIR |
| `INV-L*` | LLVM / Codegen |
| `INV-0*` | SemanticArena |
| `INV-1*` | Type Identity |
| `INV-TM*` | Typed MIR |
| `INV-X*` | Cross-cutting (determinism, etc.) |
