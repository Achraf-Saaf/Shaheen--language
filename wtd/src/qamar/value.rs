//! Qamar Values - High-level value wrappers

use crate::qamar::ffi::*;
use crate::qamar::types::QamarType;
use std::ffi::CString;
use std::os::raw::c_uint;

/// Represents an LLVM value
pub struct QamarValue {
    value: LLVMValueRef,
}

impl QamarValue {
    pub(crate) fn new(value: LLVMValueRef) -> Self {
        Self { value }
    }
    
    /// Get the raw LLVM value pointer
    pub fn llvm_value(&self) -> LLVMValueRef {
        self.value
    }
    
    /// Get the type of this value
    pub fn get_type(&self) -> QamarType {
        unsafe {
            QamarType::new(LLVMGetType(self.value))
        }
    }
    
    /// Get the value name
    pub fn get_name(&self) -> String {
        unsafe {
            let ptr = LLVMGetValueName(self.value);
            CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned()
        }
    }
    
    /// Set the value name
    pub fn set_name(&self, name: &str) {
        unsafe {
            let c_name = CString::new(name).unwrap();
            LLVMSetValueName(self.value, c_name.as_ptr());
        }
    }
    
    /// Get value as string
    pub fn to_string(&self) -> String {
        unsafe {
            let ptr = LLVMPrintValueToString(self.value);
            let result = CString::from_raw(ptr).to_string_lossy().into_owned();
            LLVMDisposeMessage(ptr);
            result
        }
    }
    
    /// Dump value to stderr
    pub fn dump(&self) {
        unsafe {
            LLVMDumpValue(self.value);
        }
    }
    
    /// Check if this is a constant
    pub fn is_constant(&self) -> bool {
        unsafe {
            LLVMIsConstant(self.value) != 0
        }
    }
    
    /// Check if this is null
    pub fn is_null(&self) -> bool {
        unsafe {
            LLVMIsNull(self.value) != 0
        }
    }
    
    /// Check if this is undefined
    pub fn is_undef(&self) -> bool {
        unsafe {
            LLVMIsUndef(self.value) != 0
        }
    }
    
    /// Check if this is a declaration (external function, etc.)
    pub fn is_declaration(&self) -> bool {
        unsafe {
            LLVMIsADeclaration(self.value) != 0
        }
    }
    
    // ============ Arithmetic Operations ============
    
    /// Create an add instruction
    pub fn const_add(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstAdd(self.value, rhs.value))
        }
    }
    
    /// Create a subtract instruction
    pub fn const_sub(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstSub(self.value, rhs.value))
        }
    }
    
    /// Create a multiply instruction
    pub fn const_mul(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstMul(self.value, rhs.value))
        }
    }
    
    /// Create a signed divide instruction
    pub fn const_sdiv(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstSDiv(self.value, rhs.value))
        }
    }
    
    /// Create an unsigned divide instruction
    pub fn const_udiv(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstUDiv(self.value, rhs.value))
        }
    }
    
    /// Create a signed remainder instruction
    pub fn const_srem(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstSRem(self.value, rhs.value))
        }
    }
    
    /// Create an unsigned remainder instruction
    pub fn const_urem(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstURem(self.value, rhs.value))
        }
    }
    
    /// Create a float divide instruction
    pub fn const_fdiv(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFDiv(self.value, rhs.value))
        }
    }
    
    /// Create a float remainder instruction
    pub fn const_frem(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFRem(self.value, rhs.value))
        }
    }
    
    // ============ Logical Operations ============
    
    /// Create an AND instruction
    pub fn const_and(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstAnd(self.value, rhs.value))
        }
    }
    
    /// Create an OR instruction
    pub fn const_or(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstOr(self.value, rhs.value))
        }
    }
    
    /// Create an XOR instruction
    pub fn const_xor(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstXor(self.value, rhs.value))
        }
    }
    
    /// Create a shift left instruction
    pub fn const_shl(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstShl(self.value, rhs.value))
        }
    }
    
    /// Create a logical shift right instruction
    pub fn const_lshr(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstLShr(self.value, rhs.value))
        }
    }
    
    /// Create an arithmetic shift right instruction
    pub fn const_ashr(&self, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstAShr(self.value, rhs.value))
        }
    }
    
    // ============ Cast Operations ============
    
    /// Create a trunc instruction
    pub fn const_trunc(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstTrunc(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a sign extend instruction
    pub fn const_sext(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstSExt(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a zero extend instruction
    pub fn const_zext(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstZExt(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a float trunc instruction
    pub fn const_fptrunc(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFPTrunc(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a float extend instruction
    pub fn const_fpext(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFPExt(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a signed int to float
    pub fn const_sitofp(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstSIToFP(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create an unsigned int to float
    pub fn const_uitofp(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstUIToFP(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a float to signed int
    pub fn const_fptosi(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFPToSI(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a float to unsigned int
    pub fn const_fptoui(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFPToUI(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a bit cast instruction
    pub fn const_bitcast(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstBitCast(self.value, dest_type.llvm_type()))
        }
    }
    
    /// Create a pointer cast instruction
    pub fn const_ptrcast(&self, dest_type: &QamarType) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstPointerCast(self.value, dest_type.llvm_type()))
        }
    }
    
    // ============ Compare Operations ============
    
    /// Create an integer compare
    pub fn const_icmp(&self, pred: i32, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstICmp(pred as c_uint, self.value, rhs.value))
        }
    }
    
    /// Create a float compare
    pub fn const_fcmp(&self, pred: i32, rhs: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstFCmp(pred as c_uint, self.value, rhs.value))
        }
    }
    
    // ============ Unary Operations ============
    
    /// Create a negate instruction
    pub fn const_neg(&self) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstNeg(self.value))
        }
    }
    
    /// Create a NOT instruction
    pub fn const_not(&self) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMConstNot(self.value))
        }
    }
}

impl std::fmt::Debug for QamarValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

impl std::fmt::Display for QamarValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}
