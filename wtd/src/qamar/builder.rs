//! Qamar Builder - High-level IR builder wrapper

use crate::qamar::ffi::{
    LLVM_FAST_MATH_ALL,
    *
};
use crate::qamar::context::QamarContext;
use crate::qamar::types::QamarType;
use crate::qamar::value::QamarValue;
use std::ffi::CString;
use std::os::raw::{c_uint, c_void};

/// Represents an LLVM IR builder
pub struct QamarBuilder<'ctx> {
    builder: LLVMBuilderRef,
    _context: &'ctx QamarContext,
    fast_math: bool,
}

impl<'ctx> QamarBuilder<'ctx> {
    /// Create a new builder in the given context
    pub fn new(context: &'ctx QamarContext) -> Self {
        unsafe {
            let builder = LLVMCreateBuilderInContext(context.as_ptr());
            Self { 
                builder, 
                _context: context,
                fast_math: false,
            }
        }
    }
    
    /// Get the raw LLVM builder pointer
    pub fn llvm_builder(&self) -> LLVMBuilderRef {
        self.builder
    }
    
    /// Get the current insert block
    pub fn get_insert_block(&self) -> Option<QamarBasicBlock> {
        unsafe {
            let bb = LLVMGetInsertBlock(self.builder);
            if bb.is_null() {
                None
            } else {
                Some(QamarBasicBlock::new(bb))
            }
        }
    }
    
    /// Position at the end of a basic block
    pub fn position_at_end(&self, block: &QamarBasicBlock) {
        unsafe {
            LLVMPositionBuilderAtEnd(self.builder, block.llvm_block());
        }
    }
    
    /// Position before a specific instruction
    pub fn position_before(&self, instr: &QamarValue) {
        unsafe {
            // Get the basic block containing the instruction
            let bb = LLVMGetInsertBlock(self.builder);
            LLVMPositionBuilder(self.builder, bb, instr.llvm_value());
        }
    }
    
    /// Clear insertion position
    pub fn clear_position(&self) {
        unsafe {
            LLVMClearInsertionPosition(self.builder);
        }
    }
    
    /// Enable or disable fast math flags for this builder
    pub fn set_fast_math(&mut self, enable: bool) {
        self.fast_math = enable;
    }
    
    // ============ Terminator Instructions ============
    
