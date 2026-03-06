//! FFI Module - Organized LLVM-C bindings
//! 
//! This module organizes the LLVM-C API bindings into separate files
//! for better maintainability and clarity.
//!
//! Note: Currently using core.rs which contains all the main FFI bindings.
#![allow(non_upper_case_globals)]


pub mod core;

// Re-export everything from core
pub use core::*;

// Type kinds (must be in sync with ffi/types.rs)
pub const LLVMVoidTypeKind: c_uint = 0;
pub const LLVMHalfTypeKind: c_uint = 1;
pub const LLVMFloatTypeKind: c_uint = 2;
pub const LLVMDoubleTypeKind: c_uint = 3;
pub const LLVMX86_FP80TypeKind: c_uint = 4;
pub const LLVMFP128TypeKind: c_uint = 5;
pub const LLVMPPC_FP128TypeKind: c_uint = 6;
pub const LLVMLabelTypeKind: c_uint = 7;
pub const LLVMIntegerTypeKind: c_uint = 8;
pub const LLVMFunctionTypeKind: c_uint = 9;
pub const LLVMStructTypeKind: c_uint = 10;
pub const LLVMArrayTypeKind: c_uint = 11;
pub const LLVMPointerTypeKind: c_uint = 12;
pub const LLVMVectorTypeKind: c_uint = 13;
pub const LLVMMetadataTypeKind: c_uint = 14;
pub const LLVMX86_MMXTypeKind: c_uint = 15;
pub const LLVMTokenTypeKind: c_uint = 16;
pub const LLVMScalableVectorTypeKind: c_uint = 17;
pub const LLVMPPC_VectorTypeKind: c_uint = 18;
pub const LLVMX86_512VectorTypeKind: c_uint = 19;
pub const LLVMARM_GridVectorTypeKind: c_uint = 20;
pub const LLVMbfloatTypeKind: c_uint = 21;
pub const LLVMTypeKindCount: c_uint = 22;

// Integer comparison predicates
pub const LLVMIntEQ: i32 = 0;
pub const LLVMIntNE: i32 = 1;
pub const LLVMIntUGT: i32 = 2;
pub const LLVMIntUGE: i32 = 3;
pub const LLVMIntULT: i32 = 4;
pub const LLVMIntULE: i32 = 5;
pub const LLVMIntSGT: i32 = 6;
pub const LLVMIntSGE: i32 = 7;
pub const LLVMIntSLT: i32 = 8;
pub const LLVMIntSLE: i32 = 9;

// Real comparison predicates
pub const LLVMRealOEQ: i32 = 0;
pub const LLVMRealONE: i32 = 1;
pub const LLVMRealOGT: i32 = 2;
pub const LLVMRealOGE: i32 = 3;
pub const LLVMRealOLT: i32 = 4;
pub const LLVMRealOLE: i32 = 5;
pub const LLVMRealORD: i32 = 6;
pub const LLVMRealUNO: i32 = 7;
pub const LLVMRealUEQ: i32 = 8;
pub const LLVMRealUNE: i32 = 9;

// Need c_uint for type kinds - re-export for use in other modules
pub use std::os::raw::c_uint;
