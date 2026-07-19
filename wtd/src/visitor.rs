// واجهة Visitor للتنقل في AST
// Visitor Pattern for AST Traversal

use crate::ast::*;

/// Visitor trait for traversing AST - combines base visit methods
pub trait Visitor {
    // Base visits
    fn visit_program(&mut self, program: &Program);
    fn visit_statement(&mut self, stmt: &dyn Statement);
    fn visit_expression(&mut self, expr: &dyn Expression);

    // Statements
    fn visit_var_statement(&mut self, stmt: &VarStatement);
    fn visit_return_statement(&mut self, stmt: &ReturnStatement);
    fn visit_expression_statement(&mut self, stmt: &ExpressionStatement);
    fn visit_block_statement(&mut self, stmt: &BlockStatement);
    fn visit_if_statement(&mut self, stmt: &IfExpression);
    fn visit_for_statement(&mut self, stmt: &ForStatement);
    fn visit_c_for_statement(&mut self, stmt: &CForStatement);
    fn visit_while_statement(&mut self, stmt: &WhileExpression);
    fn visit_function_statement(&mut self, stmt: &FunctionStatement);
    fn visit_struct_statement(&mut self, stmt: &StructStatement);
    fn visit_enum_statement(&mut self, stmt: &EnumStatement);
    fn visit_impl_statement(&mut self, stmt: &ImplStatement);
    fn visit_extern_statement(&mut self, stmt: &ExternStatement);
    fn visit_print_statement(&mut self, stmt: &PrintStatement);
    fn visit_input_statement(&mut self, stmt: &InputStatement);
    fn visit_unsafe_block_statement(&mut self, stmt: &UnsafeBlockStatement);
    fn visit_break_statement(&mut self, stmt: &BreakStatement);
    fn visit_continue_statement(&mut self, stmt: &ContinueStatement);
    fn visit_switch_statement(&mut self, stmt: &SwitchStatement);

    // Expressions
    fn visit_identifier(&mut self, expr: &Identifier);
    fn visit_integer_literal(&mut self, expr: &IntegerLiteral);
    fn visit_float_literal(&mut self, expr: &FloatLiteral);
    fn visit_string_literal(&mut self, expr: &StringLiteral);
    fn visit_boolean_literal(&mut self, expr: &BooleanLiteral);
    fn visit_array_literal(&mut self, expr: &ArrayLiteral);
    fn visit_infix_expression(&mut self, expr: &InfixExpression);
    fn visit_prefix_expression(&mut self, expr: &PrefixExpression);
    fn visit_call_expression(&mut self, expr: &CallExpression);
    fn visit_index_expression(&mut self, expr: &IndexExpression);
    fn visit_field_access(&mut self, expr: &FieldAccess);
    fn visit_struct_literal(&mut self, expr: &StructLiteral);
    fn visit_function_literal(&mut self, expr: &FunctionLiteral);
    fn visit_method_call(&mut self, expr: &MethodCall);
    fn visit_try_catch_expression(&mut self, expr: &TryCatchExpression);
    fn visit_throw_expression(&mut self, expr: &ThrowExpression);
    fn visit_while_expression(&mut self, expr: &WhileExpression);
    fn visit_repeat_expression(&mut self, expr: &RepeatExpression);
    fn visit_match_expression(&mut self, expr: &MatchExpression);
    fn visit_block_expression(&mut self, expr: &BlockExpression);
}

/// Default implementation for Visitor trait
pub struct DefaultVisitor;

impl Visitor for DefaultVisitor {
    // Base visits
    fn visit_program(&mut self, program: &Program) {
        for stmt in &program.statements {
            self.visit_statement(stmt.as_ref());
        }
    }

