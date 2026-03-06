//! IR Layer - High-level LLVM IR wrappers
//! 
//! This module provides the unified high-level API for building LLVM IR.
//! It re-exports and consolidates the core IR components from the individual modules.
//! 
//! # Usage
//! 
//! ```ignore
//! use qamar::ir::*;
//! 
//! // Create context and module
//! let context = QamarContext::new();
//! let mut module = context.create_module("my_module");
//! 
//! // Build IR
//! let i32_type = context.i32_type();
//! let function_type = context.function_type(i32_type, &[]);
//! let function = module.add_function("main", function_type);
//! ```

// Re-export all high-level IR components
pub use super::context::QamarContext;
pub use super::types::QamarType;
pub use super::module::QamarModule;
pub use super::builder::QamarBuilder;
pub use super::value::QamarValue;
pub use super::function::QamarFunction;

// Re-export commonly used FFI items
pub use super::ffi::core::*;
pub use super::ffi::LLVMIntEQ;
pub use super::ffi::LLVMIntNE;
pub use super::ffi::LLVMIntUGT;
pub use super::ffi::LLVMIntUGE;
pub use super::ffi::LLVMIntULT;
pub use super::ffi::LLVMIntULE;
pub use super::ffi::LLVMIntSGT;
pub use super::ffi::LLVMIntSGE;
pub use super::ffi::LLVMIntSLT;
pub use super::ffi::LLVMIntSLE;

pub use super::ffi::LLVMRealOEQ;
pub use super::ffi::LLVMRealONE;
pub use super::ffi::LLVMRealOGT;
pub use super::ffi::LLVMRealOGE;
pub use super::ffi::LLVMRealOLT;
pub use super::ffi::LLVMRealOLE;
pub use super::ffi::LLVMRealORD;
pub use super::ffi::LLVMRealUNO;
pub use super::ffi::LLVMRealUEQ;
pub use super::ffi::LLVMRealUNE;

/// Integer comparison predicates
#[derive(Debug, Clone, Copy)]
pub enum IntPredicate {
    EQ  = 0,  // Equal
    NE  = 1,  // Not equal
    UGT = 2,  // Unsigned greater than
    UGE = 3,  // Unsigned greater or equal
    ULT = 4,  // Unsigned less than
    ULE = 5,  // Unsigned less or equal
    SGT = 6,  // Signed greater than
    SGE = 7,  // Signed greater or equal
    SLT = 8,  // Signed less than
    SLE = 9,  // Signed less or equal
}

impl From<IntPredicate> for super::ffi::c_uint {
    fn from(pred: IntPredicate) -> Self {
        pred as Self
    }
}

/// Real (floating-point) comparison predicates  
#[derive(Debug, Clone, Copy)]
pub enum RealPredicate {
    OEQ = 0, // Ordered equal
    ONE = 1, // Ordered not equal
    OGT = 2, // Ordered greater than
    OGE = 3, // Ordered greater or equal
    OLT = 4, // Ordered less than
    OLE = 5, // Ordered less or equal
    ORD = 6, // Ordered (no NaN)
    UNO = 7, // Unordered (has NaN)
    UEQ = 8, // Unordered or equal
    UNE = 9, // Unordered or not equal
}

impl From<RealPredicate> for super::ffi::c_uint {
    fn from(pred: RealPredicate) -> Self {
        pred as Self
    }
}

/// Linkage types for global values
#[derive(Debug, Clone, Copy)]
pub enum Linkage {
    External          = 0,
    AvailableExternally = 1,
    LinkOnceAny       = 2,
    LinkOnceODR       = 3,
    LinkOnceODRAutoHide = 4,
    WeakAny           = 5,
    WeakODR           = 6,
    Appending         = 7,
    Internal          = 8,
    Private           = 9,
    DllImport         = 10,
    DllExport         = 11,
    ExternalWeak      = 12,
    Ghost             = 13,
    Common            = 14,
    LinkerPrivate     = 15,
    LinkerPrivateWeak = 16,
}

impl From<Linkage> for super::ffi::c_uint {
    fn from(linkage: Linkage) -> Self {
        linkage as Self
    }
}

/// Calling conventions
#[derive(Debug, Clone, Copy)]
pub enum CallConv {
    C          = 0,
    Fast       = 8,
    Cold       = 9,
    Nvcall     = 10,
    Hipecall   = 11,
    Rust       = 12,
    AppleObjc  = 13,
    WebKitJS   = 14,
    MicrosoftX86Varargs = 15,
    X86_64SysV = 16,
    X86VectorCall = 17,
    X86Intrinsics = 18,
    Swift      = 27,
    PreserveMost = 28,
    PreserveAll = 29,
}

impl From<CallConv> for super::ffi::c_uint {
    fn from(cc: CallConv) -> Self {
        cc as Self
    }
}
