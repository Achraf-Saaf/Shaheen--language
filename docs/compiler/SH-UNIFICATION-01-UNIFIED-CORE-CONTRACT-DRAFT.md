# SH-UNIFICATION-01 — Unified Compiler Core Contract
## Architecture draft — pending completion of inventory and capability audit

**Status:** DRAFT — NOT APPROVED FOR CUTOVER  
**Authority:** Project Architecture Lead  
**Current observed baseline:** `milestone/i9.3` @ `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b`

## 1. Objective

Shahin shall expose one authoritative compiler pipeline. CLI, Library, LSP and IDE may have different adapters and response formats, but they must not independently decide language semantics, generic substitution, MIR semantics, ownership or Drop behavior.

The target is not “keep both pipelines and compare them forever”. The target is one production authority. Legacy may remain temporarily as a test oracle during migration, then be removed or reduced to test-only compatibility fixtures.

## 2. Non-negotiable invariants

1. One semantic authority decides name resolution, type checking, type inference, generic instantiation and trait obligations.
2. One canonical typed representation and type database are shared by all compiler consumers.
3. One MIR producer defines program execution semantics.
4. One ownership fact model defines Move, Copy, Borrow, region and initialization facts.
5. One ordered MIR safety pipeline performs validation, NLL/region/borrow checking, Drop elaboration, schedule commitment and the final ownership gate.
6. One diagnostic model carries stable codes and exact source spans.
7. CLI, Library, LSP and IDE are adapters; none may implement an alternate language-semantic authority.
8. `--force` may continue selected diagnostic workflows but may never authorize invalid typing, invalid ownership, incomplete MIR or a failed mandatory safety gate to reach executable generation.
9. All compiler clients use the same language version, configuration and semantic contracts.
10. Any temporary shadow comparison is observational only; its output cannot silently override or supplement the authoritative result.

## 3. Candidate target shape

```text
SourceInput
  └─ Parser
      └─ Normalized AST
          └─ Canonical AST/Arena lowering
              └─ Unified Semantic Core
                  ├─ Name/Symbol resolution
                  ├─ Type inference and type database
                  ├─ Generic instantiation
                  ├─ Trait/constraint solving
                  └─ Structured diagnostics
                      └─ Canonical typed program
                          └─ Single MIR lowering
                              └─ Canonical ownership facts
                                  └─ MIR validation
                                      └─ NLL + region + borrow checks
                                          └─ Drop elaboration
                                              └─ Drop schedule commit
                                                  └─ OwnershipForward gate
                                                      └─ MIR optimization/verification
                                                          └─ IR/LLVM/backend
```

The exact position of optimization and verification must preserve the current Drop record provenance and gate invariants. The ordering above is a target contract, not authorization to reorder current passes without dedicated evidence.

## 4. Semantic authority decision

**Provisional recommendation:** evaluate `SemanticArena` as the primary candidate because it already has a native Arena AST analysis entry and a dedicated Arena MIR lowering path.

**Not yet ratified:** Arena must not become default solely because it is newer or because it has direct unit tests. Before ratification, the capability audit must prove or identify gaps in:
- declarations, scopes, imports and prelude;
- all expression and statement forms;
- type inference and return inference;
- generics, specialization and monomorphization;
- traits, bounds, coherence and associated types;
- Option/Result aliases and canonicalization;
- closures, methods, patterns and control flow;
- diagnostics and exact source spans;
- ownership signatures, Move/Copy and borrow provenance;
- backend type identity and runtime behavior.

Every required Legacy capability must either be implemented in the selected core with a regression contract or be explicitly declared unsupported by the language specification. Silent fallback to Legacy is forbidden after cutover.

## 5. Required compiler interfaces

The implementation should converge on a small set of explicit interfaces. Names are illustrative and must be adapted to the repository's existing ownership/lifetime design.

### 5.1 Compilation request

A request contains source identity, source text, compiler options and target configuration. It must not contain a caller-selected semantic engine.

### 5.2 Compilation artifact

The successful artifact should retain:
- normalized source/AST identity;
- canonical semantic database and typed node facts;
- generic instantiation records;
- canonical MIR;
- Move/Borrow/initialization facts with provenance;
- Drop schedule and committed records;
- structured diagnostics and source maps;
- backend-ready module.

Artifacts must not expose mutable parallel semantic maps that can drift from the authority.

### 5.3 Client adapters

- CLI adapter: read files/options, invoke core, render diagnostics, call backend.
- Library adapter: invoke core and return structured results.
- LSP adapter: invoke the same core in analysis mode; support incomplete documents through parser recovery and partial semantic results, not a second semantic implementation.
- IDE adapter: consume LSP/compiler APIs and map stable spans to editor coordinates.

Incremental LSP analysis may use caches and query invalidation, but cached facts must belong to the same semantic engine and obey the same invalidation contract.

## 6. Ownership and Drop contract

The unified pipeline must establish a single provenance chain:

`Typed node/type identity → Move/Borrow fact → MIR place/location → NLL/region result → Drop site → committed DropId → final gate obligation`.

Required invariants:
- every Move/Copy classification references the canonical type properties;
- every borrow fact has a source origin and a MIR anchor or an explicit non-MIR classification;
- NLL validates the MIR actually shipped to the backend;
- Drop elaboration is deterministic and idempotence-tested;
- each active destruction site has exactly one committed record;
- retired sites are explicit and auditable;
- the final gate runs on post-transform MIR, after all transformations that can change destruction sites;
- unavailable or unresolved mandatory safety evidence fails closed.

Whether the AST-level `OwnershipPass` remains as a precheck must be decided by proving its unique obligations. It must not compete with the canonical MIR ownership pipeline.

