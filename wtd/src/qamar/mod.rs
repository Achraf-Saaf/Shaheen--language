//! Qamar (قمر) - Compilation utilities
//!
//! This module provides utilities for compiling Shahin programs.

pub mod compile;
pub mod ffi_safe; // Safe FFI helpers
pub mod ir_generator; // Text-based IR generation (fallback)
pub mod memory;
pub mod safety;
pub mod utils;

pub use safety::EscapeAnalyzer;
pub use utils::NameSanitizer;

pub use compile::compile_to_exe;
pub use compile::compile_to_exe_with_links;
pub use compile::run_exe;

// Re-export text-based IR generator
pub use ir_generator::{
    BinOp, CastOp, CmpOp, IrBasicBlock, IrFunction, IrGenerator, IrInstruction, IrType, IrValue,
};
