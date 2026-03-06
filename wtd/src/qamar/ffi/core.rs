//! FFI Bindings to LLVM-C API
//! Direct bindings to LLVM 18.x without any wrapper crates
#![allow(non_camel_case_types)]

use std::os::raw::{c_char, c_void, c_uint, c_int};

// FastMath flags
pub type LLVMFastMathFlags = c_uint;
pub const LLVM_FAST_MATH_NONE: LLVMFastMathFlags = 0;
pub const LLVM_FAST_MATH_ALLOW_REASSOC: LLVMFastMathFlags = 1 << 0;
pub const LLVM_FAST_MATH_NO_NANS: LLVMFastMathFlags = 1 << 1;
pub const LLVM_FAST_MATH_NO_INFS: LLVMFastMathFlags = 1 << 2;
pub const LLVM_FAST_MATH_NO_SIGNED_ZEROS: LLVMFastMathFlags = 1 << 3;
pub const LLVM_FAST_MATH_ALLOW_RECIPROCAL: LLVMFastMathFlags = 1 << 4;
pub const LLVM_FAST_MATH_ALLOW_CONTRACT: LLVMFastMathFlags = 1 << 5;
pub const LLVM_FAST_MATH_APPROX_FUNC: LLVMFastMathFlags = 1 << 6;
pub const LLVM_FAST_MATH_ALL: LLVMFastMathFlags = 
    LLVM_FAST_MATH_ALLOW_REASSOC | LLVM_FAST_MATH_NO_NANS |
    LLVM_FAST_MATH_NO_INFS | LLVM_FAST_MATH_NO_SIGNED_ZEROS |
    LLVM_FAST_MATH_ALLOW_RECIPROCAL | LLVM_FAST_MATH_ALLOW_CONTRACT |
    LLVM_FAST_MATH_APPROX_FUNC;

// ============================================================
// Opaque LLVM Type Definitions
// These must match the LLVM-C API types
// ============================================================

/// Opaque type for LLVM Context
pub type LLVMContextRef = *mut LLVMContext;

/// Opaque type for LLVM Module  
pub type LLVMModuleRef = *mut LLVMModule;

/// Opaque type for LLVM Type
pub type LLVMTypeRef = *mut LLVMType;

/// Opaque type for LLVM Value
pub type LLVMValueRef = *mut LLVMValue;

/// Opaque type for LLVM Basic Block
pub type LLVMBasicBlockRef = *mut LLVMBasicBlock;

/// Opaque type for LLVM Builder
pub type LLVMBuilderRef = *mut LLVMBuilder;

/// Opaque type for LLVM Pass Manager
pub type LLVMPassManagerRef = *mut LLVMPassManager;

/// Opaque type for LLVM Pass Registry
pub type LLVMPassRegistryRef = *mut LLVMPassRegistry;

/// Opaque type for LLVM Target
pub type LLVMTargetRef = *mut LLVMTarget;

/// Opaque type for LLVM Target Machine
pub type LLVMTargetMachineRef = *mut LLVMTargetMachine;

/// Opaque type for LLVM Target Data
pub type LLVMTargetDataRef = *mut LLVMTargetData;

/// Opaque type for LLVM Target Library Info
pub type LLVMTargetLibraryInfoRef = *mut LLVMTargetLibraryInfo;

/// Opaque type for LLVM Memory Buffer
pub type LLVMMemoryBufferRef = *mut LLVMMemoryBuffer;

/// Opaque type for LLVM Execution Engine
pub type LLVMExecutionEngineRef = *mut LLVMExecutionEngine;

/// Opaque type for LLVM Generic Value
pub type LLVMGenericValueRef = *mut LLVMGenericValue;

/// Opaque type for LLVM Memory Manager (used in JIT)
pub type LLVMMemoryManagerRef = *mut LLVMMemoryManager;

/// Opaque type for LLVM Section Iterator
pub type LLVMSectionIteratorRef = *mut LLVMSectionIterator;

/// Opaque type for LLVM Use (for value references)
pub type LLVMUseRef = *mut LLVMUse;

/// Opaque type for LLVM Attribute
pub type LLVMAttributeRef = *mut LLVMAttribute;

/// Opaque type for LLVM Diagnostic Info
pub type LLVMDiagnosticInfoRef = *mut LLVMDiagnosticInfo;

/// Boolean type used by LLVM
pub type LLVMBool = c_int;

