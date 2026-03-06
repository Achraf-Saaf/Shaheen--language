//! Code Generation Module
//! 
//! This module handles translation from AST to LLVM IR using Qamar's text-based IrGenerator.

pub mod functions;
pub mod instructions;
pub mod structs;
pub mod ast_to_ir;

pub use functions::CodeGenFunctions;
pub use instructions::CodeGenInstructions;
pub use structs::CodeGenStructs;
pub use ast_to_ir::{AstToIrGenerator, generate_ir_from_program};

use crate::qamar::{IrType, IrValue, IrFunction, IrInstruction};
use super::ir_generator::IrGenerator;

/// Main code generator that coordinates all code generation using text-based IR
/// 
/// This struct uses IrGenerator to produce LLVM IR as text, avoiding FFI issues.
pub struct CodeGenerator {
    generator: IrGenerator,
}

impl CodeGenerator {
    /// Create a new code generator
    pub fn new(module_name: &str) -> Self {
        let mut gen = IrGenerator::new(module_name);
        
        // Add basic type definitions
        gen.add_type("i8", IrType::I8);
        gen.add_type("i16", IrType::I16);
        gen.add_type("i32", IrType::I32);
        gen.add_type("i64", IrType::I64);
        gen.add_type("float", IrType::Float);
        gen.add_type("double", IrType::Double);
        
        Self { generator: gen }
    }
    
    /// Get the generated IR
    pub fn generate_ir(&self) -> String {
        self.generator.generate()
    }
    
    /// Add a simple function that returns a constant value
    pub fn add_constant_function(&mut self, name: &str, value: i64) -> &mut Self {
        let mut func = IrFunction::new(name, IrType::I32);
        func.add_param(IrType::I32, "unused"); // placeholder to make it valid
        
        // Add return instruction
        let const_val = IrValue::Int(value, IrType::I32);
        func.set_terminator(IrInstruction::Ret(Some(const_val)));
        
        self.generator.add_function(func);
        self
    }
    
    /// Add a simple main function
    pub fn add_main(&mut self, _body_ir: &str) -> &mut Self {
        let mut func = IrFunction::new("main", IrType::I32);
        
        // Create a basic entry block with the body
        func.add_instruction(IrInstruction::Ret(Some(IrValue::Int(0, IrType::I32))));
        
        self.generator.add_function(func);
        self
    }
    
    /// Get reference to the generator for advanced use
    pub fn generator(&mut self) -> &mut IrGenerator {
        &mut self.generator
    }
}

impl Default for CodeGenerator {
    fn default() -> Self {
        Self::new("Shahin_module")
    }
}
