//! Qamar Types - High-level type wrappers

use crate::qamar::ffi::*;
use std::ffi::CString;

/// Represents an LLVM type
pub struct QamarType {
    ty: LLVMTypeRef,
}

impl QamarType {
    pub(crate) fn new(ty: LLVMTypeRef) -> Self {
        Self { ty }
    }
    
    /// Get the raw LLVM type pointer
    pub fn llvm_type(&self) -> LLVMTypeRef {
        self.ty
    }
    
    /// Get the type as a string
    pub fn to_string(&self) -> String {
        unsafe {
            let ptr = LLVMPrintTypeToString(self.ty);
            let result = CString::from_raw(ptr).to_string_lossy().into_owned();
            LLVMDisposeMessage(ptr);
            result
        }
    }
    
    /// Check if this is an integer type
    pub fn is_int(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMIntegerTypeKind
        }
    }
    
    /// Check if this is a float type
    pub fn is_float(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMFloatTypeKind
        }
    }
    
    /// Check if this is a double (f64) type
    pub fn is_double(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMDoubleTypeKind
        }
    }
    
    /// Check if this is a pointer type
    pub fn is_pointer(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMPointerTypeKind
        }
    }
    
    /// Check if this is an array type
    pub fn is_array(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMArrayTypeKind
        }
    }
    
    /// Check if this is a function type
    pub fn is_function(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMFunctionTypeKind
        }
    }
    
    /// Check if this is a struct type
    pub fn is_struct(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMStructTypeKind
        }
    }
    
    /// Check if this is a void type
    pub fn is_void(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMVoidTypeKind
        }
    }
    
    /// Check if this is a label type
    pub fn is_label(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMLabelTypeKind
        }
    }
    
    /// Check if this is a vector type
    pub fn is_vector(&self) -> bool {
        unsafe {
            LLVMGetTypeKind(self.ty) == LLVMVectorTypeKind
        }
    }
    
    /// Get element type (for pointer, array, vector, etc.)
    pub fn get_element_type(&self) -> Option<QamarType> {
        unsafe {
            let elem = LLVMGetElementType(self.ty);
            if elem.is_null() {
                None
            } else {
                Some(QamarType::new(elem))
            }
        }
    }
    
    /// Get array length
    pub fn get_array_length(&self) -> Option<u32> {
        if self.is_array() {
            unsafe {
                Some(LLVMGetArrayLength(self.ty))
            }
        } else {
            None
        }
    }
    
    /// Get vector size
    pub fn get_vector_size(&self) -> Option<u32> {
        if self.is_vector() {
            unsafe {
                Some(LLVMGetVectorSize(self.ty))
            }
        } else {
            None
        }
    }
    
    /// Get pointer address space
    pub fn get_pointer_address_space(&self) -> Option<u32> {
        if self.is_pointer() {
            unsafe {
                Some(LLVMGetPointerAddressSpace(self.ty))
            }
        } else {
            None
        }
    }
    
    /// Get return type of function
    pub fn get_return_type(&self) -> Option<QamarType> {
        if self.is_function() {
            unsafe {
                let ret = LLVMGetReturnType(self.ty);
                if ret.is_null() {
                    None
                } else {
                    Some(QamarType::new(ret))
                }
            }
        } else {
            None
        }
    }
    
    /// Get parameter types of function
    pub fn get_param_types(&self) -> Vec<QamarType> {
        if self.is_function() {
            unsafe {
                let count = LLVMCountParamTypes(self.ty) as usize;
                let mut types = vec![std::ptr::null_mut(); count];
                LLVMGetParamTypes(self.ty, types.as_mut_ptr());
                types.into_iter().map(|t| QamarType::new(t)).collect()
            }
        } else {
            vec![]
        }
    }
    
    /// Check if function is vararg
    pub fn is_var_arg(&self) -> bool {
        if self.is_function() {
            unsafe {
                LLVMIsFunctionVarArg(self.ty) != 0
            }
        } else {
            false
        }
    }
}

impl std::fmt::Debug for QamarType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

impl std::fmt::Display for QamarType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

// Type kinds (from LLVM)