/// Byte ordering
pub type LLVMByteOrdering = c_uint;

/// Opcode for binary operations
pub type LLVMOpcode = c_uint;

/// Type for comparison predicates
pub type LLVMIntPredicate = c_uint;
pub type LLVMRealPredicate = c_uint;

/// Linkage types
pub type LLVMLinkage = c_uint;

/// Visibility styles
pub type LLVMVisibility = c_uint;

/// DLL storage classes
pub type LLVMDLLStorageClass = c_uint;

/// Calling conventions
pub type LLVMCallConv = c_uint;

/// Attribute indices
pub type LLVMAttributeIndex = c_uint;

/// Thread local modes
pub type LLVMThreadLocalMode = c_uint;

/// Atomic ordering
pub type LLVMAtomicOrdering = c_uint;

/// Atomic read-write-read modify operations
pub type LLVMAtomicRMWBinOp = c_uint;

/// Code gen optimization levels
pub type LLVMCodeGenOptLevel = c_uint;

/// Code models
pub type LLVMCodeModel = c_uint;

/// Relocation modes
pub type LLVMRelocMode = c_uint;

/// Code gen file types
pub type LLVMCodeGenFileType = c_uint;

/// Library function
pub type LLVMLibFunc = c_uint;

/// Target library info flags
pub type LLVMTargetLibraryInfoFlags = c_uint;

