//! Compiler-wide canonical TypeId.
//!
//! A1.0: Initially aliases `mir::TypeId`.
//! A1.1: Alias switched to `semantic_arena::TypeId` (single ownership).
//! A1.2: `mir::TypeId` made `pub(crate)` — hidden from public API.
//!
//! All inter-module APIs must use `CompilerTypeId` instead of
//! the underlying concrete `TypeId` from any specific layer.

pub type CompilerTypeId = crate::semantic_arena::TypeId;