    fn visit_statement(&mut self, stmt: &dyn Statement) {
        let any = stmt.as_any();

        if let Some(s) = any.downcast_ref::<VarStatement>() {
            self.visit_var_statement(s);
        } else if let Some(s) = any.downcast_ref::<ReturnStatement>() {
            self.visit_return_statement(s);
        } else if let Some(s) = any.downcast_ref::<ExpressionStatement>() {
            self.visit_expression_statement(s);
        } else if let Some(s) = any.downcast_ref::<BlockStatement>() {
            self.visit_block_statement(s);
        } else if let Some(s) = any.downcast_ref::<IfExpression>() {
            self.visit_if_statement(s);
        } else if let Some(s) = any.downcast_ref::<ForStatement>() {
            self.visit_for_statement(s);
        } else if let Some(s) = any.downcast_ref::<CForStatement>() {
            self.visit_c_for_statement(s);
        } else if let Some(s) = any.downcast_ref::<WhileExpression>() {
            self.visit_while_statement(s);
        } else if let Some(s) = any.downcast_ref::<FunctionStatement>() {
            self.visit_function_statement(s);
        } else if let Some(s) = any.downcast_ref::<StructStatement>() {
            self.visit_struct_statement(s);
        } else if let Some(s) = any.downcast_ref::<EnumStatement>() {
            self.visit_enum_statement(s);
        } else if let Some(s) = any.downcast_ref::<ImplStatement>() {
            self.visit_impl_statement(s);
        } else if let Some(s) = any.downcast_ref::<ExternStatement>() {
            self.visit_extern_statement(s);
        } else if let Some(s) = any.downcast_ref::<PrintStatement>() {
            self.visit_print_statement(s);
        } else if let Some(s) = any.downcast_ref::<InputStatement>() {
            self.visit_input_statement(s);
        } else if let Some(s) = any.downcast_ref::<UnsafeBlockStatement>() {
            self.visit_unsafe_block_statement(s);
        } else if let Some(s) = any.downcast_ref::<BreakStatement>() {
            self.visit_break_statement(s);
        } else if let Some(s) = any.downcast_ref::<ContinueStatement>() {
            self.visit_continue_statement(s);
        } else if let Some(s) = any.downcast_ref::<SwitchStatement>() {
            self.visit_switch_statement(s);
        }
    }

    fn visit_expression(&mut self, expr: &dyn Expression) {
        let any = expr.as_any();

        if let Some(e) = any.downcast_ref::<Identifier>() {
            self.visit_identifier(e);
        } else if let Some(e) = any.downcast_ref::<IntegerLiteral>() {
            self.visit_integer_literal(e);
        } else if let Some(e) = any.downcast_ref::<FloatLiteral>() {
            self.visit_float_literal(e);
        } else if let Some(e) = any.downcast_ref::<StringLiteral>() {
            self.visit_string_literal(e);
        } else if let Some(e) = any.downcast_ref::<BooleanLiteral>() {
            self.visit_boolean_literal(e);
        } else if let Some(e) = any.downcast_ref::<ArrayLiteral>() {
            self.visit_array_literal(e);
        } else if let Some(e) = any.downcast_ref::<InfixExpression>() {
            self.visit_infix_expression(e);
        } else if let Some(e) = any.downcast_ref::<PrefixExpression>() {
            self.visit_prefix_expression(e);
        } else if let Some(e) = any.downcast_ref::<CallExpression>() {
            self.visit_call_expression(e);
        } else if let Some(e) = any.downcast_ref::<IndexExpression>() {
            self.visit_index_expression(e);
        } else if let Some(e) = any.downcast_ref::<FieldAccess>() {
            self.visit_field_access(e);
        } else if let Some(e) = any.downcast_ref::<StructLiteral>() {
            self.visit_struct_literal(e);
        } else if let Some(e) = any.downcast_ref::<FunctionLiteral>() {
            self.visit_function_literal(e);
        } else if let Some(e) = any.downcast_ref::<MethodCall>() {
            self.visit_method_call(e);
        } else if let Some(e) = any.downcast_ref::<TryCatchExpression>() {
            self.visit_try_catch_expression(e);
        } else if let Some(e) = any.downcast_ref::<ThrowExpression>() {
            self.visit_throw_expression(e);
        } else if let Some(e) = any.downcast_ref::<WhileExpression>() {
            self.visit_while_expression(e);
        } else if let Some(e) = any.downcast_ref::<RepeatExpression>() {
            self.visit_repeat_expression(e);
        } else if let Some(e) = any.downcast_ref::<MatchExpression>() {
            self.visit_match_expression(e);
        } else if let Some(e) = any.downcast_ref::<BlockExpression>() {
            self.visit_block_expression(e);
        }
    }