## 7. Diagnostic contract

Each diagnostic has:
- stable machine-readable code;
- severity and category;
- source file identity;
- exact byte span (converted to UTF-16 only at the LSP boundary);
- structured arguments where possible;
- human-readable Arabic message.

No consumer may deduplicate diagnostics by fuzzy/normalized message as a correctness mechanism. Deduplication must use stable diagnostic identity (code + source span + semantic origin) or be unnecessary because one authority emits the result.

## 8. Parity and migration gates

### G1 — Inventory complete
All entry points, production callers, test-only callers, semantic engines, MIR producers, ownership stages and backend routes are mapped.

### G2 — Capability matrix
Every language capability is classified as implemented, missing, intentionally unsupported or unverified in each candidate.

**Measured 2026-11-04** (`SH-UNIFICATION-01-CAPABILITY-MATRIX.md`): 146-program
corpus, 0 accept/reject splits, 10 files rejected by both engines with different
error counts; static surface counted with the expressibility correction (4 of the
11 `Pattern` kinds cannot be produced by the parser, so they are unimplemented
language surface rather than Arena gaps).

### G3 — Behavioral parity corpus
Same sources run through old and candidate routes. Compare:
- accept/reject;
- diagnostic code/category/span;
- resolved symbol identity;
- inferred and normalized types;
- generic substitutions and specialization identities;
- trait obligations and selected implementations;
- MIR CFG, places, operands, calls and terminators;
- Move/Copy/Borrow facts and their provenance;
- NLL/region results;
- Drop sites, order, IDs and retirements;
- normalized LLVM IR and runtime behavior.

Any unexplained difference blocks cutover.

### G4 — Single-core API
A central pipeline API exists and all new compiler work uses it. Existing clients can be adapted without semantic duplication.

### G5 — Production caller migration
CLI, Library, LSP and IDE adapters use the same core. Legacy execution is no longer reachable from production entry points.

### G6 — Legacy retirement
Legacy semantic analysis and legacy MIR lowering are test-only or removed. No runtime flag can select them.

### G7 — Certification
Full test suites, negative tests, release builds, backend runtime tests and ownership/security adversarial suites pass on the final unified route.

## 9. Migration rules

1. No big-bang rewrite.
2. No deletion before caller inventory and capability parity.
3. Port correct behavior, not accidental legacy behavior.
4. Migrate one responsibility at a time with tests before and after.
5. Do not leave a production fallback that silently chooses the other engine.
6. Keep a temporary test oracle only while the parity harness needs it.
7. After cutover, `--arena` must be removed or retained only as a deprecated alias that invokes the same core; it must not select a second compiler.
8. Update documentation and help text so there is one compiler, not “old/new” modes.

## 10. Explicit exclusions

This project does not redesign Shahin syntax, add new language features, rewrite the LLVM backend, redesign the IDE UI, or claim ownership/security production readiness by virtue of unification.

## 11. Current blockers before ratification

**Measured status (2026-11-04):** see `SH-UNIFICATION-01-CAPABILITY-MATRIX.md` for
the numbers behind every line below. Gate G2 is met with evidence; G3 is not met
and is now known to be unmeasured rather than assumed good.

- ~~Measure Arena capability gaps against Legacy.~~ **Done for verdict parity**:
  146-program corpus, 0 accept/reject splits after AO-ARENA-IMPORT-NOTFOUND-01;
  the 10 residual files are rejected by both engines with different error counts.
- ~~Complete all production callers of both MIR lowerers.~~ Inventory is written;
  **new blocker found while measuring**: verdict agreement does not imply code
  agreement. `اختر` was mis-lowered by the Arena route (AO-ARENA-SWITCH-SILENT-DROP-01)
  and the parser deleted the statement after a switch on *both* routes
  (AO-SWITCH-TAIL-STATEMENT-01). Both are closed with runtime witnesses; nothing
  equivalent yet checks *output* parity across the corpus.
- **Open:** cross-file import authority is only half unified. Path resolution now
  has one implementation shared by both routes (`src/import_paths.rs`); importing
  the public symbols a file declares is still implemented only in the legacy
  analyzer, so the Arena core cannot compile the corpus's real multi-file programs.
- **Open:** AO-ARENA-IFLET-SILENT-DROP-01 — `IfLet` arms are still discarded by
  `ArenaToMir`; arming them changes acceptance and needs its own evidence.
- **Open:** one diagnostic model. The two engines still emit different languages
  and different error sets for the same rejected program; no shared stable code +
  exact span model exists yet.
- Complete ownership gate/NLL/Drop route inventory for every entry point.
- Complete IDE runtime/IPC connection audit with Team 1 (tasks #71–#74); the LSP
  still runs the Arena `OwnershipPass` independently of the full MIR ownership route.
- Upgrade the existing comparison harness: it currently compares summary-level MIR
  and semantic counts rather than the complete observable contracts listed above.
  It also returns "no Arena errors" for any file that fails to parse, because
  `certification::run_arena_pipeline` skips analysis when `parser_errors` is
  non-empty — measured, and it is an instrument artifact, not an Arena result.
- Confirm all currently modified shared files' ownership before any implementation
  edits.

## 12. Approval rule

This document remains a draft until the architecture inventory and capability
matrix are complete and reviewed. No default-path switch, deletion, or production
cutover is authorized by this draft.

**Decision recorded 2026-11-04:** the Arena core is **not ratified** as the unified
semantic core. It is still the primary candidate, and it is now the route that
agrees with the shipping pipeline on every program in the corpus, but agreement at
`valid=true` was proven to say nothing about emitted code, and the import,
diagnostic, and IDE authority gaps above are unresolved. `--arena` stays opt-in.