/// These are incomplete types - we only need pointers to them
// The actual definitions are in LLVM's headers
#[repr(C)]
pub struct LLVMContext { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMModule { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMType { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMValue { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMBasicBlock { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMBuilder { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMPassManager { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMPassRegistry { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMTarget { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMTargetMachine { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMTargetData { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMTargetLibraryInfo { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMMemoryBuffer { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMExecutionEngine { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMGenericValue { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMMemoryManager { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMSectionIterator { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMUse { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMAttribute { _private: [u8; 0] }

#[repr(C)]
pub struct LLVMDiagnosticInfo { _private: [u8; 0] }

// ============================================================
// Linkage Constants
// ============================================================

/// External linkage - function is externally visible
pub const LLVMExternalLinkage: c_uint = 0;

/// Available externally linkage - link if needed, otherwise discard
pub const LLVMAvailableExternallyLinkage: c_uint = 1;

/// Link once any linkage - keep one copy of function when linking
pub const LLVMLinkOnceAnyLinkage: c_uint = 2;

/// Link once ODR linkage - keep one copy of function, comply with ODR
pub const LLVMLinkOnceODRLinkage: c_uint = 3;

/// Link once ODR auto hide - like LinkOnceODR but hide internally
pub const LLVMLinkOnceODRAutoHideLinkage: c_uint = 4;

/// Weak any linkage - keep one copy of function, use weak symbol
pub const LLVMWeakAnyLinkage: c_uint = 5;

/// Weak ODR linkage - keep one copy, use weak symbol, comply with ODR
pub const LLVMWeakODRLinkage: c_uint = 6;

/// Appending linkage - special for arrays, concatenates at link time
pub const LLVMAppendingLinkage: c_uint = 7;

/// Internal linkage - only visible in this translation unit
pub const LLVMInternalLinkage: c_uint = 8;

/// Private linkage - like internal, but also invisible to debug info
pub const LLVMPrivateLinkage: c_uint = 9;

/// DLL import linkage - function defined in DLL
pub const LLVMDllImportLinkage: c_uint = 10;

/// DLL export linkage - function exported from DLL
pub const LLVMDllExportLinkage: c_uint = 11;

/// External weak linkage - external weak symbol
pub const LLVMExternalWeakLinkage: c_uint = 12;

/// Common linkage - common symbol (like in C)
pub const LLVMCommonLinkage: c_uint = 14;

// ============================================================
// Calling Conventions
// ============================================================

/// C calling convention
pub const LLVMCCallConv: c_uint = 0;

/// Fast call convention
pub const LLVMFastCallConv: c_uint = 8;

/// Cold calling convention
pub const LLVMColdCallConv: c_uint = 9;

/// Swift calling convention
pub const LLVMSwiftCallConv: c_uint = 27;

/// Rust call convention
pub const LLVMRustCallConv: c_uint = 12;

// ============================================================
// Code Gen Options
// ============================================================

/// Code gen optimization level: None (-O0)
pub const LLVMCodeGenLevelNone: LLVMCodeGenOptLevel = 0;

/// Code gen optimization level: Less (-O1)
pub const LLVMCodeGenLevelLess: LLVMCodeGenOptLevel = 1;

/// Code gen optimization level: Default (-O2)
pub const LLVMCodeGenLevelDefault: LLVMCodeGenOptLevel = 2;

/// Code gen optimization level: Aggressive (-O3)
pub const LLVMCodeGenLevelAggressive: LLVMCodeGenOptLevel = 3;

/// Code model: Default
pub const LLVMCodeModelDefault: LLVMCodeModel = 0;

/// Code model: JIT Default
pub const LLVMCodeModelJITDefault: LLVMCodeModel = 1;

/// Code model: Small
pub const LLVMCodeModelSmall: LLVMCodeModel = 2;

/// Code model: Kernel
pub const LLVMCodeModelKernel: LLVMCodeModel = 3;

/// Code model: Medium
pub const LLVMCodeModelMedium: LLVMCodeModel = 4;

/// Code model: Large
pub const LLVMCodeModelLarge: LLVMCodeModel = 5;

/// Reloc mode: Default
pub const LLVMRelocDefault: LLVMRelocMode = 0;

/// Reloc mode: Static
pub const LLVMRelocStatic: LLVMRelocMode = 1;

/// Reloc mode: PIC
pub const LLVMRelocPIC: LLVMRelocMode = 2;

/// Reloc mode: Dynamic NO PIC
pub const LLVMRelocDynamicNoPIC: LLVMRelocMode = 3;

/// Code gen file type: Assembly
pub const LLVMAssemblyFile: LLVMCodeGenFileType = 0;

/// Code gen file type: Object file
pub const LLVMObjectFile: LLVMCodeGenFileType = 1;

// ============================================================
// Link against LLVM-C.dll
// ============================================================

#[link(name = "LLVM-C")]
extern "C" {
    // Context functions
    pub fn LLVMContextCreate() -> LLVMContextRef;
    pub fn LLVMContextDispose(context: LLVMContextRef);
    pub fn LLVMGetGlobalContext() -> LLVMContextRef;
    
    // Module functions
    pub fn LLVMModuleCreateWithName(name: *const c_char) -> LLVMModuleRef;
    pub fn LLVMModuleCreateWithNameInContext(name: *const c_char, context: LLVMContextRef) -> LLVMModuleRef;
    pub fn LLVMDisposeModule(module: LLVMModuleRef);
    pub fn LLVMGetModuleIdentifier(module: LLVMModuleRef, out_len: *mut usize) -> *const c_char;
    pub fn LLVMSetModuleIdentifier(module: LLVMModuleRef, ident: *const c_char, len: usize);
    pub fn LLVMPrintModuleToString(module: LLVMModuleRef) -> *mut c_char;
    pub fn LLVMPrintTypeToString(ty: LLVMTypeRef) -> *mut c_char;
    pub fn LLVMDumpModule(module: LLVMModuleRef);
    pub fn LLVMDumpType(ty: LLVMTypeRef);
    pub fn LLVMSetTarget(module: LLVMModuleRef, triple: *const c_char);
    pub fn LLVMGetTarget(module: LLVMModuleRef) -> *mut c_char;
    pub fn LLVMSetDataLayout(module: LLVMModuleRef, layout: *const c_char);
    pub fn LLVMGetDataLayout(module: LLVMModuleRef) -> *mut c_char;
    
    // Type functions
    pub fn LLVMInt1TypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMInt8TypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMInt16TypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMInt32TypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMInt64TypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMIntTypeInContext(context: LLVMContextRef, num_bits: c_uint) -> LLVMTypeRef;
    pub fn LLVMFloatTypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMDoubleTypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMVoidTypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMLabelTypeInContext(context: LLVMContextRef) -> LLVMTypeRef;
    pub fn LLVMFunctionType(return_type: LLVMTypeRef, param_types: *const LLVMTypeRef, param_count: c_uint, is_var_arg: i32) -> LLVMTypeRef;
    pub fn LLVMIsFunctionVarArg(function_type: LLVMTypeRef) -> i32;
    pub fn LLVMGetReturnType(function_type: LLVMTypeRef) -> LLVMTypeRef;
    pub fn LLVMGetParamTypes(function_type: LLVMTypeRef, dest: *mut LLVMTypeRef);
    pub fn LLVMCountParamTypes(function_type: LLVMTypeRef) -> c_uint;
    
    // Pointer type
    pub fn LLVMPointerTypeInContext(context: LLVMContextRef, address_space: c_uint) -> LLVMTypeRef;
    pub fn LLVMArrayTypeInContext(context: LLVMContextRef, element_type: LLVMTypeRef, count: c_uint) -> LLVMTypeRef;
    pub fn LLVMVectorTypeInContext(context: LLVMContextRef, element_type: LLVMTypeRef, count: c_uint) -> LLVMTypeRef;
    pub fn LLVMGetElementType(ty: LLVMTypeRef) -> LLVMTypeRef;
    pub fn LLVMGetArrayLength(ty: LLVMTypeRef) -> c_uint;
    pub fn LLVMGetVectorSize(ty: LLVMTypeRef) -> c_uint;
    pub fn LLVMGetPointerAddressSpace(ty: LLVMTypeRef) -> c_uint;
    
    // Struct type
    pub fn LLVMStructTypeInContext(context: LLVMContextRef, element_types: *const LLVMTypeRef, count: c_uint, packed: i32) -> LLVMTypeRef;
    pub fn LLVMStructCreateNamed(context: LLVMContextRef, name: *const c_char) -> LLVMTypeRef;
    pub fn LLVMStructSetBody(struct_type: LLVMTypeRef, element_types: *const LLVMTypeRef, count: c_uint, packed: i32);
    pub fn LLVMCountStructElementTypes(struct_type: LLVMTypeRef) -> c_uint;
    pub fn LLVMStructGetTypeAtIndex(struct_type: LLVMTypeRef, index: c_uint) -> LLVMTypeRef;
    pub fn LLVMIsPackedStruct(struct_type: LLVMTypeRef) -> i32;
    pub fn LLVMIsOpaqueStruct(struct_type: LLVMTypeRef) -> i32;
    
    // Type kind
    pub fn LLVMGetTypeKind(ty: LLVMTypeRef) -> c_uint;
    
    // Value functions
    pub fn LLVMGetValueName(value: LLVMValueRef) -> *const c_char;
    pub fn LLVMSetValueName(value: LLVMValueRef, name: *const c_char);
    pub fn LLVMDumpValue(value: LLVMValueRef);
    pub fn LLVMPrintValueToString(value: LLVMValueRef) -> *mut c_char;
    pub fn LLVMGetType(value: LLVMValueRef) -> LLVMTypeRef;
    pub fn LLVMGetValueKind(value: LLVMValueRef) -> c_uint;
    
    // Constant functions
    pub fn LLVMConstInt(int_type: LLVMTypeRef, value: u64, sign_extend: i32) -> LLVMValueRef;
    pub fn LLVMConstIntFromString(int_type: LLVMTypeRef, text: *const c_char, radix: u8) -> LLVMValueRef;
    pub fn LLVMConstReal(real_type: LLVMTypeRef, real: f64) -> LLVMValueRef;
    pub fn LLVMConstRealFromString(real_type: LLVMTypeRef, text: *const c_char) -> LLVMValueRef;
    pub fn LLVMConstNull(ty: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMGetAllOnesValue(ty: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMGetUndef(ty: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMIsConstant(value: LLVMValueRef) -> i32;
    pub fn LLVMIsUndef(value: LLVMValueRef) -> i32;
    pub fn LLVMIsNull(value: LLVMValueRef) -> i32;
    
    // Constant aggregate
    pub fn LLVMConstArray(elem_type: LLVMTypeRef, constant_vals: *const LLVMValueRef, length: c_uint) -> LLVMValueRef;
    pub fn LLVMConstStructInContext(context: LLVMContextRef, constant_vals: *const LLVMValueRef, count: c_uint, packed: i32) -> LLVMValueRef;
    pub fn LLVMConstVector(constant_vals: *const LLVMValueRef, size: c_uint) -> LLVMValueRef;
    
    // Constant expressions
    pub fn LLVMConstNeg(constant_val: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstNSWNeg(constant_val: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFNeg(constant_val: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstNot(constant_val: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstAdd(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstNSWAdd(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFAdd(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstSub(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstNSWSub(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFSub(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstMul(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstNSWMul(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFMul(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstUDiv(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstSDiv(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstExactSDiv(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFDiv(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstURem(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstSRem(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFRem(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstAnd(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstOr(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstXor(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstShl(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstLShr(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstAShr(lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstGEP(ty: LLVMTypeRef, constant_val: LLVMValueRef, indices: *const LLVMValueRef, num_indices: c_uint) -> LLVMValueRef;
    pub fn LLVMConstInBoundsGEP(ty: LLVMTypeRef, constant_val: LLVMValueRef, indices: *const LLVMValueRef, num_indices: c_uint) -> LLVMValueRef;
    pub fn LLVMConstTrunc(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstSExt(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstZExt(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstFPTrunc(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstFPExt(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstUIToFP(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstSIToFP(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstFPToUI(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstFPToSI(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstPtrToInt(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstIntToPtr(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstBitCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstSExtOrBitCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstZExtOrBitCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstPointerCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMConstIntCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef, is_signed: i32) -> LLVMValueRef;
    pub fn LLVMConstFPCast(constant_val: LLVMValueRef, dest_type: LLVMTypeRef) -> LLVMValueRef;
    
    // Select and compare
    pub fn LLVMConstSelect(condition: LLVMValueRef, then: LLVMValueRef, else_: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstICmp(pred: c_uint, lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMConstFCmp(pred: c_uint, lhs: LLVMValueRef, rhs: LLVMValueRef) -> LLVMValueRef;
    
    // Global values
    pub fn LLVMAddGlobal(module: LLVMModuleRef, ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMAddGlobalInAddressSpace(module: LLVMModuleRef, ty: LLVMTypeRef, name: *const c_char, address_space: c_uint) -> LLVMValueRef;
    pub fn LLVMGetNamedGlobal(module: LLVMModuleRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMGetFirstGlobal(module: LLVMModuleRef) -> LLVMValueRef;
    pub fn LLVMGetLastGlobal(module: LLVMModuleRef) -> LLVMValueRef;
    pub fn LLVMGetNextGlobal(global: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMGetPreviousGlobal(global: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMDeleteGlobal(global: LLVMValueRef);
    pub fn LLVMSetInitializer(global: LLVMValueRef, constant_val: LLVMValueRef);
    pub fn LLVMGetInitializer(global: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMIsGlobalConstant(global: LLVMValueRef) -> i32;
    pub fn LLVMSetGlobalConstant(global: LLVMValueRef, constant: i32);
    pub fn LLVMGetThreadLocalMode(global: LLVMValueRef) -> c_uint;
    pub fn LLVMSetThreadLocalMode(global: LLVMValueRef, mode: c_uint);
    pub fn LLVMIsGlobalThreadLocal(global: LLVMValueRef) -> i32;
    pub fn LLVMSetGlobalThreadLocal(global: LLVMValueRef, is_thread_local: i32);
    pub fn LLVMIsExternalGlobalFunction(value: LLVMValueRef) -> i32;
    pub fn LLVMIsGlobalIFunc(value: LLVMValueRef) -> i32;
    
    // Function functions
    pub fn LLVMAddFunction(module: LLVMModuleRef, name: *const c_char, function_type: LLVMTypeRef) -> LLVMValueRef;
    pub fn LLVMGetNamedFunction(module: LLVMModuleRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMGetFirstFunction(module: LLVMModuleRef) -> LLVMValueRef;
    pub fn LLVMGetLastFunction(module: LLVMModuleRef) -> LLVMValueRef;
    pub fn LLVMGetNextFunction(func: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMGetPreviousFunction(func: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMDeleteFunction(func: LLVMValueRef);
    pub fn LLVMGetIntrinsicID(func: LLVMValueRef) -> c_uint;
    pub fn LLVMGetGC(func: LLVMValueRef) -> *const c_char;
    pub fn LLVMSetGC(func: LLVMValueRef, name: *const c_char);
    pub fn LLVMAddAttributeAtIndex(func: LLVMValueRef, index: c_uint, attr_id: u64);
    pub fn LLVMGetAttributeCountAtIndex(func: LLVMValueRef, index: c_uint) -> c_uint;
    pub fn LLVMGetAttributesAtIndex(func: LLVMValueRef, index: c_uint, attr_arr: *mut u64);
    pub fn LLVMAddTargetDependentFunctionAttr(func: LLVMValueRef, a: *const c_char, v: *const c_char);
    pub fn LLVMCountParams(func: LLVMValueRef) -> c_uint;
    pub fn LLVMGetParam(func: LLVMValueRef, index: c_uint) -> LLVMValueRef;
    pub fn LLVMGetParams(func: LLVMValueRef, params: *mut LLVMValueRef);
    
    // Block functions
    pub fn LLVMBasicBlockAsValue(bb: *mut c_void) -> LLVMValueRef;
    pub fn LLVMValueIsBasicBlock(v: LLVMValueRef) -> i32;
    pub fn LLVMValueAsBasicBlock(v: LLVMValueRef) -> *mut c_void;
    pub fn LLVMGetBasicBlockParent(bb: *mut c_void) -> LLVMValueRef;
    pub fn LLVMGetFirstBasicBlock(func: LLVMValueRef) -> *mut c_void;
    pub fn LLVMGetLastBasicBlock(func: LLVMValueRef) -> *mut c_void;
    pub fn LLVMGetNextBasicBlock(bb: *mut c_void) -> *mut c_void;
    pub fn LLVMGetPreviousBasicBlock(bb: *mut c_void) -> *mut c_void;
    pub fn LLVMCreateBasicBlockInContext(context: LLVMContextRef, name: *const c_char) -> *mut c_void;
    pub fn LLVMAppendBasicBlockInContext(context: LLVMContextRef, function: LLVMValueRef, name: *const c_char) -> *mut c_void;
    pub fn LLVMInsertBasicBlockInContext(context: LLVMContextRef, bb: *mut c_void, name: *mut c_char) -> *mut c_void;
    pub fn LLVMDeleteBasicBlock(bb: *mut c_void);
    pub fn LLVMRemoveBasicBlockFromParent(bb: *mut c_void);
    pub fn LLVMMoveBasicBlockBefore(bb: *mut c_void, move_pos: *mut c_void);
    pub fn LLVMMoveBasicBlockAfter(bb: *mut c_void, move_pos: *mut c_void);
    pub fn LLVMGetFirstInstruction(bb: *mut c_void) -> LLVMValueRef;
    pub fn LLVMGetLastInstruction(bb: *mut c_void) -> LLVMValueRef;
    pub fn LLVMGetBasicBlockName(bb: *mut c_void) -> *const c_char;
    
    // Builder functions
    pub fn LLVMCreateBuilder() -> LLVMBuilderRef;
    pub fn LLVMCreateBuilderInContext(context: LLVMContextRef) -> LLVMBuilderRef;
    pub fn LLVMPositionBuilder(builder: LLVMBuilderRef, block: *mut c_void, instr: LLVMValueRef);
    pub fn LLVMPositionBuilderAtEnd(builder: LLVMBuilderRef, block: *mut c_void);
    pub fn LLVMClearInsertionPosition(builder: LLVMBuilderRef);
    pub fn LLVMGetInsertBlock(builder: LLVMBuilderRef) -> *mut c_void;
    pub fn LLVMDisposeBuilder(builder: LLVMBuilderRef);
    
    // Instruction building
    pub fn LLVMBuildRetVoid(builder: LLVMBuilderRef) -> LLVMValueRef;
    pub fn LLVMBuildRet(builder: LLVMBuilderRef, value: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMBuildAggregateRet(builder: LLVMBuilderRef, values: *const LLVMValueRef, count: c_uint) -> LLVMValueRef;
    pub fn LLVMBuildBr(builder: LLVMBuilderRef, dest: *mut c_void) -> LLVMValueRef;
    pub fn LLVMBuildCondBr(builder: LLVMBuilderRef, cond: LLVMValueRef, then: *mut c_void, else_: *mut c_void) -> LLVMValueRef;
    pub fn LLVMBuildSwitch(builder: LLVMBuilderRef, value: LLVMValueRef, else_: *mut c_void, num_cases: c_uint) -> LLVMValueRef;
    pub fn LLVMBuildIndirectBr(builder: LLVMBuilderRef, addr: LLVMValueRef, num_dests: c_uint) -> LLVMValueRef;
    pub fn LLVMBuildInvoke(builder: LLVMBuilderRef, func: LLVMValueRef, args: *const LLVMValueRef, num_args: c_uint, then: *mut c_void, catch: *mut c_char, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildUnreachable(builder: LLVMBuilderRef) -> LLVMValueRef;
    
    // Arithmetic
    pub fn LLVMBuildAdd(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNSWAdd(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNUWAdd(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFAdd(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSub(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNSWSub(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNUWSub(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFSub(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildMul(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNSWMul(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNUWMul(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFMul(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildUDiv(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSDiv(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildExactSDiv(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFDiv(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildURem(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSRem(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFRem(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildShl(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildLShr(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildAShr(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildAnd(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildOr(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildXor(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildBinOp(builder: LLVMBuilderRef, op: c_uint, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNeg(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNSWNeg(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFNeg(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildNot(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    
    // Memory operations
    pub fn LLVMBuildAlloca(builder: LLVMBuilderRef, ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildArrayAlloca(builder: LLVMBuilderRef, ty: LLVMTypeRef, count: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildLoad(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildStore(builder: LLVMBuilderRef, value: LLVMValueRef, ptr: LLVMValueRef) -> LLVMValueRef;
    pub fn LLVMBuildGEP(builder: LLVMBuilderRef, ptr: LLVMValueRef, indices: *const LLVMValueRef, num_indices: c_uint, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildInBoundsGEP(builder: LLVMBuilderRef, ptr: LLVMValueRef, indices: *const LLVMValueRef, num_indices: c_uint, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildStructGEP(builder: LLVMBuilderRef, ptr: LLVMValueRef, index: c_uint, name: *const c_char) -> LLVMValueRef;
    
    // Cast operations
    pub fn LLVMBuildTrunc(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildZExt(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSExt(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFPTrunc(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFPExt(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildUIToFP(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSIToFP(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFPToUI(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFPToSI(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildPtrToInt(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildIntToPtr(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildBitCast(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildAddrSpaceCast(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildZExtOrBitCast(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSExtOrBitCast(builder: LLVMBuilderRef, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildCast(builder: LLVMBuilderRef, op: c_uint, value: LLVMValueRef, dest_ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    
    // Compare
    pub fn LLVMBuildICmp(builder: LLVMBuilderRef, pred: c_uint, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFCmp(builder: LLVMBuilderRef, pred: c_uint, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    
    // PHI
    pub fn LLVMBuildPhi(builder: LLVMBuilderRef, ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMAddIncoming(phi_node: LLVMValueRef, incoming_values: *const LLVMValueRef, incoming_blocks: *const *mut c_void, count: c_uint);
    pub fn LLVMCountIncoming(phi_node: LLVMValueRef) -> c_uint;
    pub fn LLVMGetIncomingValue(phi_node: LLVMValueRef, index: c_uint) -> LLVMValueRef;
    pub fn LLVMGetIncomingBlock(phi_node: LLVMValueRef, index: c_uint) -> *mut c_void;
    
    // Fast Math
    pub fn LLVMSetFastMathFlags(FPMathInst: LLVMValueRef, FMF: LLVMFastMathFlags);
    pub fn LLVMCanValueUseFastMathFlags(Inst: LLVMValueRef) -> i32;
    
    // Call
    pub fn LLVMBuildCall(builder: LLVMBuilderRef, func: LLVMValueRef, args: *const LLVMValueRef, num_args: c_uint, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildSelect(builder: LLVMBuilderRef, cond: LLVMValueRef, then: LLVMValueRef, else_: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildVAArg(builder: LLVMBuilderRef, list: LLVMValueRef, ty: LLVMTypeRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildExtractValue(builder: LLVMBuilderRef, agg: LLVMValueRef, index: c_uint, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildInsertValue(builder: LLVMBuilderRef, agg: LLVMValueRef, value: LLVMValueRef, index: c_uint, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildIsNull(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildIsNotNull(builder: LLVMBuilderRef, value: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildPtrDiff(builder: LLVMBuilderRef, lhs: LLVMValueRef, rhs: LLVMValueRef, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildFence(builder: LLVMBuilderRef, ordering: c_uint, single_thread: i32, name: *const c_char) -> LLVMValueRef;
    pub fn LLVMBuildAtomicRMW(builder: LLVMBuilderRef, op: c_uint, ptr: LLVMValueRef, val: LLVMValueRef, ordering: c_uint, single_thread: i32) -> LLVMValueRef;
    pub fn LLVMBuildCmpXchg(builder: LLVMBuilderRef, ptr: LLVMValueRef, cmp: LLVMValueRef, new: LLVMValueRef, success_ordering: c_uint, failure_ordering: c_uint, single_thread: i32) -> LLVMValueRef;
    
    // Instruction cleanup
    pub fn LLVMInsertIntoBuilder(builder: LLVMBuilderRef, instr: LLVMValueRef);
    pub fn LLVMInsertIntoBuilderWithName(builder: LLVMBuilderRef, instr: LLVMValueRef, name: *const c_char);
    pub fn LLVMReplaceAllUsesWith(old: LLVMValueRef, new: LLVMValueRef);
    pub fn LLVMIsADeclaration(value: LLVMValueRef) -> i32;
    pub fn LLVMGetValueName2(value: LLVMValueRef, out_len: *mut usize) -> *const c_char;
    pub fn LLVMSetValueName2(value: LLVMValueRef, name: *const c_char, name_len: usize);
    
    // Target functions
    pub fn LLVMGetTargetFromName(name: *const c_char) -> LLVMTargetRef;
    pub fn LLVMGetTargetFromTriple(triple: *const c_char, target: *mut LLVMTargetRef, error: *mut *mut c_char) -> c_uint;
    pub fn LLVMGetTargetName(target: LLVMTargetRef) -> *const c_char;
    pub fn LLVMGetTargetDescription(target: LLVMTargetRef) -> *const c_char;
    pub fn LLVMTargetHasJIT(target: LLVMTargetRef) -> i32;
    pub fn LLVMTargetHasTargetMachine(target: LLVMTargetRef) -> i32;
    pub fn LLVMTargetHasASmBackend(target: LLVMTargetRef) -> i32;
    
    // Target machine
    pub fn LLVMCreateTargetMachine(target: LLVMTargetRef, triple: *const c_char, cpu: *const c_char, features: *const c_char, opt_level: c_uint, reloc: c_uint, code_model: c_uint) -> LLVMTargetMachineRef;
    pub fn LLVMDisposeTargetMachine(tm: LLVMTargetMachineRef);
    pub fn LLVMGetTargetMachineTriple(tm: LLVMTargetMachineRef) -> *mut c_char;
    pub fn LLVMGetTargetMachineCPU(tm: LLVMTargetMachineRef) -> *mut c_char;
    pub fn LLVMGetTargetMachineFeatureString(tm: LLVMTargetMachineRef) -> *mut c_char;
    pub fn LLVMGetTargetMachineTarget(tm: LLVMTargetMachineRef) -> LLVMTargetRef;
    pub fn LLVMTargetMachineEmitToFile(tm: LLVMTargetMachineRef, m: LLVMModuleRef, filename: *mut c_char, codegen: c_uint, error: *mut *mut c_char) -> c_uint;
    pub fn LLVMTargetMachineEmitToMemoryBuffer(tm: LLVMTargetMachineRef, m: LLVMModuleRef, codegen: c_uint, error: *mut *mut c_char, out_mem_buffer: *mut LLVMMemoryBufferRef) -> c_uint;
    
    // Pass manager
    pub fn LLVMCreatePassManager() -> LLVMPassManagerRef;
    pub fn LLVMCreateFunctionPassManagerForModule(module: LLVMModuleRef) -> LLVMPassManagerRef;
    pub fn LLVMInitializeFunctionPassManager(pass: LLVMPassManagerRef) -> i32;
    pub fn LLVMRunPassManager(pass: LLVMPassManagerRef, module: LLVMModuleRef) -> i32;
    pub fn LLVMFinalizeFunctionPassManager(pass: LLVMPassManagerRef) -> i32;
    pub fn LLVMDisposePassManager(pass: LLVMPassManagerRef);
    
    // Memory buffer
    pub fn LLVMCreateMemoryBufferWithContentsOfFile(path: *const c_char, out_mem_buf: *mut LLVMMemoryBufferRef, out_error: *mut *mut c_char) -> c_uint;
    pub fn LLVMCreateMemoryBufferWithSTDIN(out_mem_buf: *mut LLVMMemoryBufferRef, out_error: *mut *mut c_char) -> c_uint;
    pub fn LLVMGetBufferStart(mem_buf: LLVMMemoryBufferRef) -> *const c_char;
    pub fn LLVMGetBufferSize(mem_buf: LLVMMemoryBufferRef) -> usize;
    pub fn LLVMDisposeMemoryBuffer(mem_buf: LLVMMemoryBufferRef);
    
    // Error handling
    pub fn LLVMDisposeMessage(msg: *mut c_char);
    pub fn LLVMGetErrorMessage(error: *mut c_char) -> *mut c_char;
    pub fn LLVMConsumeError(error: *mut c_char);
    pub fn LLVMGetErrorCode(error: *mut c_char) -> c_uint;
}
