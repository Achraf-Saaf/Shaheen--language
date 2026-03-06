//! Qamar Context - High-level LLVM context wrapper

use crate::qamar::ffi::*;
use std::ffi::CString;

/// Qamar Context - represents an LLVM context
/// 
/// This is the main entry point for creating LLVM types, values, and modules.
pub struct QamarContext {
    context: LLVMContextRef,
}

impl QamarContext {
    /// Create a new LLVM context
    pub fn new() -> Self {
        unsafe {
            let context = LLVMContextCreate();
            Self { context }
        }
    }
    
    /// Get the global LLVM context
    pub fn global() -> Self {
        unsafe {
            let context = LLVMGetGlobalContext();
            Self { context }
        }
    }
    
    /// Get the raw LLVM context pointer
    pub fn as_ptr(&self) -> LLVMContextRef {
        self.context
    }
    
    // ============ Type Creation ============
    
    /// Create a 1-bit integer type
    pub fn i1_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMInt1TypeInContext(self.context))
        }
    }
    
    /// Create an 8-bit integer type
    pub fn i8_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMInt8TypeInContext(self.context))
        }
    }
    
    /// Create a 16-bit integer type
    pub fn i16_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMInt16TypeInContext(self.context))
        }
    }
    
    /// Create a 32-bit integer type
    pub fn i32_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMInt32TypeInContext(self.context))
        }
    }
    
    /// Create a 64-bit integer type
    pub fn i64_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMInt64TypeInContext(self.context))
        }
    }
    
    /// Create an integer type with specified bit width
    pub fn int_type(&self, bits: u32) -> QamarType {
        unsafe {
            QamarType::new(LLVMIntTypeInContext(self.context, bits))
        }
    }
    
    /// Create a 32-bit float type
    pub fn float_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMFloatTypeInContext(self.context))
        }
    }
    
    /// Create a 64-bit double float type
    pub fn double_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMDoubleTypeInContext(self.context))
        }
    }
    
    /// Create a void type
    pub fn void_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMVoidTypeInContext(self.context))
        }
    }
    
    /// Create a label type
    pub fn label_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMLabelTypeInContext(self.context))
        }
    }
    
    /// Create a pointer type
    pub fn pointer_type(&self, address_space: u32) -> QamarType {
        unsafe {
            QamarType::new(LLVMPointerTypeInContext(self.context, address_space))
        }
    }
    
    /// Create an array type
    pub fn array_type(&self, element_type: &QamarType, count: u32) -> QamarType {
        unsafe {
            QamarType::new(LLVMArrayTypeInContext(self.context, element_type.llvm_type(), count))
        }
    }
    
    /// Create a vector type
    pub fn vector_type(&self, element_type: &QamarType, count: u32) -> QamarType {
        unsafe {
            QamarType::new(LLVMVectorTypeInContext(self.context, element_type.llvm_type(), count))
        }
    }
    
    /// Create a function type
    pub fn function_type(&self, return_type: &QamarType, param_types: &[&QamarType], is_var_arg: bool) -> QamarType {
        unsafe {
            let params: Vec<LLVMTypeRef> = param_types.iter().map(|t| t.llvm_type()).collect();
            QamarType::new(LLVMFunctionType(
                return_type.llvm_type(),
                params.as_ptr(),
                params.len() as c_uint,
                if is_var_arg { 1 } else { 0 }
            ))
        }
    }
    
    /// Create a named struct type
    pub fn struct_type(&self, name: &str) -> QamarType {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarType::new(LLVMStructCreateNamed(self.context, c_name.as_ptr()))
        }
    }
    
    /// Create a packed struct type
    pub fn packed_struct_type(&self, element_types: &[&QamarType], packed: bool) -> QamarType {
        unsafe {
            let params: Vec<LLVMTypeRef> = element_types.iter().map(|t| t.llvm_type()).collect();
            QamarType::new(LLVMStructTypeInContext(
                self.context,
                params.as_ptr(),
                params.len() as c_uint,
                if packed { 1 } else { 0 }
            ))
        }
    }
    
    // ============ Constant Creation ============
    
    /// Create an integer constant
    pub fn const_int(&self, ty: &QamarType, value: u64, sign_extend: bool) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstInt(ty.llvm_type(), value, if sign_extend { 1 } else { 0 }))
        }
    }
    
    /// Create a null constant
    pub fn const_null(&self, ty: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstNull(ty.llvm_type()))
        }
    }
    
    /// Create an all-ones constant
    pub fn const_all_ones(&self, ty: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMGetAllOnesValue(ty.llvm_type()))
        }
    }
    
    /// Create an undefined value
    pub fn const_undef(&self, ty: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMGetUndef(ty.llvm_type()))
        }
    }
    
    /// Create a float constant
    pub fn const_real(&self, ty: &QamarType, value: f64) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstReal(ty.llvm_type(), value))
        }
    }
    
    /// Create a string constant (as array of i8)
    pub fn const_string(&self, s: &str, null_terminate: bool) -> QamarValue {
        let mut bytes = s.as_bytes().to_vec();
        if null_terminate {
            bytes.push(0);
        }
        let _ty = self.array_type(&self.i8_type(), bytes.len() as u32);
        
        unsafe {
            // For string constants, we need to create each character
            // This is simplified - in production you'd optimize this
            let values: Vec<LLVMValueRef> = bytes.iter().map(|&b| {
                LLVMConstInt(self.i8_type().llvm_type(), b as u64, 0)
            }).collect();
            
            QamarValue::new(LLVMConstArray(
                self.i8_type().llvm_type(),
                values.as_ptr(),
                values.len() as c_uint
            ))
        }
    }
    
    // ============ Module Creation ============
    
    /// Create a new module
    pub fn create_module<'ctx>(&'ctx self, name: &str) -> super::module::QamarModule<'ctx> {
        super::module::QamarModule::new(self, name)
    }
}

impl Default for QamarContext {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for QamarContext {
    fn drop(&mut self) {
        unsafe {
            LLVMContextDispose(self.context);
        }
    }
}

// Re-export QamarType and QamarValue
use crate::qamar::{types::QamarType, value::QamarValue};
