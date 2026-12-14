# I6.5c — Unified Trait Diagnostics

> **Phase**: I6.5 Compiler Hardening Sprint  
> **Status**: ✅ Complete  
> **Goal**: Every trait error has one source of diagnostic construction, same Diagnostic ID in both pipelines

## Architecture

```
              trait_diagnostics.rs

        TraitDiagnosticId  (stable repr(u8) discriminants)
        TraitDiagnostic    (pure data — trait_name, type_name, method_name, note)
        TraitDiagnostic::message() → Arabic String
        TraitDiagnostic::code() → ErrorCode
        From<CoherenceError> for TraitDiagnostic
              |
        +-----+------+
        |            |
   semantic.rs  semantic_arena.rs
   (legacy)     (arena)
        |            |
        +-----+------+
              |
         Diagnostic
         { message, code, node }
```

## What changed

| Item | Before | After |
|------|--------|-------|
| **`CoherenceError` formatting** | Duplicated `match` in `semantic.rs:2950` and `semantic_arena.rs:2214` | `TraitDiagnostic::from(err).message()` — single source |
| **Arena `Diagnostic`** | `{ message, node }` only | `{ message, node, code: Option<ErrorCode> }` |
| **`patch_trait_bound_calls`** | 3 `continue` — silent skip | 3 `errors.push(TraitDiagnostic::unresolved_trait_call(...))` |
| **Error codes** | `SemanticErrorType` catchall (`TypeMismatch` → E20003) | 11 dedicated `TraitDiagnosticId` variants with unique `ErrorCode`s in Type category |

## TraitDiagnosticId — stable enum

These discriminants MUST NOT be reordered. Only append.

| Discriminant | Variant | ErrorCode |
|-------------|---------|-----------|
| 0 | `TraitNotImplemented` | `E61001` |
| 1 | `MissingTraitBound` | `E61002` |
| 2 | `MissingTraitMethod` | `E61003` |
| 3 | `SuperTraitNotImplemented` | `E61004` |
| 4 | `DuplicateImpl` | `E61005` |
| 5 | `OverlappingImpl` | `E61006` |
| 6 | `AssociatedTypeMissing` | `E61007` |
| 7 | `AssociatedTypeMismatch` | `E61008` |
| 8 | `MethodResolutionFailed` | `E61009` |
| 9 | `UnresolvedTraitCall` | `E61010` |
| 10 | `CoherenceViolation` | `E61011` |

## I6.5c sub-phases

| Phase | Deliverable | Status |
|-------|-------------|--------|
| **I6.5c.1** | Diagnostic Inventory — `i6-5c-inventory.md` (16 categories, 11 distinct) | ✅ |
| **I6.5c.2** | `trait_diagnostics.rs` — `TraitDiagnosticId`, `TraitDiagnostic`, 11 constructors, `From<CoherenceError>` | ✅ |
| **I6.5c.3** | Wiring — arena `Diagnostic.code`, `emit_trait_diagnostic`, coherence → `From<CoherenceError>`, `patch_trait_bound_calls` emits errors | ✅ |
| **I6.5c.4** | Tests + documentation — E2E tests for arena diagnostic codes, `UnresolvedTraitCall` emission | ✅ |

## Remaining work (future phases, not I6.5)

1. Wire the remaining 9 `TraitDiagnosticId` variants into `semantic.rs` error sites (currently all use `add_error` with catchall `SemanticErrorType`)
2. Add missing arena-side trait diagnostics (categories 1, 2, 6–14 from the inventory)
3. Remove `CoherenceError` enum entirely and use `TraitDiagnostic` directly in `check_trait_coherence`
4. Add `Display` impl for `TraitDiagnostic` or serialize to JSON for LSP