    /// Build a return instruction (void)
    pub fn build_ret_void(&self) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildRetVoid(self.builder))
        }
    }
    
    /// Build a return instruction
    pub fn build_ret(&self, value: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildRet(self.builder, value.llvm_value()))
        }
    }
    
    /// Build an unconditional branch
    pub fn build_br(&self, dest: &QamarBasicBlock) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildBr(self.builder, dest.llvm_block()))
        }
    }
    
    /// Build a conditional branch
    pub fn build_cond_br(&self, cond: &QamarValue, then: &QamarBasicBlock, else_: &QamarBasicBlock) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildCondBr(
                self.builder, 
                cond.llvm_value(),
                then.llvm_block(),
                else_.llvm_block()
            ))
        }
    }
    
    /// Build a switch instruction
    pub fn build_switch(&self, value: &QamarValue, else_: &QamarBasicBlock, num_cases: u32) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildSwitch(
                self.builder,
                value.llvm_value(),
                else_.llvm_block(),
                num_cases
            ))
        }
    }
    
    /// Build an unreachable instruction
    pub fn build_unreachable(&self) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildUnreachable(self.builder))
        }
    }
    
    // ============ Binary Operations ============
    
    /// Build an add instruction
    pub fn build_add(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildAdd(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a subtract instruction
    pub fn build_sub(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildSub(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a multiply instruction
    pub fn build_mul(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildMul(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }

    pub fn build_fadd(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFAdd(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }

    pub fn build_fsub(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFSub(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }

    pub fn build_fmul(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFMul(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }

    pub fn build_fdiv(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFDiv(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }

    pub fn build_frem(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFRem(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }
    
    /// Build a signed divide instruction
    pub fn build_sdiv(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildSDiv(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build an unsigned divide instruction
    pub fn build_udiv(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildUDiv(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a remainder instruction
    pub fn build_srem(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildSRem(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build an AND instruction
    pub fn build_and(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildAnd(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build an OR instruction
    pub fn build_or(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildOr(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build an XOR instruction
    pub fn build_xor(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildXor(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a shift left instruction
    pub fn build_shl(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildShl(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a logical shift right instruction
    pub fn build_lshr(&self, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildLShr(self.builder, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }
    
    // ============ Memory Operations ============
    
    /// Build an alloca instruction
    pub fn build_alloca(&self, ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildAlloca(self.builder, ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    /// Build a load instruction
    pub fn build_load(&self, ptr: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildLoad(self.builder, ptr.llvm_value(), c_name.as_ptr()))
        }
    }
    
    /// Build a store instruction
    pub fn build_store(&self, value: &QamarValue, ptr: &QamarValue) -> QamarValue {
        unsafe {
            QamarValue::new(LLVMBuildStore(self.builder, value.llvm_value(), ptr.llvm_value()))
        }
    }
    
    /// Build a getelementptr instruction
    pub fn build_gep(&self, ptr: &QamarValue, indices: &[&QamarValue], name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let indices: Vec<LLVMValueRef> = indices.iter().map(|v| v.llvm_value()).collect();
            QamarValue::new(LLVMBuildGEP(
                self.builder,
                ptr.llvm_value(),
                indices.as_ptr(),
                indices.len() as c_uint,
                c_name.as_ptr()
            ))
        }
    }
    
    /// Build an inbounds getelementptr instruction
    pub fn build_inbounds_gep(&self, ptr: &QamarValue, indices: &[&QamarValue], name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let indices: Vec<LLVMValueRef> = indices.iter().map(|v| v.llvm_value()).collect();
            QamarValue::new(LLVMBuildInBoundsGEP(
                self.builder,
                ptr.llvm_value(),
                indices.as_ptr(),
                indices.len() as c_uint,
                c_name.as_ptr()
            ))
        }
    }
    
    // ============ Cast Operations ============
    
    /// Build a trunc instruction
    pub fn build_trunc(&self, value: &QamarValue, dest_ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildTrunc(self.builder, value.llvm_value(), dest_ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    /// Build a sign extend instruction
    pub fn build_sext(&self, value: &QamarValue, dest_ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildSExt(self.builder, value.llvm_value(), dest_ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    /// Build a zero extend instruction
    pub fn build_zext(&self, value: &QamarValue, dest_ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildZExt(self.builder, value.llvm_value(), dest_ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    /// Build a bitcast instruction
    pub fn build_bitcast(&self, value: &QamarValue, dest_ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildBitCast(self.builder, value.llvm_value(), dest_ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    // ============ Compare Operations ============
    
    /// Build an integer compare
    pub fn build_icmp(&self, pred: i32, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildICmp(self.builder, pred as c_uint, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr()))
        }
    }

    pub fn build_fcmp(&self, pred: i32, lhs: &QamarValue, rhs: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let val = LLVMBuildFCmp(self.builder, pred as c_uint, lhs.llvm_value(), rhs.llvm_value(), c_name.as_ptr());
            if self.fast_math {
                LLVMSetFastMathFlags(val, LLVM_FAST_MATH_ALL);
            }
            QamarValue::new(val)
        }
    }
    
    // ============ Other Instructions ============
    
    /// Build a phi node
    pub fn build_phi(&self, ty: &QamarType, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildPhi(self.builder, ty.llvm_type(), c_name.as_ptr()))
        }
    }
    
    /// Build a call instruction
    pub fn build_call(&self, func: &QamarValue, args: &[&QamarValue], name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            let args: Vec<LLVMValueRef> = args.iter().map(|v| v.llvm_value()).collect();
            QamarValue::new(LLVMBuildCall(
                self.builder,
                func.llvm_value(),
                args.as_ptr(),
                args.len() as c_uint,
                c_name.as_ptr()
            ))
        }
    }
    
    /// Build a select instruction
    pub fn build_select(&self, cond: &QamarValue, then: &QamarValue, else_: &QamarValue, name: &str) -> QamarValue {
        unsafe {
            let c_name = CString::new(name).unwrap();
            QamarValue::new(LLVMBuildSelect(
                self.builder,
                cond.llvm_value(),
                then.llvm_value(),
                else_.llvm_value(),
                c_name.as_ptr()
            ))
        }
    }
}

impl Drop for QamarBuilder<'_> {
    fn drop(&mut self) {
        unsafe {
            LLVMDisposeBuilder(self.builder);
        }
    }
}

/// Represents an LLVM basic block
pub struct QamarBasicBlock {
    block: *mut c_void,
}

impl QamarBasicBlock {
    pub(crate) fn new(block: *mut c_void) -> Self {
        Self { block }
    }
    
    pub fn llvm_block(&self) -> *mut c_void {
        self.block
    }
    
    /// Get the name of this block
    pub fn get_name(&self) -> String {
        unsafe {
            let ptr = LLVMGetBasicBlockName(self.block);
            CString::from_raw(ptr as *mut i8).to_string_lossy().into_owned()
        }
    }
}
