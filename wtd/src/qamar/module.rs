//! Qamar Module - High-level module wrapper

use crate::qamar::ffi::*;
use crate::qamar::context::QamarContext;
use crate::qamar::types::QamarType;
use crate::qamar::value::QamarValue;
use crate::qamar::function::QamarFunction;
use std::ffi::CString;

/// Represents an LLVM module
pub struct QamarModule<'ctx> {
    module: LLVMModuleRef,
    context: &'ctx QamarContext,
}

impl<'ctx> QamarModule<'ctx> {
    /// Create a new module
    pub fn new(context: &'ctx QamarContext, name: &str) -> Self {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let module = LLVMModuleCreateWithNameInContext(
                c_name.as_ptr(),
                context.as_ptr()
            );
            Self { 
                module, 
                context 
            }
        }
    }
    
    /// Get the raw LLVM module pointer
    pub fn llvm_module(&self) -> LLVMModuleRef {
        self.module
    }
    
    /// Get the context
    pub fn get_context(&self) -> &QamarContext {
        &self.context
    }
    
    /// Get the module as a string (LLVM IR)
    pub fn to_string(&self) -> String {
        unsafe {
            let ptr = LLVMPrintModuleToString(self.module);
            let result = CString::from_raw(ptr).to_string_lossy().into_owned();
            LLVMDisposeMessage(ptr);
            result
        }
    }
    
    /// Dump module to stderr
    pub fn dump(&self) {
        unsafe {
            LLVMDumpModule(self.module);
        }
    }
    
    // ============ Global Values ============
    
    /// Add a global variable
    pub fn add_global(&self, ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMAddGlobalInAddressSpace(
                self.module,
                ty.llvm_type(),
                c_name.as_ptr(),
                0
            ))
        }
    }
    
    /// Get a named global
    pub fn get_global(&self, name: &str) -> Option<QamarValue> {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let global = LLVMGetNamedGlobal(self.module, c_name.as_ptr());
            if global.is_null() {
                None
            } else {
                Some(QamarValue::new(global))
            }
        }
    }
    
    /// Get the first global
    pub fn get_first_global(&self) -> Option<QamarValue> {
        unsafe {
            let global = LLVMGetFirstGlobal(self.module);
            if global.is_null() {
                None
            } else {
                Some(QamarValue::new(global))
            }
        }
    }
    
    // ============ Functions ============
    
    /// Add a function declaration or definition
    pub fn add_function(&self, name: &str, function_type: &QamarType) -> QamarFunction {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let func = LLVMAddFunction(self.module, c_name.as_ptr(), function_type.llvm_type());
            QamarFunction::new(func)
        }
    }
    
    /// Get a named function
    pub fn get_function(&self, name: &str) -> Option<QamarFunction> {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let func = LLVMGetNamedFunction(self.module, c_name.as_ptr());
            if func.is_null() {
                None
            } else {
                Some(QamarFunction::new(func))
            }
        }
    }
    
    /// Get the first function
    pub fn get_first_function(&self) -> Option<QamarFunction> {
        unsafe {
            let func = LLVMGetFirstFunction(self.module);
            if func.is_null() {
                None
            } else {
                Some(QamarFunction::new(func))
            }
        }
    }
    
    /// Iterate over all functions
    pub fn functions(&self) -> FunctionIterator<'_, '_> {
        FunctionIterator { module: self }
    }
    
    // ============ Target ============
    
    /// Set the target triple
    pub fn set_target(&self, triple: &str) {
        unsafe {
            let c_triple = CString::new(triple).unwrap();
            LLVMSetTarget(self.module, c_triple.as_ptr());
        }
    }
    
    /// Get the target triple
    pub fn get_target(&self) -> String {
        unsafe {
            let ptr = LLVMGetTarget(self.module);
            CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned()
        }
    }
    
    /// Set the data layout
    pub fn set_data_layout(&self, layout: &str) {
        unsafe {
            let c_layout = CString::new(layout).unwrap();
            LLVMSetDataLayout(self.module, c_layout.as_ptr());
        }
    }
    
    /// Get the data layout
    pub fn get_data_layout(&self) -> String {
        unsafe {
            let ptr = LLVMGetDataLayout(self.module);
            CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned()
        }
    }
}

impl Drop for QamarModule<'_> {
    fn drop(&mut self) {
        unsafe {
            LLVMDisposeModule(self.module);
        }
    }
}

/// Iterator over functions in a module
pub struct FunctionIterator<'a, 'ctx> {
    module: &'a QamarModule<'ctx>,
}

impl<'a, 'ctx> Iterator for FunctionIterator<'a, 'ctx> {
    type Item = QamarFunction;
    
    fn next(&mut self) -> Option<Self::Item> {
        // This is simplified - in production you'd track position
        self.module.get_first_function()
    }
}
