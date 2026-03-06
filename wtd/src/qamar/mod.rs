//! Qamar (قمر) - Direct LLVM-C Wrapper
//! A robust, version-independent LLVM wrapper using FFI
//! 
//! This module provides direct bindings to LLVM-C API without
//! depending on inkwell or other wrappers that have version issues.

pub mod ffi;
pub mod ir;       // Unified IR layer
pub mod ir_generator; // Text-based IR generation (fallback)
pub mod codegen;  // Code generation from AST
pub mod safety;
pub mod memory;
pub mod context;
pub mod types;
pub mod module;
pub mod builder;
pub mod value;
pub mod function;
pub mod compile;
pub mod utils;

pub use safety::EscapeAnalyzer;
pub use utils::NameSanitizer;

// Re-export from ir for convenience
pub use ir::*;

// Also re-export individual components
pub use context::QamarContext;
pub use types::QamarType;
pub use module::QamarModule;
pub use builder::QamarBuilder;
pub use value::QamarValue;
pub use function::QamarFunction;
pub use compile::compile_to_exe;
pub use compile::run_exe;
pub use compile::compile_ir_to_exe;

// Re-export text-based IR generator
pub use ir_generator::{
    IrGenerator,
    IrType,
    IrValue,
    IrInstruction,
    IrBasicBlock,
    IrFunction,
    BinOp,
    CmpOp,
    CastOp,
};

// Re-export code generator
pub use codegen::CodeGenerator;
pub use codegen::generate_ir_from_program;
