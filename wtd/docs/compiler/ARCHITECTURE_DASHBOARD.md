# Architecture Dashboard

> **Updated with every PR.** This is the single source of truth for compiler health.
> If any indicator regresses, the PR that caused it must be identified and fixed.

---

## Current Status (2026-07-31 — v0.6.0 TAGGED: Architecture Epoch I6 → I9.1, I9.2 Phase A done, I9.3 RFC Approved)

### Core Health

| Indicator | Current | Target | Status |
|-----------|---------|--------|--------|
| Unit Tests | 889/889 | 100% | ✅ |
| Architecture CI | 33/33 | 100% | ✅ |
| Active Invariants | 17 | — | ✅ |
| Constitutional ADRs | 4 (ADR-017, ADR-018, ADR-019, ADR-021) | — | ✅ |
| Release Tag | v0.6.0 | — | ✅ |

### Type Identity Migration (INV-16)

| Indicator | Current | Target | Status |
|-----------|---------|--------|--------|
| Legacy Backend Counter | 0 | 0 | ✅ (TypeContext deleted) |
| Type Creation Sites (AstToMir) | 0 | 0 | ✅ |
| Type Lookup Sites (AstToMir) | 0 | 0 | ✅ |
| Metadata Query Sites | 0 | 0 | ✅ |
| Duplicate Registries | 0 | 0 | ✅ |

### Architecture Integrity

| Indicator | Current | Target | Status |
|-----------|---------|--------|--------|
| Canonical Owners | 9/9 | 9/9 | ✅ |
| SemanticArena as SSOT | Yes | Yes | ✅ |
| Single TypeId Space | Yes | 1 space | ✅ |
| Single InternPool Owner | Yes (SemanticArena) | Yes | ✅ |
| No Type Reconstruction | Partial | Yes | 🟡 |
| Self-Hosting Progress | 0% | 100% | ⬜ |

### Identity Authority Coverage

> TypeContext DELETED. All type creation authority is SemanticArena.

| Category | SA Authority | Coverage | Phase |
|----------|-------------|----------|-------|
| Primitive Types | 9 | 100% | ✅ E3.2-A |
| Struct Types | ~22 | 100% | ✅ E3.2-B |
| Enum Types | ~3 | 100% | ✅ E3.2-C |
| Reference Types | ~6 | 100% | ✅ E3.2-D |
| Array Types | ~2 | 100% | ✅ E3.2-D |
| Pointer Types | ~3 | 100% | ✅ E3.2-D |
| Dynamic Types | ~10 | 100% | ✅ E3.2-E |
| **Total** | **~55** | **100%** | |

### Shadow Dependency (TypeContext Dependency)

> TypeContext has been FULLY DELETED. No component depends on it.

| Component | Uses Shadow | Phase Removed |
|-----------|-------------|---------------|
| AstToMir | ❌ | ✅ E4 (deleted) |
| ArenaToMir | ❌ | ✅ F1 |
| NLL | ❌ | ✅ E3.3 |
| Borrow Checker | ❌ | ✅ E3.3 |
| Drop Elaboration | ❌ | ✅ E3.3 |
| LLVM codegen | ❌ | ✅ F3 |
| MIR Optimizer | ❌ | ✅ (pass-through) |
| SSA Transform | ❌ | ✅ (pass-through) |

**TypeContext deleted in Phase F.**

### Migration Metrics

> TypeContext fully eliminated. InternPool owned by SemanticArena. Zero dual-passing.

| Metric | Current | Target | Status |
|--------|---------|--------|--------|
| Identity Authority Coverage | 100% | 100% | ✅ |
| Shadow Dependencies | 0 | 0 | ✅ |
| Composite Registration Coverage | 100% | 100% | ✅ |
| InternPool Ownership | SemanticArena | Single owner | ✅ (Phase G) |
| Dual-Passing (arena, pool) | 0 | 0 | ✅ (only convert.rs pre-SA) |

**Track 1: Authority Migration** (E3.2-A → E3.2-F)
- Move type creation from TypeContext → SemanticArena
- Remove shadow dependencies (NLL, Borrow, Drop)
- Delete TypeContext

**Track 2: Composite Registration** (E3.2-B → E3.2-E)
- Implement staged registration with barriers
- Support circular references via two-pass registration
- Ensure all composite types reach `Ready` state

### Identity Completeness

> Coverage of each identity type through the canonical lifecycle (INV-17).

| Identity Type | Registered | In SA | Lifecycle Complete | Coverage |
|---------------|-----------|-------|-------------------|----------|
| TypeId | 9 (primitives) | 9 | ✅ Ready | 100% |
| StructId | ~22 | ~22 | ✅ Ready | 100% |
| EnumId | ~3 | ~3 | ✅ Ready | 100% |
| FunctionId | ~5 | ~5 | ✅ Ready | 100% |
| TraitId | 0 | 0 | — (future) | — |
| GenericId | 0 | 0 | — (future) | — |
| LifetimeId | 0 | 0 | — (future) | — |

### Identity Integrity

> Runtime health indicators for the identity system.

| Indicator | Current | Target | Status |
|-----------|---------|--------|--------|
| Duplicate Identities | 0 | 0 | ✅ |
| Reconstructed Identities | 0 | 0 | ✅ |
| Shadow Registrations | 0 | 0 | ✅ |
| Illegal Reads (before state) | 0 | 0 | ✅ |
| Illegal Transitions | 0 | 0 | ✅ |

### Code Quality

