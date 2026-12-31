//! Compiler-wide canonical TypeId.
//!
//! A1.0: Initially aliases `mir::TypeId`.
//! A1.1: Alias switched to `semantic_arena::TypeId` (single ownership).
//! A1.2: `mir::TypeId` made `pub(crate)` — hidden from public API.
//!
//! All inter-module APIs must use `CompilerTypeId` instead of
//! the underlying concrete `TypeId` from any specific layer.

pub type CompilerTypeId = crate::semantic_arena::TypeId;

/// E0.2.4: Construct a CompilerTypeId from a raw index.
/// Use this instead of `crate::semantic_arena::TypeId(n)` — the raw path
/// is forbidden outside `type_id.rs`, `semantic_arena.rs`, and `mir.rs`
/// by INV-14.
pub fn make_compiler_type_id(raw: usize) -> CompilerTypeId {
    crate::semantic_arena::TypeId(raw)
}