    // Default implementations for statements
    fn visit_var_statement(&mut self, _stmt: &VarStatement) {}
    fn visit_return_statement(&mut self, _stmt: &ReturnStatement) {}
    fn visit_expression_statement(&mut self, stmt: &ExpressionStatement) {
        if let Some(expr) = &stmt.expression {
            self.visit_expression(expr.as_ref());
        }
    }
    fn visit_block_statement(&mut self, stmt: &BlockStatement) {
        for s in &stmt.statements {
            self.visit_statement(s.as_ref());
        }
    }
    fn visit_if_statement(&mut self, stmt: &IfExpression) {
        self.visit_expression(stmt.condition.as_ref());
        self.visit_statement(&stmt.consequence);
        if let Some(alt) = &stmt.alternative {
            self.visit_statement(alt.as_ref());
        }
    }
    fn visit_for_statement(&mut self, stmt: &ForStatement) {
        self.visit_expression(stmt.start.as_ref());
        self.visit_expression(stmt.end.as_ref());
        self.visit_statement(&stmt.body);
    }
    fn visit_c_for_statement(&mut self, stmt: &CForStatement) {
        if let Some(init) = &stmt.init {
            self.visit_statement(init.as_ref());
        }
        if let Some(cond) = &stmt.condition {
            self.visit_expression(cond.as_ref());
        }
        if let Some(upd) = &stmt.update {
            self.visit_expression(upd.as_ref());
        }
        self.visit_statement(&stmt.body);
    }
    fn visit_while_statement(&mut self, stmt: &WhileExpression) {
        self.visit_expression(stmt.condition.as_ref());
        self.visit_statement(&stmt.body);
    }
    fn visit_function_statement(&mut self, _stmt: &FunctionStatement) {}
    fn visit_struct_statement(&mut self, _stmt: &StructStatement) {}
    fn visit_enum_statement(&mut self, _stmt: &EnumStatement) {}
    fn visit_impl_statement(&mut self, _stmt: &ImplStatement) {}
    fn visit_extern_statement(&mut self, _stmt: &ExternStatement) {}
    fn visit_print_statement(&mut self, stmt: &PrintStatement) {
        self.visit_expression(stmt.expression.as_ref());
    }
    fn visit_input_statement(&mut self, _stmt: &InputStatement) {}
    fn visit_unsafe_block_statement(&mut self, stmt: &UnsafeBlockStatement) {
        self.visit_statement(&stmt.body);
    }
    fn visit_break_statement(&mut self, _stmt: &BreakStatement) {}
    fn visit_continue_statement(&mut self, _stmt: &ContinueStatement) {}
    fn visit_switch_statement(&mut self, stmt: &SwitchStatement) {
        self.visit_expression(stmt.discriminant.as_ref());
        for arm in &stmt.arms {
            self.visit_expression(arm.value.as_ref());
            self.visit_statement(&arm.body);
        }
        if let Some(def) = &stmt.default {
            self.visit_statement(def);
        }
    }

    // Default implementations for expressions
    fn visit_identifier(&mut self, _expr: &Identifier) {}
    fn visit_integer_literal(&mut self, _expr: &IntegerLiteral) {}
    fn visit_float_literal(&mut self, _expr: &FloatLiteral) {}
    fn visit_string_literal(&mut self, _expr: &StringLiteral) {}
    fn visit_boolean_literal(&mut self, _expr: &BooleanLiteral) {}
    fn visit_array_literal(&mut self, expr: &ArrayLiteral) {
        for e in &expr.elements {
            self.visit_expression(e.as_ref());
        }
    }
    fn visit_infix_expression(&mut self, expr: &InfixExpression) {
        self.visit_expression(expr.left.as_ref());
        self.visit_expression(expr.right.as_ref());
    }
    fn visit_prefix_expression(&mut self, expr: &PrefixExpression) {
        self.visit_expression(expr.right.as_ref());
    }
    fn visit_call_expression(&mut self, expr: &CallExpression) {
        self.visit_expression(expr.function.as_ref());
        for arg in &expr.arguments {
            self.visit_expression(arg.as_ref());
        }
    }
    fn visit_index_expression(&mut self, expr: &IndexExpression) {
        self.visit_expression(expr.left.as_ref());
        self.visit_expression(expr.index.as_ref());
    }
    fn visit_field_access(&mut self, expr: &FieldAccess) {
        self.visit_expression(expr.object.as_ref());
    }
    fn visit_struct_literal(&mut self, expr: &StructLiteral) {
        for field in &expr.fields {
            self.visit_expression(field.value.as_ref());
        }
    }
    fn visit_function_literal(&mut self, expr: &FunctionLiteral) {
        self.visit_statement(&expr.body);
    }
    fn visit_method_call(&mut self, expr: &MethodCall) {
        self.visit_expression(expr.object.as_ref());
        for arg in &expr.arguments {
            self.visit_expression(arg.as_ref());
        }
    }
    fn visit_try_catch_expression(&mut self, expr: &TryCatchExpression) {
        self.visit_statement(&expr.try_block);
        self.visit_statement(&expr.catch_block);
    }
    fn visit_throw_expression(&mut self, expr: &ThrowExpression) {
        self.visit_expression(expr.value.as_ref());
    }
    fn visit_while_expression(&mut self, expr: &WhileExpression) {
        self.visit_expression(expr.condition.as_ref());
        self.visit_statement(&expr.body);
    }
    fn visit_repeat_expression(&mut self, expr: &RepeatExpression) {
        self.visit_expression(expr.count.as_ref());
        self.visit_statement(&expr.body);
    }
    fn visit_match_expression(&mut self, expr: &MatchExpression) {
        self.visit_expression(expr.expression.as_ref());
        for arm in &expr.arms {
            self.visit_expression(&arm.pattern);
            self.visit_expression(arm.consequence.as_ref());
        }
    }
    fn visit_block_expression(&mut self, expr: &BlockExpression) {
        self.visit_statement(&expr.block);
    }
}
