//! AST to IR Code Generator
//! 
//! This module converts the AST to LLVM IR using the text-based IrGenerator.

use crate::ast::{
    Program, Statement, Expression, Identifier, VarStatement, IntegerLiteral, FloatLiteral,
    StringLiteral, BooleanLiteral, InfixExpression, PrefixExpression, IfExpression,
    WhileExpression, ForStatement, BlockStatement, CallExpression,
    ReturnStatement, ExpressionStatement,
    MatchExpression, FunctionStatement, PrintStatement, ExternStatement, StructStatement,
    ArrayLiteral, IndexExpression, CastExpression, AwaitExpression,
};

use crate::qamar::ir_generator::{IrGenerator, IrType, IrValue, IrFunction, IrInstruction, BinOp, CmpOp, CastOp};
use crate::qamar::safety::EscapeAnalyzer;
use crate::qamar::memory::QamarMemoryManager;
use crate::semantic::{ShahinType, SemanticAnalyzer, AllocationMode};

/// Code generator that converts AST to IR
pub struct AstToIrGenerator {
    generator: IrGenerator,
    /// Map of variable names to their IR values
    variables: std::collections::HashMap<String, IrValue>,
    /// Counter for unique variable names
    name_counter: usize,
    /// Variable type context for type inference
    var_types: std::collections::HashMap<String, IrType>,
    /// Safety analyzer for escape analysis
    safety: EscapeAnalyzer,
    /// Memory manager for smart allocation
    memory: QamarMemoryManager,
    /// Store struct definitions (field names and types in order)
    struct_defs: std::collections::HashMap<String, Vec<(String, IrType)>>,
    /// Map of function names to their inferred parameter and return types
    function_types: std::collections::HashMap<String, (Vec<IrType>, IrType)>,
    /// Map Arabic names to LLVM-safe names for valid IR generation
    /// Key: Arabic name (e.g., "س"), Value: LLVM-safe name (e.g., "_var_0")
    name_mapping: std::collections::HashMap<String, String>,
}

impl AstToIrGenerator {
    /// Create a new AST to IR generator
    pub fn new(module_name: &str) -> Self {
        let mut gen = IrGenerator::new(module_name);
        
        // Add basic type definitions
        gen.add_type("i8", IrType::I8);
        gen.add_type("i16", IrType::I16);
        gen.add_type("i32", IrType::I32);
        gen.add_type("i64", IrType::I64);
        gen.add_type("float", IrType::Float);
        gen.add_type("double", IrType::Double);
        gen.add_type("i1", IrType::I1);
        
        Self { 
            generator: gen,
            variables: std::collections::HashMap::new(),
            name_counter: 0,
            var_types: std::collections::HashMap::new(),
            safety: EscapeAnalyzer::new(),
            memory: QamarMemoryManager::new(AllocationMode::Safe),
            struct_defs: std::collections::HashMap::new(),
            function_types: std::collections::HashMap::new(),
            name_mapping: std::collections::HashMap::new(),
        }
    }
    
    /// Generate a unique variable name
    fn unique_name(&mut self, prefix: &str) -> String {
        self.name_counter += 1;
        format!("{}_{}", prefix, self.name_counter)
    }
    
    /// Get or create an LLVM-safe name for an Arabic identifier
    /// This ensures all variable names are valid LLVM identifiers
    fn get_safe_name(&mut self, arabic_name: &str) -> String {
        // Check if we already have a mapping
        if let Some(safe_name) = self.name_mapping.get(arabic_name) {
            return safe_name.clone();
        }
        
        // Create a new safe name
        self.name_counter += 1;
        let safe_name = format!("_var_{}", self.name_counter);
        
        // Store the mapping
        self.name_mapping.insert(arabic_name.to_string(), safe_name.clone());
        
        safe_name
    }
    
    /// Get the original Arabic name from a safe name (for debugging)
    fn get_arabic_name(&self, safe_name: &str) -> Option<String> {
        for (arabic, safe) in &self.name_mapping {
            if safe == safe_name {
                return Some(arabic.clone());
            }
        }
        None
    }
    

    
    /// Convert ShahinType to IrType
    fn shahin_type_to_ir_type(&self, ty: &ShahinType) -> IrType {
        match ty {
            ShahinType::Number | ShahinType::Int64 => IrType::I64,
            ShahinType::Int32 => IrType::I32,
            ShahinType::Float | ShahinType::Float64 => IrType::Double,
            ShahinType::Float32 => IrType::Float,
            ShahinType::Boolean => IrType::I1,
            ShahinType::Str => IrType::Pointer(Box::new(IrType::I8)),
            ShahinType::Void => IrType::Void,
            ShahinType::Struct(name, fields) => {
                let ir_fields = fields.iter().map(|(_, t)| self.shahin_type_to_ir_type(t)).collect();
                IrType::Struct(name.clone(), ir_fields)
            }
            ShahinType::Pointer(inner) => IrType::Pointer(Box::new(self.shahin_type_to_ir_type(inner))),
            _ => IrType::I64,
        }
    }

    /// Get the IR type for an identifier (type name)
    fn type_from_identifier(&self, ident: &Identifier) -> IrType {
        let type_name = ident.value.to_lowercase();
        match type_name.as_str() {
            "عدد" | "number" | "i64" | "int64" => IrType::I64,
            "عدد_صغير" | "i16" => IrType::I16,
            "عدد_وسط" | "i32" | "int32" => IrType::I32,
            "عشري" | "float" | "f32" => IrType::Float,
            "عشري_دقيق" | "double" | "f64" => IrType::Double,
            "منطقي" | "bool" | "boolean" => IrType::I1,
            "نص" | "string" | "str" => IrType::Pointer(Box::new(IrType::I8)),
            "فارغ" | "void" => IrType::Void,
            _ => IrType::I64,
        }
    }
    
