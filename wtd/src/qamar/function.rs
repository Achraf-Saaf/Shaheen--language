//! Qamar Function - High-level function wrapper

use crate::qamar::ffi::*;
use crate::qamar::types::QamarType;
use crate::qamar::value::QamarValue;
use crate::qamar::builder::QamarBasicBlock;
use std::ffi::CString;


/// Represents an LLVM function
pub struct QamarFunction {
    function: LLVMValueRef,
}

impl QamarFunction {
    pub(crate) fn new(function: LLVMValueRef) -> Self {
        Self { function }
    }
    
    /// Get the raw LLVM function value pointer
    pub fn llvm_function(&self) -> LLVMValueRef {
        self.function
    }
    
    /// Get the function type
    pub fn get_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMGetType(self.function))
        }
    }
    
    /// Get the function name
    pub fn get_name(&self) -> String {
        unsafe {
            let ptr = LLVMGetValueName(self.function);
            CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned()
        }
    }
    
    /// Get the return type
    pub fn get_return_type(&self) -> QamarType {
        unsafe {
            let ty = LLVMGetType(self.function);
            let ret = LLVMGetReturnType(ty);
            QamarType::new(ret)
        }
    }
    
    /// Get parameter count
    pub fn get_param_count(&self) -> u32 {
        unsafe {
            LLVMCountParams(self.function) as u32
        }
    }
    
    /// Get parameter at index
    pub fn get_param(&self, index: u32) -> Option<QamarValue> {
        unsafe {
            let param = LLVMGetParam(self.function, index);
            if param.is_null() {
                None
            } else {
                Some(QamarValue::new(param))
            }
        }
    }
    
    /// Get all parameters
    pub fn get_params(&self) -> Vec<QamarValue> {
        unsafe {
            let count = LLVMCountParams(self.function) as usize;
            let mut params = vec![std::ptr::null_mut(); count];
            LLVMGetParams(self.function, params.as_mut_ptr());
            params.into_iter().map(|p| QamarValue::new(p)).collect()
        }
    }
    
    /// Add a basic block to this function
    pub fn append_basic_block(&self, name: &str) -> QamarBasicBlock {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let block = LLVMAppendBasicBlockInContext(
                LLVMGetGlobalContext(),
                self.function,
                c_name.as_ptr()
            );
            QamarBasicBlock::new(block)
        }
    }
    
    /// Create a basic block at the beginning of the function
    pub fn create_entry_block(&self, name: &str) -> QamarBasicBlock {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let block = LLVMCreateBasicBlockInContext(
                LLVMGetGlobalContext(),
                c_name.as_ptr()
            );
            QamarBasicBlock::new(block)
        }
    }
    
    /// Get the first basic block
    pub fn get_first_block(&self) -> Option<QamarBasicBlock> {
        unsafe {
            let block = LLVMGetFirstBasicBlock(self.function);
            if block.is_null() {
                None
            } else {
                Some(QamarBasicBlock::new(block))
            }
        }
    }
    
    /// Get intrinsic ID (for intrinsics)
    pub fn get_intrinsic_id(&self) -> u32 {
        unsafe {
            LLVMGetIntrinsicID(self.function) as u32
        }
    }
    
    /// Set garbage collection algorithm name
    pub fn set_gc(&self, name: &str) {
        unsafe {
            let c_name = CString::new(name).unwrap();
            LLVMSetGC(self.function, c_name.as_ptr());
        }
    }
    
    /// Get garbage collection algorithm name
    pub fn get_gc(&self) -> Option<String> {
        unsafe {
            let ptr = LLVMGetGC(self.function);
            if ptr.is_null() {
                None
            } else {
                Some(CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned())
            }
        }
    }
    
    /// Delete this function
    pub fn delete(&self) {
        unsafe {
            LLVMDeleteFunction(self.function);
        }
    }
}

impl std::fmt::Debug for QamarFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Function({})", self.get_name())
    }
}
