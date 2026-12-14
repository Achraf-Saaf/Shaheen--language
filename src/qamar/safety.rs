//! Qamar Safety & Escape Analysis
//!
//! This module implements escape analysis to determine if variables
//! can be safely allocated on the stack or must be moved to the heap.

use crate::ast::*;
use crate::semantic::EscapeStatus;
use std::collections::HashMap;

/// Status of variable usage
#[derive(Debug, Clone, Copy, PartialEq)]
enum UsageType {
    /// Local usage within scope
    #[allow(dead_code)]
    Local,
    /// Returned from function
    Return,
    /// Passed as parameter to another function
    Parameter,
    /// Stored via pointer or complex structure
    #[allow(dead_code)]
    Store,
}

/// Information about how a variable is used
#[derive(Debug, Clone)]
struct UsageInfo {
    usage_type: UsageType,
    #[allow(dead_code)]
    scope_level: usize,
}

/// Escape Analyzer - determines if variables "escape" their local scope
pub struct EscapeAnalyzer {
    /// Map of escape status for each variable
    escape_map: HashMap<String, EscapeStatus>,
    /// Current scope depth
    current_scope: usize,
    /// Track usages of variables
    usage_map: HashMap<String, Vec<UsageInfo>>,
}

impl EscapeAnalyzer {
    /// Create a new escape analyzer
    pub fn new() -> Self {
        Self {
            escape_map: HashMap::new(),
            current_scope: 0,
            usage_map: HashMap::new(),
        }
    }

    /// Reset for a new function analysis
    pub fn reset(&mut self) {
        self.escape_map.clear();
        self.usage_map.clear();
        self.current_scope = 0;
    }

    /// Analyze a variable's usage within a statement block
    pub fn analyze_variable(
        &mut self,
        var_name: &str,
        body: &[Box<dyn Statement>],
    ) -> EscapeStatus {
        for stmt in body {
            self.analyze_statement(var_name, stmt);
        }

        // Determine escape status based on usage types
        if let Some(uses) = self.usage_map.get(var_name) {
            for usage in uses {
                match usage.usage_type {
                    UsageType::Return | UsageType::Parameter | UsageType::Store => {
                        return EscapeStatus::Escapes;
                    }
                    _ => {}
                }
            }
        }

        EscapeStatus::NoEscape
    }

    /// Analyze a single statement for variable usage
    fn analyze_statement(&mut self, var_name: &str, stmt: &Box<dyn Statement>) {
        if let Some(return_stmt) = stmt.as_any().downcast_ref::<ReturnStatement>() {
            if let Some(expr) = &return_stmt.return_value {
                if self.is_variable_used_in_expression(var_name, expr) {
                    self.add_usage(var_name, UsageType::Return);
                }
            }
        } else if let Some(expr_stmt) = stmt.as_any().downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &expr_stmt.expression {
                self.analyze_expression(var_name, expr);
            }
        }
        // Note: Full support for If/While/For statements requires matching the actual AST types
        // The basic escape analysis is handled above for Return and Expression statements
    }

    /// Analyze a block of statements
    #[allow(dead_code)]
    fn analyze_block(&mut self, var_name: &str, statements: &[Box<dyn Statement>]) {
        for stmt in statements {
            self.analyze_statement(var_name, stmt);
        }
    }

    /// Analyze an expression for variable usage
    fn analyze_expression(&mut self, var_name: &str, expr: &Box<dyn Expression>) {
        if let Some(call_expr) = expr.as_any().downcast_ref::<CallExpression>() {
            for arg in &call_expr.arguments {
                if self.is_variable_used_in_expression(var_name, arg) {
                    self.add_usage(var_name, UsageType::Parameter);
                }
            }
        } else if let Some(infix_expr) = expr.as_any().downcast_ref::<InfixExpression>() {
            self.analyze_expression(var_name, &infix_expr.left);
            self.analyze_expression(var_name, &infix_expr.right);
        }
    }

    /// Check if a variable is used anywhere in an expression
    fn is_variable_used_in_expression(&self, var_name: &str, expr: &Box<dyn Expression>) -> bool {
        let any = expr.as_any();

        if let Some(ident) = any.downcast_ref::<Identifier>() {
            ident.value == var_name
        } else if let Some(infix) = any.downcast_ref::<InfixExpression>() {
            self.is_variable_used_in_expression(var_name, &infix.left)
                || self.is_variable_used_in_expression(var_name, &infix.right)
        } else if let Some(call) = any.downcast_ref::<CallExpression>() {
            call.arguments
                .iter()
                .any(|arg| self.is_variable_used_in_expression(var_name, arg))
        } else if let Some(field) = any.downcast_ref::<crate::ast::FieldAccess>() {
            self.is_variable_used_in_expression(var_name, &field.object)
        } else if let Some(index) = any.downcast_ref::<crate::ast::IndexExpression>() {
            self.is_variable_used_in_expression(var_name, &index.left)
                || self.is_variable_used_in_expression(var_name, &index.index)
        } else {
            false
        }
    }

    /// Record a usage of a variable
    fn add_usage(&mut self, var_name: &str, usage_type: UsageType) {
        self.usage_map
            .entry(var_name.to_string())
            .or_insert_with(Vec::new)
            .push(UsageInfo {
                usage_type,
                scope_level: self.current_scope,
            });
    }

    pub fn enter_scope(&mut self) {
        self.current_scope += 1;
    }

    pub fn exit_scope(&mut self) {
        if self.current_scope > 0 {
            self.current_scope -= 1;
        }
    }

    pub fn get_escape_status(&self, var_name: &str) -> EscapeStatus {
        self.escape_map
            .get(var_name)
            .copied()
            .unwrap_or(EscapeStatus::NoEscape)
    }

    pub fn set_escape_status(&mut self, var_name: &str, status: EscapeStatus) {
        self.escape_map.insert(var_name.to_string(), status);
    }
}