| Indicator | Current | Target | Status |
|-----------|---------|--------|--------|
| Build Warnings | 0 | 0 | ✅ |
| Dead Code (annotated) | 0 | 0 | ✅ |
| Unsafe Code | 2 (raw pointers for NLL) | 0 | 🟡 |

---

## Milestone Tracker

### Phase E — TypeContext Elimination

```
E0 ✅  E1 ✅  E2 ✅  E3.0 ✅  E3.1 ✅  E3.2-A ✅  E3.2-B ✅  E3.2-C ✅  E3.2-D ✅  E3.2-E ✅  E3.2-F ✅  E3.3 ✅  E3.4 ✅  E4 ✅
```

### Phase F — Final TypeContext Deletion

```
F1 ✅  F2 ✅  F3 ✅  F4 ✅
```

### Phase G — ADR-019 InternPool Ownership

```
G1 ✅  G2 ✅  G3 ✅  G4 ✅  G5 ✅  G6 ✅
```

| Sub-Phase | Goal | Creation Sites | Cumulative | Status |
|-----------|------|---------------|------------|--------|
| E3.2-A | Primitive Authority | 9 | 55 → 46 | ✅ |
| E3.2-B | Canonical Composite Registration | ~22 | 46 → 24 | ✅ |
| E3.2-C | Enum Registration | ~3 | 24 → 21 | ✅ |
| E3.2-D | Ref/Pointer/Array | ~11 | 21 → 10 | ✅ |
| E3.2-E | Dynamic Types | ~10 | 10 → 0 | ✅ |
| E3.2-F | Delete backend | 0 | 0 | ✅ (Phase F: type_context.rs deleted) |

### Broader Phases

| Phase | Status |
|-------|--------|
| Phase 0: Language Design | ✅ Complete |
| Phase 1: Compiler Functional | ✅ Complete |
| Phase 2: Compiler Stabilization | ✅ ~95% |
| Phase 3: Compiler Constitution | ✅ Complete (ADR-017/018/019, 16 invariants) |
| Phase 4: Self-Hosting | ⬜ Not Started |
| Phase 5: Industrial Compiler | ⬜ Not Started |

### I-Series (ADR-020 numbering)

```
I6 ✅  I6.5 ✅  I7 ✅  I8 ✅  →  I9 Specialization (in progress)
```

| Milestone | Focus | Status |
|-----------|-------|--------|
| I6 | Traits | ✅ Closed |
| I6.5 | Hardening (ProgressGuard, Monomorphization Audit, Diagnostics) | ✅ Closed |
| I7 | Const Generics — `Array<T, N>` | ✅ Closed |
| I8 | Generic Functions & Full Monomorphization | ✅ Closed (876 tests) |
| I9 | Specialization — Default Impl Override | 🚧 In Progress (I9.3 — RFC Approved: generic impls D1–D8, ADR-009 Amendment 01) |
| I10 | Dynamic Dispatch — trait objects, vtables | 📋 Planned (v0.8.0) |

---

## How to Update This Dashboard

1. **Before starting work:** Note current numbers
2. **After each PR:** Update relevant indicators
3. **If any indicator regresses:** Block the PR until fixed
4. **At milestone boundaries:** Update milestone tracker

### Update Format

```
Date: YYYY-MM-DD
PR: #XXX
Indicator changed: old → new
Reason: [brief description]
```

---

## Historical Snapshots

| Date | Unit Tests | Arch CI | Legacy Counter | Notes |
|------|-----------|---------|---------------|-------|
| 2026-07-31 | 889/889 | 33/33 | 0 | I9.2 Phase A — Candidate pipeline (CandidateProvider/Rank/select_winner/Ambiguous). ADR-022 scope. I9.3 = Generic Impl Support (needs grammar). |
| 2026-07-31 | 889/889 | 33/33 | 0 | I9.3 RFC approved (D1–D8 + I-047 Pure Selection). ADR-009 Amendment 01 + Grammar 1.0 updated (impl_trait `<>`, bounds `+`, `[]`). Stage 3 (implementation) next. |
| 2026-07-31 | 876/881 | 33/33 | 0 | I8 closed — Generic Functions & Full Monomorphization. CompilerStats + performance baseline. |
| 2026-07-31 | 880/885 | 33/33 | 0 | I9.1 — Specialization dispatch verified (concrete impl wins over default per-method). Parser fix: impls on primitive types (`تطبيق … لـ عدد`). |
| 2026-07-25 | 713/713 | 33/33 | 0 | Phase G — InternPool OWNED by SemanticArena. Zero dual-passing. Only convert.rs retains pool param. |
| 2026-07-25 | 713/713 | 33/33 | 0 | Phase F — TypeContext DELETED. arena_to_mir SA. 5 legacy unit tests removed. |
| 2026-07-25 | 718/718 | 33/33 | 87 | E4 — TypeContext DELETED from AstToMir. All facade SA-only. |
| 2026-07-25 | 718/718 | 33/33 | 87 | E3.4 — All TC reads/writes migrated to SA facade. type_context() and types() accessors removed. |
| 2026-07-25 | 718/718 | 33/33 | 87 | E3.3 — Shadow dependencies eliminated (NLL, Borrow, Drop all SA+Pool) |
| 2026-07-25 | 718/718 | 33/33 | 87 | E3.2-A — Primitives authority=SA, shadow=TC |
| 2026-07-25 | 718/718 | 33/33 | 87 | E3.1 — INV-16 + ADR-018 written |
| 2026-07-24 | 718/718 | 33/33 | 87 | E2.3 complete — facade replacement done |
| 2026-07-24 | 718/718 | 33/33 | ~104 | E1 complete — primitives reduced |
