//! Built-in Types, Traits, and Functions
//!
//! Legacy-facing facade for the shared builtin registry
//! (`crate::builtin_registry`). All builtin data lives in exactly ONE place;
//! this module only re-exports it so existing legacy call sites stay unchanged.
//!
//! Single source of truth for all compiler builtins:
//! - Standard traits (Debug, Clone, Copy, Print, Drop)
//! - Builtin function ownership signatures
//! - Builtin function return type resolution

pub use crate::builtin_registry::{
    StdTraitMeta, StdTraitMethodMeta, builtin_ownership_signatures,
    builtin_return_type_name, std_trait_metadata,
};