    /// Infer IR type from an expression
    fn infer_type_from_expression(&self, expr: &dyn Expression) -> IrType {
        let any = expr.as_any();
        
        if any.downcast_ref::<IntegerLiteral>().is_some() {
            IrType::I64
        } else if any.downcast_ref::<FloatLiteral>().is_some() {
            IrType::Float
        } else if any.downcast_ref::<StringLiteral>().is_some() {
            IrType::Pointer(Box::new(IrType::I8))
        } else if any.downcast_ref::<BooleanLiteral>().is_some() {
            IrType::I1
        } else if let Some(infix) = any.downcast_ref::<InfixExpression>() {
            // Infer from the operator type
            match infix.operator.as_str() {
                "+" | "-" | "*" | "/" | "%" => IrType::I64, // Default to I64 for Number
                "==" | "!=" | ">" | "<" | ">=" | "<=" => IrType::I1, // Boolean
                _ => IrType::I64,
            }
        } else if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
            match prefix.operator.as_str() {
                "-" => IrType::I64,
                "!" | "ليس" => IrType::I1,
                _ => IrType::I64,
            }
        } else if let Some(struct_lit) = any.downcast_ref::<crate::ast::StructLiteral>() {
            let name = struct_lit.struct_type.value.clone();
            let fields = self.struct_defs.get(&name)
                .map(|f| f.iter().map(|(_, t)| t.clone()).collect())
                .unwrap_or_default();
            IrType::Struct(name, fields)
        } else if any.downcast_ref::<Identifier>().is_some() {
            // Variable reference - try to get from context
            let ident = any.downcast_ref::<Identifier>().unwrap();
            self.var_types.get(&ident.value).cloned().unwrap_or(IrType::I64)
        } else if let Some(call) = any.downcast_ref::<CallExpression>() {
            let func_name = if let Some(ident) = call.function.as_any().downcast_ref::<Identifier>() {
                ident.value.clone()
            } else {
                "".to_string()
            };
            self.function_types.get(&func_name).map(|(_, r)| r.clone()).unwrap_or(IrType::I64)
        } else if let Some(cast_expr) = any.downcast_ref::<CastExpression>() {
            self.type_from_identifier(&cast_expr.target_type)
        } else if let Some(arr_lit) = any.downcast_ref::<ArrayLiteral>() {
            let elem_type = if !arr_lit.elements.is_empty() {
                self.infer_type_from_expression(arr_lit.elements[0].as_ref())
            } else {
                IrType::I64
            };
            IrType::Pointer(Box::new(IrType::Array(Box::new(elem_type), arr_lit.elements.len())))
        } else if let Some(index_expr) = any.downcast_ref::<IndexExpression>() {
            let left_type = self.infer_type_from_expression(index_expr.left.as_ref());
            match left_type {
                IrType::Array(ty, _) => ty.as_ref().clone(),
                IrType::Pointer(inner) => match inner.as_ref() {
                    IrType::Array(ty, _) => ty.as_ref().clone(),
                    _ => IrType::I64,
                },
                _ => IrType::I64,
            }
        } else if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
            if !match_expr.arms.is_empty() {
                self.infer_type_from_expression(match_expr.arms[0].consequence.as_ref())
            } else {
                IrType::I64
            }
        } else if let Some(await_expr) = any.downcast_ref::<AwaitExpression>() {
            self.infer_type_from_expression(await_expr.value.as_ref())
        } else if any.downcast_ref::<IfExpression>().is_some() {
            // If expression returns the type of its branches
            IrType::I64
        } else if any.downcast_ref::<WhileExpression>().is_some() {
            IrType::I64
        } else if any.downcast_ref::<ForStatement>().is_some() {
            IrType::I64
        } else {
            IrType::I64
        }
    }
    
    /// Generate IR from a program
    pub fn generate(&mut self, program: &Program) -> String {
        // Phase 0: Add runtime declarations
        self.generator.declarations.push("declare void @panic_bounds_check(i64, i64)".to_string());
        
        // Add print function declarations
        self.generator.declarations.push("declare void @print_i64(i64)".to_string());
        self.generator.declarations.push("declare void @print_i32(i32)".to_string());
        self.generator.declarations.push("declare void @print_float(float)".to_string());
        self.generator.declarations.push("declare void @print_double(double)".to_string());
        self.generator.declarations.push("declare void @print_ptr(ptr)".to_string());
        self.generator.declarations.push("declare void @print_str(ptr)".to_string());

        // Phase 1: Safety and Escape Analysis
        self.analyze_safety(program);

        // Phase 2: Collect top-level definitions
        for stmt in &program.statements {
            let any = stmt.as_any();
            if let Some(s) = any.downcast_ref::<crate::ast::StructStatement>() {
                self.generate_struct_statement(s);
            }
        }

        // Phase 3: Generate functions (including main later)
        for stmt in &program.statements {
            let any = stmt.as_any();
            if let Some(f) = any.downcast_ref::<FunctionStatement>() {
                self.generate_fn_statement(f);
            }
        }

        // Phase 4: Create main function for top-level code
        let mut main_func = IrFunction::new("main", IrType::I64);
        main_func.set_block("entry");
        
        for stmt in &program.statements {
            let any = stmt.as_any();
            // Skip top-level definitions already processed
            if any.downcast_ref::<FunctionStatement>().is_some() || 
               any.downcast_ref::<StructStatement>().is_some() ||
               any.downcast_ref::<ExternStatement>().is_some() {
                continue;
            }
            self.generate_statement(stmt.as_ref(), &mut main_func);
        }
        
        // Add default return if needed
        main_func.set_terminator(IrInstruction::Ret(Some(IrValue::Int(0, IrType::I64))));
        self.generator.add_function(main_func);
        
        self.generator.generate()
    }

    /// Run safety analysis on the entire program
    fn analyze_safety(&mut self, program: &Program) {
        // Collect all statements to analyze variable usage
        // In a real compiler, this would be done per function
        self.safety.reset();
        
        // Simple global analysis for now
        for stmt in &program.statements {
            if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                let status = self.safety.analyze_variable(&var_stmt.name.value, &program.statements);
                self.safety.set_escape_status(&var_stmt.name.value, status);
            }
        }
    }
    
    /// Generate IR for a statement
    fn generate_statement(&mut self, stmt: &dyn Statement, func: &mut IrFunction) {
        let any = stmt.as_any();
        
        if let Some(var_stmt) = any.downcast_ref::<VarStatement>() {
            self.generate_var_statement(var_stmt, func);
        } else if let Some(expr_stmt) = any.downcast_ref::<ExpressionStatement>() {
            self.generate_expression_statement(expr_stmt, func);
        } else if let Some(ret) = any.downcast_ref::<ReturnStatement>() {
            self.generate_return_statement(ret, func);
        } else if let Some(for_stmt) = any.downcast_ref::<ForStatement>() {
            self.generate_for_statement(for_stmt, func);
        } else if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            self.generate_if_expression(if_expr, func);
        } else if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            self.generate_while_expression(while_expr, func);
        } else if let Some(print_stmt) = any.downcast_ref::<PrintStatement>() {
            self.generate_print_statement(print_stmt, func);
        } else if let Some(struct_stmt) = any.downcast_ref::<StructStatement>() {
            self.generate_struct_statement(struct_stmt);
        } else if let Some(fn_stmt) = any.downcast_ref::<FunctionStatement>() {
            self.generate_fn_statement(fn_stmt);
        } else {
            // Unknown statement type - skip
        }
    }
    
    fn generate_struct_statement(&mut self, stmt: &StructStatement) {
        let name = stmt.name.value.clone();
        let mut fields = Vec::new();
        let mut ir_fields = Vec::new();
        
        for field in &stmt.fields {
            let ty = self.type_from_identifier(&field.field_type);
            fields.push((field.name.value.clone(), ty.clone()));
            ir_fields.push(ty);
        }
        
        self.struct_defs.insert(name.clone(), fields);
        self.generator.add_type(&name, IrType::Struct(name.clone(), ir_fields));
    }

    /// Generate IR for function statement
    fn generate_fn_statement(&mut self, stmt: &FunctionStatement) {
        let func_name = stmt.name.value.clone();
        
        // Try to get inferred types from semantic analysis
        let (param_types, ret_type) = if let Some((params, ret)) = self.function_types.get(&func_name) {
            (params.clone(), ret.clone())
        } else {
            let rt = if let Some(_t) = &stmt.return_type {
                self.type_from_identifier(_t)
            } else {
                IrType::Void
            };
            let pts = stmt.parameters.iter().map(|_| IrType::I64).collect();
            (pts, rt)
        };

        let mut ir_func = IrFunction::new(&func_name, ret_type.clone());
        ir_func.set_block("entry");
        
        let saved_variables = self.variables.clone();
        let saved_var_types = self.var_types.clone();
        
        for (i, param) in stmt.parameters.iter().enumerate() {
            let param_name = param.name.value.clone();
            let param_type = param_types.get(i).cloned().unwrap_or(IrType::I64);
            
            // For structs, we pass by pointer in LLVM IR
            let actual_type = if matches!(param_type, IrType::Struct(_, _)) {
                IrType::Pointer(Box::new(param_type.clone()))
            } else {
                param_type.clone()
            };
            
            ir_func.add_param(actual_type.clone(), &param_name);
            
            // Standard practice: alloca storage for parameters to make them consistent with other locals
            let alloca_ptr_name = self.unique_name(&format!("{}_ptr", param_name));
            ir_func.add_instruction(IrInstruction::Alloca {
                name: alloca_ptr_name.clone(),
                ty: actual_type.clone(),
                align: Some(8),
            });
            
            ir_func.add_instruction(IrInstruction::Store {
                val: IrValue::LocalVar(param_name, actual_type.clone()),
                ptr: IrValue::LocalVar(alloca_ptr_name.clone(), IrType::Pointer(Box::new(actual_type.clone()))),
                align: Some(8),
            });
            
            // Now the variable points to its alloca, just like local variables
            self.variables.insert(param.name.value.clone(), IrValue::LocalVar(alloca_ptr_name, IrType::Pointer(Box::new(actual_type))));
            self.var_types.insert(param.name.value.clone(), param_type);
        }
        
        // Generate body
        for s in &stmt.body.statements {
            self.generate_statement(s.as_ref(), &mut ir_func);
        }
        
        // Ensure default return if not present
        if ir_func.get_terminator().is_none() {
            if ret_type == IrType::Void {
                ir_func.set_terminator(IrInstruction::Ret(None));
            } else {
                ir_func.set_terminator(IrInstruction::Ret(Some(IrValue::Int(0, ret_type))));
            }
        }
        
        self.generator.add_function(ir_func);
        
        // Restore variables
        self.variables = saved_variables;
        self.var_types = saved_var_types;
    }

    /// Generate IR for print statement
    fn generate_print_statement(&mut self, stmt: &PrintStatement, func: &mut IrFunction) {
        let value = self.generate_expression(stmt.expression.as_ref(), func);
        let ty = value.get_type();
        
        let builtin = match ty {
            IrType::I32 => "print_i32",
            IrType::I64 => "print_i64",
            IrType::Float => "print_float",
            IrType::Pointer(_) => "print_ptr",
            _ => "print_val",
        };
        
        func.add_instruction(IrInstruction::Call {
            dest: None,
            func: builtin.to_string(),
            args: vec![(ty, value)],
            ret_type: IrType::Void,
        });
    }
    
    /// Generate IR for variable statement
    fn generate_var_statement(&mut self, stmt: &VarStatement, func: &mut IrFunction) {
        let var_name = stmt.name.value.clone();
        
        // Convert Arabic name to LLVM-safe name
        let safe_name = self.get_safe_name(&var_name);
        
        // Infer IR type
        let var_type = if let Some(val) = &stmt.value {
            self.infer_type_from_expression(val.as_ref())
        } else if let Some(type_ident) = &stmt.var_type {
            self.type_from_identifier(type_ident)
        } else {
            IrType::I64 // Default
        };
        
        // Use smart memory manager instead of simple assignment
        // Pass the SAFE name to avoid Arabic in IR
        let escape = self.safety.get_escape_status(&safe_name);
        let alloc = self.memory.smart_allocate(&safe_name, &var_type, escape, &mut self.generator);
        
        // Handle target pointer for initialization
        let target_ptr = if !alloc.is_stack_allocated {
            // Heap allocation: call malloc and store in _heap_ptr global
            let size = self.memory.get_type_size(&var_type);
            let malloc_res = self.unique_name("malloc_ptr");
            func.add_instruction(IrInstruction::Call {
                dest: Some(malloc_res.clone()),
                func: "malloc".to_string(),
                args: vec![(IrType::I64, IrValue::Int(size as i64, IrType::I64))],
                ret_type: IrType::Pointer(Box::new(IrType::I8)),
            });
            
            // Store the heap pointer into the global pointer
            func.add_instruction(IrInstruction::Store {
                val: IrValue::LocalVar(malloc_res.clone(), IrType::Pointer(Box::new(IrType::I8))),
                ptr: alloc.ptr.clone(),
                align: Some(8),
            });
            
            // Return the actual heap pointer for subsequent initialization
            IrValue::LocalVar(malloc_res, IrType::Pointer(Box::new(var_type.clone())))
        } else {
            // Stack allocation: alloc.ptr is already the LocalVar(name, ptr<ty>)
            func.add_instruction(IrInstruction::Alloca {
                name: match &alloc.ptr {
                    IrValue::LocalVar(n, _) => n.clone(),
                    _ => self.unique_name(&var_name),
                },
                ty: var_type.clone(),
                align: Some(8),
            });
            alloc.ptr.clone()
        };

        // Initialize variable
        if let Some(val_expr) = &stmt.value {
            if let Some(struct_lit) = val_expr.as_any().downcast_ref::<crate::ast::StructLiteral>() {
                self.generate_struct_literal(struct_lit, Some(target_ptr), func);
            } else {
                let value = self.generate_expression(val_expr.as_ref(), func);
                func.add_instruction(IrInstruction::Store {
                    val: value,
                    ptr: target_ptr,
                    align: Some(8),
                });
            }
        }
        
        // Store variable type for type inference
        self.var_types.insert(var_name.clone(), var_type);
        // Store variable for later reference
        self.variables.insert(var_name, alloc.ptr);
    }
    
    /// Generate IR for expression statement
    fn generate_expression_statement(&mut self, stmt: &ExpressionStatement, func: &mut IrFunction) {
        if let Some(expr) = &stmt.expression {
            // Generate the expression - this handles all expression types including assignments
            self.generate_expression_by_ref(expr.as_ref(), func);
        }
    }
    
    /// Generate expression using reference
    fn generate_expression_by_ref(&mut self, expr: &dyn Expression, func: &mut IrFunction) -> IrValue {
        self.generate_expression(expr, func)
    }
    
    /// Generate IR for return statement
    fn generate_return_statement(&mut self, stmt: &ReturnStatement, func: &mut IrFunction) {
        let value = if let Some(val) = &stmt.return_value {
            Some(self.generate_expression(val.as_ref(), func))
        } else {
            None
        };
        
        func.set_terminator(IrInstruction::Ret(value));
    }
    
    /// Generate IR for for loop (لكل)
    fn generate_for_statement(&mut self, stmt: &ForStatement, func: &mut IrFunction) {
        let var_name = stmt.variable.value.clone();
        
        // Generate start value
        let start_val = self.generate_expression(stmt.start.as_ref(), func);
        let end_val = self.generate_expression(stmt.end.as_ref(), func);
        
        // Create loop blocks
        let header_block = self.unique_name("loop_header");
        let body_block = self.unique_name("loop_body");
        let after_block = self.unique_name("loop_after");
        
        // 1. Alloca loop variable
        let loop_var_ptr = self.unique_name(&format!("{}_ptr", var_name));
        func.add_instruction(IrInstruction::Alloca {
            name: loop_var_ptr.clone(),
            ty: IrType::I64,
            align: Some(8),
        });
        
        // 2. Initialize loop variable
        func.add_instruction(IrInstruction::Store {
            val: start_val,
            ptr: IrValue::LocalVar(loop_var_ptr.clone(), IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        
        // Register in variable scope
        self.variables.insert(var_name.clone(), IrValue::LocalVar(loop_var_ptr.clone(), IrType::Pointer(Box::new(IrType::I64))));
        self.var_types.insert(var_name.clone(), IrType::I64);
        
        // Jump to header
        func.set_terminator(IrInstruction::Br(header_block.clone()));
        
        // 3. Header: check condition
        func.create_block(&header_block);
        func.set_block(&header_block);
        
        let current_val_name = self.unique_name("loop_val");
        func.add_instruction(IrInstruction::Load {
            dest: current_val_name.clone(),
            ty: IrType::I64,
            ptr: IrValue::LocalVar(loop_var_ptr.clone(), IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        
        let cmp_result = self.unique_name("loop_cmp");
        func.add_instruction(IrInstruction::Cmp {
            dest: cmp_result.clone(),
            op: CmpOp::Sle,
            ty: IrType::I64,
            lhs: IrValue::LocalVar(current_val_name.clone(), IrType::I64),
            rhs: end_val,
        });
        
        func.set_terminator(IrInstruction::CondBr {
            cond: IrValue::LocalVar(cmp_result, IrType::I1),
            true_block: body_block.clone(),
            false_block: after_block.clone(),
        });
        
        // 4. Body
        func.create_block(&body_block);
        func.set_block(&body_block);
        self.generate_block_statement(&stmt.body, func);
        
        // increment
        let incremented_name = self.unique_name("loop_next");
        func.add_instruction(IrInstruction::Binary {
            dest: incremented_name.clone(),
            op: BinOp::Add,
            lhs: IrValue::LocalVar(current_val_name, IrType::I64),
            rhs: IrValue::Int(1, IrType::I64),
        });
        
        func.add_instruction(IrInstruction::Store {
            val: IrValue::LocalVar(incremented_name, IrType::I64),
            ptr: IrValue::LocalVar(loop_var_ptr, IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        
        func.set_terminator(IrInstruction::Br(header_block));
        
        // 5. After
        func.create_block(&after_block);
        func.set_block(&after_block);
    }
    
    /// Generate IR for if expression
    fn generate_if_expression(&mut self, expr: &IfExpression, func: &mut IrFunction) -> IrValue {
        let cond_val = self.generate_expression(expr.condition.as_ref(), func);
        
        let then_block = self.unique_name("then");
        let else_block = self.unique_name("else");
        let after_block = self.unique_name("after");
        
        // Result variable if it's used as expression
        let result_ptr = self.unique_name("if_res");
        func.add_instruction(IrInstruction::Alloca {
            name: result_ptr.clone(),
            ty: IrType::I64,
            align: Some(8),
        });

        let cond_type = cond_val.get_type();
        let cmp_result = self.unique_name("cond_cmp");
        func.add_instruction(IrInstruction::Cmp {
            dest: cmp_result.clone(),
            op: CmpOp::Ne,
            ty: cond_type.clone(),
            lhs: cond_val,
            rhs: if matches!(cond_type, IrType::I1) { IrValue::Int(0, IrType::I1) } else { IrValue::Int(0, IrType::I64) },
        });
        
        func.set_terminator(IrInstruction::CondBr {
            cond: IrValue::LocalVar(cmp_result, IrType::I1),
            true_block: then_block.clone(),
            false_block: else_block.clone(),
        });
        
        func.create_block(&then_block);
        func.set_block(&then_block);
        // We need to handle the case where block returns a value
        let last_stmt_val = if let Some(_stmt) = expr.consequence.statements.last() {
            // This is a bit complex in current architecture, assume 0 for now
            IrValue::Int(0, IrType::I64)
        } else {
            IrValue::Int(0, IrType::I64)
        };
        self.generate_block_statement(&expr.consequence, func);
        func.add_instruction(IrInstruction::Store {
            val: last_stmt_val,
            ptr: IrValue::LocalVar(result_ptr.clone(), IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        func.set_terminator(IrInstruction::Br(after_block.clone()));
        
        func.create_block(&else_block);
        func.set_block(&else_block);
        if let Some(alt) = &expr.alternative {
            self.generate_statement(alt.as_ref(), func);
        }
        func.add_instruction(IrInstruction::Store {
            val: IrValue::Int(0, IrType::I64),
            ptr: IrValue::LocalVar(result_ptr.clone(), IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        func.set_terminator(IrInstruction::Br(after_block.clone()));
        
        func.create_block(&after_block);
        func.set_block(&after_block);
        
        let loaded_res = self.unique_name("if_val");
        func.add_instruction(IrInstruction::Load {
            dest: loaded_res.clone(),
            ty: IrType::I64,
            ptr: IrValue::LocalVar(result_ptr, IrType::Pointer(Box::new(IrType::I64))),
            align: Some(8),
        });
        IrValue::LocalVar(loaded_res, IrType::I64)
    }
    
    fn generate_match_expression(&mut self, expr: &MatchExpression, func: &mut IrFunction) -> IrValue {
        // Generate the expression to match
        let matched_val = self.generate_expression(expr.expression.as_ref(), func);
        let matched_type = matched_val.get_type();
        
        // Result variable with inferred type
        let result_type = self.infer_type_from_expression(expr);
        let result_name = self.unique_name("match_result");
        
        // Allocate result
        func.add_instruction(IrInstruction::Alloca {
            name: result_name.clone(),
            ty: result_type.clone(),
            align: Some(8),
        });
        
        let after_block = self.unique_name("match_after");
        let mut has_emitted_after = false;

        // Generate code for each arm
        for (i, arm) in expr.arms.iter().enumerate() {
            let is_last = i == expr.arms.len() - 1;
            let arm_block = self.unique_name("match_arm");
            let next_check_block = if is_last { after_block.clone() } else { self.unique_name("match_check") };
            
            // Check if it's a wildcard pattern ("_")
            let mut is_wildcard = false;
            if let Some(ident) = arm.pattern.as_any().downcast_ref::<Identifier>() {
                if ident.value == "_" {
                    is_wildcard = true;
                }
            }

            if is_wildcard {
                // Wildcard matches everything, branch directly
                func.set_terminator(IrInstruction::Br(arm_block.clone()));
            } else {
                // Generate comparison: matched_val == arm.pattern
                let pattern_val = self.generate_expression(arm.pattern.as_ref(), func);
                let cmp_result = self.unique_name("match_cmp");
                
                func.add_instruction(IrInstruction::Cmp {
                    dest: cmp_result.clone(),
                    op: CmpOp::Eq,
                    ty: matched_type.clone(),
                    lhs: matched_val.clone(),
                    rhs: pattern_val,
                });
                
                // Conditional branch
                func.set_terminator(IrInstruction::CondBr {
                    cond: IrValue::LocalVar(cmp_result, IrType::I1),
                    true_block: arm_block.clone(),
                    false_block: next_check_block.clone(),
                });
            }
            
            // Generate arm consequence
            func.create_block(&arm_block);
            func.set_block(&arm_block);
            
            let consequence_val = self.generate_expression(arm.consequence.as_ref(), func);
            func.add_instruction(IrInstruction::Store {
                val: consequence_val,
                ptr: IrValue::LocalVar(result_name.clone(), IrType::Pointer(Box::new(result_type.clone()))),
                align: Some(8),
            });
            func.set_terminator(IrInstruction::Br(after_block.clone()));
            
            // If this was wildcard or last arm, the next block is match_after
            if is_wildcard || is_last {
                if !has_emitted_after {
                    func.create_block(&after_block);
                    func.set_block(&after_block);
                    has_emitted_after = true;
                }
                if is_wildcard { break; } // Optimization: ignore arms after wildcard
            } else {
                // Create and switch to next check block
                func.create_block(&next_check_block);
                func.set_block(&next_check_block);
            }
        }
        
        // Ensure after block exists if it wasn't created (empty arms case, though semantic should prevent)
        if !has_emitted_after {
            func.create_block(&after_block);
            func.set_block(&after_block);
        }
        
        // Load and return result
        let loaded_name = self.unique_name("match_val");
        func.add_instruction(IrInstruction::Load {
            dest: loaded_name.clone(),
            ty: result_type.clone(),
            ptr: IrValue::LocalVar(result_name, IrType::Pointer(Box::new(result_type.clone()))),
            align: Some(8),
        });
        IrValue::LocalVar(loaded_name, result_type)
    }
    
    /// Generate IR for while expression
    fn generate_while_expression(&mut self, expr: &WhileExpression, func: &mut IrFunction) -> IrValue {
        // Create blocks
        let cond_block = self.unique_name("while_cond");
        let body_block = self.unique_name("while_body");
        let after_block = self.unique_name("while_after");
        
        // Branch to condition
        func.set_terminator(IrInstruction::Br(cond_block.clone()));
        
        // Generate condition block
        func.create_block(&cond_block);
        func.set_block(&cond_block);
        
        let cond_val = self.generate_expression(expr.condition.as_ref(), func);
        let cond_type = cond_val.get_type();
        let cmp_result = self.unique_name("cond_cmp");
        func.add_instruction(IrInstruction::Cmp {
            dest: cmp_result.clone(),
            op: CmpOp::Ne,
            ty: cond_type.clone(),
            lhs: cond_val,
            rhs: if matches!(cond_type, IrType::I1) { IrValue::Int(0, IrType::I1) } else { IrValue::Int(0, IrType::I64) },
        });
        
        func.set_terminator(IrInstruction::CondBr {
            cond: IrValue::LocalVar(cmp_result, IrType::I1),
            true_block: body_block.clone(),
            false_block: after_block.clone(),
        });
        
        // Generate body block
        func.create_block(&body_block);
        func.set_block(&body_block);
        self.generate_block_statement(&expr.body, func);
        func.set_terminator(IrInstruction::Br(cond_block));
        
        // Generate after block
        func.create_block(&after_block);
        func.set_block(&after_block);
        
        IrValue::Int(0, IrType::I64)
    }
    
    /// Generate IR for block statement
    fn generate_block_statement(&mut self, block: &BlockStatement, func: &mut IrFunction) {
        for stmt in &block.statements {
            self.generate_statement(stmt.as_ref(), func);
        }
    }
    
    /// Generate IR for expression and return the resulting value
    fn generate_expression(&mut self, expr: &dyn Expression, func: &mut IrFunction) -> IrValue {
        let any = expr.as_any();
        
        if let Some(int) = any.downcast_ref::<IntegerLiteral>() {
            return IrValue::Int(int.value, IrType::I64);
        } else if let Some(float) = any.downcast_ref::<FloatLiteral>() {
            IrValue::Float(float.value, IrType::Float)
        } else if let Some(string) = any.downcast_ref::<StringLiteral>() {
            IrValue::String(string.value.clone())
        } else if let Some(bool) = any.downcast_ref::<BooleanLiteral>() {
            if bool.value {
                IrValue::Int(1, IrType::I1)
            } else {
                IrValue::Int(0, IrType::I1)
            }
        } else if let Some(arr) = any.downcast_ref::<ArrayLiteral>() {
            return self.generate_array_literal(arr, func);
        } else if let Some(idx) = any.downcast_ref::<IndexExpression>() {
            return self.generate_index_expression(idx, func);
        } else if let Some(ident) = any.downcast_ref::<Identifier>() {
            let (val, var_type) = if let Some(v) = self.variables.get(&ident.value) {
                let vt = self.var_types.get(&ident.value).cloned().unwrap_or(IrType::I64);
                (v.clone(), vt)
            } else {
                return IrValue::Int(0, IrType::I64);
            };

            // If the variable is a global pointer to a heap allocation, we need to load it first
            if let IrValue::GlobalVar(name, ty) = &val {
                if name.ends_with("_heap_ptr") {
                    let actual_ptr_name = self.unique_name("heap_val");
                    func.add_instruction(IrInstruction::Load {
                        dest: actual_ptr_name.clone(),
                        ty: ty.clone(),
                        ptr: val.clone(),
                        align: Some(8),
                    });
                    
                    if matches!(var_type, IrType::Struct(_, _)) {
                        // For structs, return the pointer we just loaded from the global
                        return IrValue::LocalVar(actual_ptr_name, IrType::Pointer(Box::new(var_type.clone())));
                    } else {
                        // For simple types on heap, load the final value
                        let final_val_name = self.unique_name("val");
                        func.add_instruction(IrInstruction::Load {
                            dest: final_val_name.clone(),
                            ty: var_type.clone(),
                            ptr: IrValue::LocalVar(actual_ptr_name, IrType::Pointer(Box::new(var_type.clone()))),
                            align: Some(8),
                        });
                        return IrValue::LocalVar(final_val_name, var_type.clone());
                    }
                }
            }
            
            // For regular local variables (alloca)
            if matches!(var_type, IrType::Struct(_, _)) {
                // For structs, we usually return the pointer (the LocalVar itself)
                // BUT if it's a parameter, it's an alloca of a pointer, so we must load it.
                if let IrType::Pointer(inner) = val.get_type() {
                    if let IrType::Pointer(_) = *inner {
                        // It's a pointer to a pointer (likely a struct parameter)
                        let load_dest = self.unique_name("struct_ptr");
                        func.add_instruction(IrInstruction::Load {
                            dest: load_dest.clone(),
                            ty: (*inner).clone(),
                            ptr: val.clone(),
                            align: Some(8),
                        });
                        IrValue::LocalVar(load_dest, (*inner).clone())
                    } else {
                        val.clone()
                    }
                } else {
                    val.clone()
                }
            } else {
                // Load the value with correct type
                let loaded_name = self.unique_name("load");
                func.add_instruction(IrInstruction::Load {
                    dest: loaded_name.clone(),
                    ty: var_type.clone(),
                    ptr: val.clone(),
                    align: Some(8),
                });
                IrValue::LocalVar(loaded_name, var_type)
            }
        } else if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            self.generate_if_expression(if_expr, func)
        } else if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
            self.generate_while_expression(while_expr, func)
        } else if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
            self.generate_match_expression(match_expr, func)
        } else if let Some(await_expr) = any.downcast_ref::<AwaitExpression>() {
            self.generate_await_expression(await_expr, func)
        } else if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
        self.generate_prefix_expression(prefix, func)
    } else if let Some(infix) = any.downcast_ref::<InfixExpression>() {
        self.generate_infix_expression(infix, func)
        } else if let Some(cast) = any.downcast_ref::<CastExpression>() {
            self.generate_cast_expression(cast, func)
        } else if let Some(field) = any.downcast_ref::<crate::ast::FieldAccess>() {
            self.generate_field_access(field, func)
        } else if let Some(index) = any.downcast_ref::<crate::ast::IndexExpression>() {
            self.generate_index_expression(index, func)
        } else if let Some(call) = any.downcast_ref::<crate::ast::CallExpression>() {
            self.generate_call_expression(call, func)
        } else if let Some(struct_lit) = any.downcast_ref::<crate::ast::StructLiteral>() {
            self.generate_struct_literal(struct_lit, None, func)
        } else {
            IrValue::Int(0, IrType::I64)
        }
    }
    
    /// Generate IR for infix expression
    fn generate_infix_expression(&mut self, expr: &InfixExpression, func: &mut IrFunction) -> IrValue {
        let lhs = self.generate_expression(expr.left.as_ref(), func);
        let rhs = self.generate_expression(expr.right.as_ref(), func);
        
        // Get operand types
        let lhs_type = lhs.get_type();
        let rhs_type = rhs.get_type();
        
        // Determine result type: float if either operand is float
        let is_float = matches!(lhs_type, IrType::Float) || matches!(rhs_type, IrType::Float);
        let result_type = if is_float { IrType::Float } else { IrType::I64 };
        
        let result_name = self.unique_name("result");
        
        match expr.operator.as_str() {
            "=" => {
                // This is an assignment: lhs = rhs
                // lhs should be an identifier (variable)
                // rhs is the value to assign
                // We need to store rhs to the variable's alloca
                if let Some(ident) = expr.left.as_any().downcast_ref::<Identifier>() {
                    let var_ptr = if let Some(v) = self.variables.get(&ident.value) {
                        v.clone()
                    } else {
                        // Variable not found, return rhs as-is
                        return rhs.clone();
                    };
                    
                    // Get the variable's type for proper storage
                    let _var_type = self.var_types.get(&ident.value).cloned().unwrap_or(IrType::I64);
                    
                    // Store the rhs value to the variable's location
                    func.add_instruction(IrInstruction::Store {
                        val: rhs.clone(),
                        ptr: var_ptr,
                        align: Some(8),
                    });
                    
                    // Return the rhs value (for chaining)
                    rhs.clone()
                } else {
                    // Not a simple identifier assignment, return rhs as-is
                    rhs.clone()
                }
            }
            "+" => {
                let op = if is_float { BinOp::FAdd } else { BinOp::Add };
                func.add_instruction(IrInstruction::Binary {
                    dest: result_name.clone(),
                    op,
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, result_type)
            }
            "-" => {
                let op = if is_float { BinOp::FSub } else { BinOp::Sub };
                func.add_instruction(IrInstruction::Binary {
                    dest: result_name.clone(),
                    op,
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, result_type)
            }
            "*" => {
                let op = if is_float { BinOp::FMul } else { BinOp::Mul };
                func.add_instruction(IrInstruction::Binary {
                    dest: result_name.clone(),
                    op,
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, result_type)
            }
            "/" => {
            let op = if is_float { BinOp::FDiv } else { BinOp::SDiv };
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        "%" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::SRem,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        "و" => {
            // Logical AND
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::And,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, IrType::I1)
        }
        "أو" => {
            // Logical OR
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::Or,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, IrType::I1)
        }
        "&" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::And,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        "|" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::Or,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        "^" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::Xor,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        "<<" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::Shl,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
        ">>" => {
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::AShr,
                lhs: lhs.clone(),
                rhs: rhs.clone(),
            });
            IrValue::LocalVar(result_name, result_type)
        }
            "==" => {
                // Comparisons always return i1
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op: CmpOp::Eq,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            "!=" => {
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op: CmpOp::Ne,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            ">" => {
                let op = if is_float { CmpOp::Ogt } else { CmpOp::Sgt };
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            "<" => {
                let op = if is_float { CmpOp::Olt } else { CmpOp::Slt };
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            ">=" => {
                let op = if is_float { CmpOp::Oge } else { CmpOp::Sge };
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            "<=" => {
                let op = if is_float { CmpOp::Ole } else { CmpOp::Sle };
                func.add_instruction(IrInstruction::Cmp {
                    dest: result_name.clone(),
                    op,
                    ty: lhs_type.clone(),
                    lhs: lhs.clone(),
                    rhs: rhs.clone(),
                });
                IrValue::LocalVar(result_name, IrType::I1)
            }
            _ => IrValue::Int(0, IrType::I32),
        }
    }
    
    /// Generate IR for prefix expression
    fn generate_prefix_expression(&mut self, expr: &PrefixExpression, func: &mut IrFunction) -> IrValue {
        let right = self.generate_expression(expr.right.as_ref(), func);
    let right_type = right.get_type();
    let result_name = self.unique_name("prefix");
    
    match expr.operator.as_str() {
        "-" => {
            let zero = if matches!(right_type, IrType::Float) {
                IrValue::Float(0.0, IrType::Float)
            } else {
                IrValue::Int(0, right_type.clone())
            };
            let op = if matches!(right_type, IrType::Float) {
                BinOp::FSub
            } else {
                BinOp::Sub
            };
            
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op,
                lhs: zero,
                rhs: right.clone(),
            });
            IrValue::LocalVar(result_name, right_type)
        }
        "!" | "ليس" => {
            func.add_instruction(IrInstruction::Cmp {
                dest: result_name.clone(),
                op: CmpOp::Eq,
                ty: IrType::I1,
                lhs: right.clone(),
                rhs: IrValue::Int(0, IrType::I1),
            });
            IrValue::LocalVar(result_name, IrType::I1)
        }
        "~" => {
            // Bitwise NOT: xor with all ones
            let all_ones = IrValue::Int(-1, right_type.clone());
            func.add_instruction(IrInstruction::Binary {
                dest: result_name.clone(),
                op: BinOp::Xor,
                lhs: right.clone(),
                rhs: all_ones,
            });
            IrValue::LocalVar(result_name, right_type)
        }
        _ => right,
    }
}
    
    /// Generate IR for await expression
    fn generate_await_expression(&mut self, expr: &AwaitExpression, func: &mut IrFunction) -> IrValue {
        // In a simple compiler without a full async runtime, 
        // 'await' just evaluates the underlying expression.
        println!("    ✓ توليد كود لـ انتظر (await)");
        self.generate_expression(expr.value.as_ref(), func)
    }

    /// Generate IR for cast expression
    fn generate_cast_expression(&mut self, expr: &CastExpression, func: &mut IrFunction) -> IrValue {
        let val = self.generate_expression(expr.expression.as_ref(), func);
        let from_type = val.get_type();
        let to_type = self.type_from_identifier(&expr.target_type);
        
        if from_type == to_type {
            return val;
        }
        
        let dest = self.unique_name("cast");
        
        let op = match (&from_type, &to_type) {
            // Integer to Integer
            (IrType::I64, IrType::I32) | (IrType::I64, IrType::I16) | (IrType::I64, IrType::I8) => CastOp::Trunc,
            (IrType::I32, IrType::I64) | (IrType::I16, IrType::I64) | (IrType::I8, IrType::I64) => CastOp::SExt,
            
            // Float to Float
            (IrType::Double, IrType::Float) => CastOp::FPTrunc,
            (IrType::Float, IrType::Double) => CastOp::FPExt,
            
            // Integer to Float
            (IrType::I64, IrType::Double) | (IrType::I64, IrType::Float) | 
            (IrType::I32, IrType::Double) | (IrType::I32, IrType::Float) => CastOp::SIToFP,
            
            // Float to Integer
            (IrType::Double, IrType::I64) | (IrType::Float, IrType::I64) |
            (IrType::Double, IrType::I32) | (IrType::Float, IrType::I32) => CastOp::FPToSI,
            
            // Pointer to Integer
            (IrType::Pointer(_), IrType::I64) => CastOp::PtrToInt,
            
            // Integer to Pointer (often unsafe)
            (IrType::I64, IrType::Pointer(_)) => CastOp::IntToPtr,
            
            // Pointer to Pointer
            (IrType::Pointer(_), IrType::Pointer(_)) => CastOp::BitCast,
            
            _ => CastOp::BitCast, // Default for other cases
        };
        
        func.add_instruction(IrInstruction::Cast {
            dest: dest.clone(),
            op,
            val: val.clone(),
            to_ty: to_type.clone(),
        });
        
        IrValue::LocalVar(dest, to_type)
    }

    /// Generate IR for field access
    fn generate_field_access(&mut self, expr: &crate::ast::FieldAccess, func: &mut IrFunction) -> IrValue {
        let object = self.generate_expression(expr.object.as_ref(), func);
        
        // We need to know the type of the object to find field index
        let obj_type = object.get_type();
        
        // Handle pointer to struct and handle double indirection (parameters)
        let (name, fields) = match obj_type {
            IrType::Struct(name, fields) => (name.clone(), fields.clone()),
            IrType::Pointer(inner) => {
                match inner.as_ref() {
                    IrType::Struct(name, fields) => (name.clone(), fields.clone()),
                    IrType::Pointer(inner2) => {
                        if let IrType::Struct(_, _) = inner2.as_ref() {
                            // Load parent pointer first
                            let actual_ptr_name = self.unique_name("struct_ptr");
                            func.add_instruction(IrInstruction::Load {
                                dest: actual_ptr_name.clone(),
                                ty: inner2.as_ref().clone().pointer_to(),
                                ptr: object.clone(),
                                align: Some(8),
                            });
                            // Now we need a new object value to work with
                            let new_object = IrValue::LocalVar(actual_ptr_name, inner2.as_ref().clone().pointer_to());
                            return self.generate_field_access_with_obj(expr, &new_object, inner2.as_ref(), func);
                        }
                        return IrValue::Int(0, IrType::I64);
                    }
                    _ => return IrValue::Int(0, IrType::I64),
                }
            },
            _ => return IrValue::Int(0, IrType::I64),
        };

        self.generate_field_access_with_obj(expr, &object, &IrType::Struct(name, fields), func)
    }

    /// Helper to generate field access once object and struct type are resolved
    fn generate_field_access_with_obj(&mut self, expr: &crate::ast::FieldAccess, object: &IrValue, struct_ty: &IrType, func: &mut IrFunction) -> IrValue {
        if let IrType::Struct(name, fields) = struct_ty {
            let field_info = self.struct_defs.get(name).cloned();
            if let Some(field_info) = field_info {
                if let Some(index) = field_info.iter().position(|(f, _)| f == &expr.field.value) {
                    let dest = self.unique_name("field_ptr");
                    let field_type = field_info[index].1.clone();
                    
                    func.add_instruction(IrInstruction::GetElementPtr {
                        dest: dest.clone(),
                        ty: IrType::Struct(name.clone(), fields.clone()),
                        ptr: object.clone(),
                        indices: vec![
                            IrValue::Int(0, IrType::I32),
                            IrValue::Int(index as i64, IrType::I32),
                        ],
                    });
                    
                    // Return the loaded value
                    let load_dest = self.unique_name("field_val");
                    func.add_instruction(IrInstruction::Load {
                        dest: load_dest.clone(),
                        ty: field_type.clone(),
                        ptr: IrValue::LocalVar(dest, IrType::Pointer(Box::new(field_type.clone()))),
                        align: Some(8),
                    });
                    return IrValue::LocalVar(load_dest, field_type);
                }
            }
        }
        IrValue::Int(0, IrType::I64)
    }

    /// Generate IR for struct literal
    fn generate_struct_literal(&mut self, expr: &crate::ast::StructLiteral, target: Option<IrValue>, func: &mut IrFunction) -> IrValue {
        let struct_name = expr.struct_type.value.clone();
        let fields = self.struct_defs.get(&struct_name)
            .map(|f| f.iter().map(|(_, t)| t.clone()).collect())
            .unwrap_or_default();
        let ir_type = IrType::Struct(struct_name.clone(), fields);
        
        // Use provided target or allocate space for the struct
        let (alloc_ptr, _is_new) = if let Some(t) = target {
            (t, false)
        } else {
            let alloc_name = self.unique_name("struct_lit");
            let p = IrValue::LocalVar(alloc_name.clone(), IrType::Pointer(Box::new(ir_type.clone())));
            
            func.add_instruction(IrInstruction::Alloca {
                name: alloc_name,
                ty: ir_type.clone(),
                align: Some(8),
            });
            (p, true)
        };
        
        // Initialize fields
        let field_info = self.struct_defs.get(&struct_name).cloned();
        if let Some(field_info) = field_info {
            for field in &expr.fields {
                let field_name = &field.name.value;
                if let Some(index) = field_info.iter().position(|(f, _)| f == field_name) {
                    let value = self.generate_expression(field.value.as_ref(), func);
                    let field_ptr_name = self.unique_name("field_ptr");
                    
                    func.add_instruction(IrInstruction::GetElementPtr {
                        dest: field_ptr_name.clone(),
                        ty: ir_type.clone(),
                        ptr: alloc_ptr.clone(),
                        indices: vec![
                            IrValue::Int(0, IrType::I32),
                            IrValue::Int(index as i64, IrType::I32),
                        ],
                    });
                    
                    func.add_instruction(IrInstruction::Store {
                        val: value,
                        ptr: IrValue::LocalVar(field_ptr_name, IrType::Pointer(Box::new(field_info[index].1.clone()))),
                        align: Some(8),
                    });
                }
            }
        }
        
        alloc_ptr
    }

    /// Generate IR for call expression
    fn generate_call_expression(&mut self, expr: &CallExpression, func: &mut IrFunction) -> IrValue {
        let func_name = if let Some(ident) = expr.function.as_any().downcast_ref::<Identifier>() {
            ident.value.clone()
        } else {
            "unknown".to_string()
        };
        
        // Handle builtin functions
        match func_name.as_str() {
            "اطبع" | "print" => {
                let mut args = Vec::new();
                for arg in &expr.arguments {
                    let val = self.generate_expression(arg.as_ref(), func);
                    let ty = val.get_type();
                    args.push((ty, val));
                }
                
                if let Some((ty, _)) = args.first() {
                    let builtin = match ty {
                        IrType::I32 => "print_i32",
                        IrType::I64 => "print_i64",
                        IrType::Float => "print_float",
                        IrType::Pointer(_) => "print_ptr",
                        _ => "print_val",
                    };
                    
                    func.add_instruction(IrInstruction::Call {
                        dest: None,
                        func: builtin.to_string(),
                        args,
                        ret_type: IrType::Void,
                    });
                }
                
                IrValue::Int(0, IrType::I64)
            }
            _ => {
                let mut args = Vec::new();
                for arg in &expr.arguments {
                    let val = self.generate_expression(arg.as_ref(), func);
                    let ty = val.get_type();
                    args.push((ty, val));
                }
                
                let ret_type = self.function_types.get(&func_name).map(|(_, r)| r.clone()).unwrap_or(IrType::I64);
                let dest = self.unique_name("call");
                
                func.add_instruction(IrInstruction::Call {
                    dest: Some(dest.clone()),
                    func: func_name.to_string(),
                    args,
                    ret_type: ret_type.clone(),
                });
                
                IrValue::LocalVar(dest, ret_type)
            }
        }
    }

    /// Generate IR for index expression
    fn generate_index_expression(&mut self, expr: &crate::ast::IndexExpression, func: &mut IrFunction) -> IrValue {
        // Generate the array expression
        let arr_val = self.generate_expression(expr.left.as_ref(), func);
        let arr_type = arr_val.get_type();
        
        // Generate the index expression
        let idx_val = self.generate_expression(expr.index.as_ref(), func);
        
        // Get the element type from the array type
        let elem_type: IrType = match &arr_type {
            IrType::Pointer(inner) => match inner.as_ref() {
                IrType::Array(ty, _) => ty.as_ref().clone(),
                _ => IrType::I64,
            },
            IrType::Array(ty, _) => ty.as_ref().clone(),
            _ => IrType::I64,
        };
        
        // Bounds checking
        let array_len = match &arr_type {
            IrType::Array(_, len) => *len as i64,
            IrType::Pointer(inner) => match inner.as_ref() {
                IrType::Array(_, len) => *len as i64,
                _ => -1,
            },
            _ => -1, // Unknown or dynamic (TODO: handle dynamic size)
        };

        if array_len >= 0 {
            let in_bounds_cmp = self.unique_name("in_bounds");
            let is_negative_cmp = self.unique_name("is_negative");
            let valid_index_cmp = self.unique_name("valid_index");
            
            // Check index < array_len
            func.add_instruction(IrInstruction::Cmp {
                dest: in_bounds_cmp.clone(),
                op: CmpOp::Slt,
                ty: IrType::I64,
                lhs: idx_val.clone(),
                rhs: IrValue::Int(array_len, IrType::I64),
            });

            // Check index >= 0
            func.add_instruction(IrInstruction::Cmp {
                dest: is_negative_cmp.clone(),
                op: CmpOp::Sge,
                ty: IrType::I64,
                lhs: idx_val.clone(),
                rhs: IrValue::Int(0, IrType::I64),
            });

            // combined: (index < len) AND (index >= 0)
            func.add_instruction(IrInstruction::Binary {
                dest: valid_index_cmp.clone(),
                op: BinOp::And,
                lhs: IrValue::LocalVar(in_bounds_cmp, IrType::I1),
                rhs: IrValue::LocalVar(is_negative_cmp, IrType::I1),
            });

            let out_of_bounds_block = self.unique_name("out_of_bounds");
            let in_bounds_block = self.unique_name("in_bounds_cont");

            func.set_terminator(IrInstruction::CondBr {
                cond: IrValue::LocalVar(valid_index_cmp, IrType::I1),
                true_block: in_bounds_block.clone(),
                false_block: out_of_bounds_block.clone(),
            });

            // Out of bounds path
            func.create_block(&out_of_bounds_block);
            func.set_block(&out_of_bounds_block);
            func.add_instruction(IrInstruction::Call {
                dest: None,
                func: "panic_bounds_check".to_string(),
                args: vec![
                    (IrType::I64, idx_val.clone()),
                    (IrType::I64, IrValue::Int(array_len, IrType::I64)),
                ],
                ret_type: IrType::Void,
            });
            func.set_terminator(IrInstruction::Unreachable);

            // In bounds path
            func.create_block(&in_bounds_block);
            func.set_block(&in_bounds_block);
        }

        let base_type = match &arr_type {
            IrType::Pointer(inner) => match inner.as_ref() {
                IrType::Array(..) => inner.as_ref().clone(),
                _ => arr_type.clone(),
            },
            _ => arr_type.clone(),
        };

        // Get element pointer using GEP
        let elem_ptr_name = self.unique_name("elem_ptr");
        func.add_instruction(IrInstruction::GetElementPtr {
            dest: elem_ptr_name.clone(),
            ty: base_type,
            ptr: arr_val.clone(),
            indices: vec![IrValue::Int(0, IrType::I32), idx_val],
        });
        
        // Load the element value
        let loaded_name = self.unique_name("load_elem");
        func.add_instruction(IrInstruction::Load {
            dest: loaded_name.clone(),
            ty: elem_type.clone(),
            ptr: IrValue::LocalVar(elem_ptr_name, IrType::Pointer(Box::new(elem_type.clone()))),
            align: Some(8),
        });
        
        IrValue::LocalVar(loaded_name, elem_type)
    }

    /// Generate IR for array literal
    fn generate_array_literal(&mut self, expr: &crate::ast::ArrayLiteral, func: &mut IrFunction) -> IrValue {
        if expr.elements.is_empty() {
            // Empty array of type I64 by default
            let arr_type = IrType::Array(Box::new(IrType::I64), 0);
            let ptr_name = self.unique_name("empty_arr");
            func.add_instruction(IrInstruction::Alloca {
                name: ptr_name.clone(),
                ty: arr_type.clone(),
                align: Some(8),
            });
            return IrValue::LocalVar(ptr_name, IrType::Pointer(Box::new(arr_type)));
        }

        // Generate the first element to know the type
        let first_val = self.generate_expression(expr.elements[0].as_ref(), func);
        let elem_type = first_val.get_type();
        let len = expr.elements.len() as usize;

        // Allocate array
        let arr_type = IrType::Array(Box::new(elem_type.clone()), len);
        let alloc_name = self.unique_name("arr");
        let arr_ptr = IrValue::LocalVar(alloc_name.clone(), IrType::Pointer(Box::new(arr_type.clone())));

        func.add_instruction(IrInstruction::Alloca {
            name: alloc_name,
            ty: arr_type.clone(),
            align: Some(8),
        });

        // Store first element
        let first_elem_ptr = self.unique_name("arr_elem");
        func.add_instruction(IrInstruction::GetElementPtr {
            dest: first_elem_ptr.clone(),
            ty: arr_type.clone(),
            ptr: arr_ptr.clone(),
            indices: vec![IrValue::Int(0, IrType::I32), IrValue::Int(0, IrType::I32)],
        });

        func.add_instruction(IrInstruction::Store {
            val: first_val,
            ptr: IrValue::LocalVar(first_elem_ptr, IrType::Pointer(Box::new(elem_type.clone()))),
            align: Some(8),
        });

        // Generate and store remaining elements
        for i in 1..len {
            let val = self.generate_expression(expr.elements[i].as_ref(), func);
            let elem_ptr = self.unique_name("arr_elem");
            
            func.add_instruction(IrInstruction::GetElementPtr {
                dest: elem_ptr.clone(),
                ty: arr_type.clone(),
                ptr: arr_ptr.clone(),
                indices: vec![IrValue::Int(0, IrType::I32), IrValue::Int(i as i64, IrType::I32)],
            });
            
            func.add_instruction(IrInstruction::Store {
                val,
                ptr: IrValue::LocalVar(elem_ptr, IrType::Pointer(Box::new(elem_type.clone()))),
                align: Some(8),
            });
        }

        arr_ptr
    }

    /// Get the generated IR code
    pub fn generate_ir(&self) -> String {
        self.generator.generate()
    }
}

/// Generate IR from a program
pub fn generate_ir_from_program(program: &Program, module_name: &str, analyzer: Option<&mut SemanticAnalyzer>) -> String {
    let mut generator = AstToIrGenerator::new(module_name);
    
    // Load inferred types from analyzer if available
    if let Some(analyzer) = analyzer {
        // First, resolve all function types
        let keys: Vec<String> = analyzer.defined_functions.keys().cloned().collect();
        for name in keys {
            if let Some((params, ret)) = analyzer.defined_functions.get(&name).cloned() {
                let resolved_params: Vec<IrType> = params.iter()
                    .map(|p| generator.shahin_type_to_ir_type(&analyzer.resolve_type(p.clone())))
                    .collect();
                let resolved_ret = generator.shahin_type_to_ir_type(&analyzer.resolve_type(ret));
                generator.function_types.insert(name, (resolved_params, resolved_ret));
            }
        }
        
        // Resolve all struct types
        let struct_names: Vec<String> = analyzer.structs.keys().cloned().collect();
        for name in struct_names {
            if let Some(fields) = analyzer.structs.get(&name).cloned() {
                let mut ir_fields = Vec::new();
                let mut fields_meta = Vec::new();
                for (f_name, f_type) in fields {
                    let ir_type = generator.shahin_type_to_ir_type(&analyzer.resolve_type(f_type));
                    ir_fields.push(ir_type.clone());
                    fields_meta.push((f_name.clone(), ir_type));
                }
                generator.struct_defs.insert(name.clone(), fields_meta);
                generator.generator.add_type(&name, IrType::Struct(name.clone(), ir_fields));
            }
        }
    }

    generator.generate(program)
}
