# AO-REF-FIELD-READ-EXECUTION-01

Date: 2026-11-04
Track: Ownership / Borrow / MIR / LLVM IR
Status: REFERENCE FIELD READS + GUARDED DIRECT MUTABLE FIELD STORES IMPLEMENTED; UNSUPPORTED STORES FAIL CLOSED

## Authority and invariants

This slice does not relax the ownership gate. A reference-rooted field read must not be represented as a move from the referent. The backend must address the pointee, not the stack slot that stores the reference. Missing canonical type information must not be replaced with a numeric placeholder and treated as a valid pointer.

A field store through a reference must update the original referent, never a temporary aggregate copy. Direct field stores through a canonical, safe `&mut T` are represented as a typed MIR place `[Deref, Field]`. Shared references, raw pointers, nested/indirect reference roots, and unresolved field layouts remain fail-closed with `AO-ARENA-REF-FIELD-STORE`.

## Defect found

The Arena path had three connected defects:

1. Reference type lookup could fall back to `TypeId(0)`, and prefix dereference could fall back to the numeric type.
2. Implicit field access through a reference materialized the whole pointee as a temporary aggregate. This obscured the original borrow path and caused NLL to reject a valid cloneable field read.
3. Return transfer classification could turn a cloneable field read rooted at a reference into a move from the referent.

The backend also treated a reference local's stack slot as the aggregate base address for field access.

## Changes

- Canonical reference-type lookup now returns `Option<TypeId>`; absent metadata records a lowering error rather than authorizing a guessed pointer type.
- Prefix dereference uses the semantic pointee type and rejects non-addressable operands.
- Reference-rooted field reads keep the reference operand; they no longer copy the entire aggregate into a temporary.
- The backend resolves the struct layout from `Ref<T>` / pointer-to-struct locals and computes the field address through the existing typed field-address path.
- Semantic move-fact collection does not classify a deep-duplicable field read through a reference as a move from the referent. Non-duplicable cases retain the move promise and therefore remain fail-closed.
- Direct Arena field stores rooted at a canonical safe mutable reference now use a typed `[Deref, Field]` destination, with the canonical field `TypeId` and normal consuming-transfer handling. Shared/raw pointers, nested reference roots, and unresolved field layouts remain rejected; no temporary aggregate write is treated as a successful owner mutation.

## Evidence

Executed on Windows, target `x86_64-pc-windows-gnu`, with the repository LLVM 18.1 toolchain:

- `cargo test --lib --bin shahin --test arena_loop_scope_drop --test arena_projection_move --test arena_deref_pointee_codegen --test arena_ref_field_store --target x86_64-pc-windows-gnu`
  - library: **1991 passed, 0 failed, 7 ignored**
  - CLI binary: **27 passed, 0 failed**
  - reference-field read integration (Legacy + Arena): **1 passed**
  - loop/drop integration: **12 passed**
  - projection-move integration: **10 passed**
  - mutable-reference field-store integration: **5 passed**
- The read integration executes both implicit `م.اسم` and explicit `(*م).اسم` reads and expects two independent `escape` outputs.
- The field-store integration executes direct and explicit-dereference numeric writes, executes a moved `نص` replacement and verifies the new value, and verifies rejection/no executable for shared-reference writes, overlapping mutable references, and nested reference-rooted writes in both implicit and explicit-dereference syntax.
- A regression unit test proves copy propagation does not retarget a later owner field read to a stale construction temporary after a `[Deref, Field]` write. The implementation conservatively clears block-local copy facts because the pass has no borrow-origin map.
- Direct `rustfmt --check` passed for the touched Rust files. `git diff --check` passed; unrelated repository formatting and pre-existing warnings were not mass-edited.

## Exclusions and remaining work

- Only direct field assignment through a canonical safe mutable reference is implemented. Nested/indirect reference roots, raw pointers, and unresolved projections remain deliberately rejected until their borrow-origin and aliasing semantics are represented explicitly.
- Runtime evidence covers numeric fields and cloneable `نص` fields. It does not establish behavior for non-duplicable owning fields, nested raw pointers, arbitrary pointer provenance, or every aliasing shape.
- This result is not a proof of global runtime memory safety. Existing unanchored double-free evidence and the broader ownership/security backlog remain open.

## Closure

This slice closes the canonical pointee typing and cloneable reference-field read regression on the tested Legacy and Arena paths, and adds a guarded direct-mutable-reference field-store path with runtime evidence for numeric and cloneable text fields. It does not close general reference projections, non-duplicable field ownership, or the broader ownership/security program.

Safety status remains: **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.
