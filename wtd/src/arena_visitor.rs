//! Visitor pattern for the arena-based AST (`Arena<Node>`).
//!
//! The `ArenaVisitor` trait dispatches on `Node` variant. Default impls
//! recurse into children. Override specific methods for custom behavior.
//!
//! # Example
//! ```ignore
//! struct Counter { count: usize }
//! impl ArenaVisitor for Counter {
//!     type Output = ();
//!     fn visit_default(&mut self, arena: &Arena<Node>, _id: NodeId) {
//!         self.count += 1;
//!     }
//! }
//! ```

use crate::ast_arena::{ConditionalBranch, ConditionalBranchKind, LoopKind, Node};
use crate::intern::{Arena, NodeId, SymbolId};

/// Result of walking a node's children.
/// Controls whether traversal continues or stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkControl {
    Continue,
    Stop,
}

impl WalkControl {
    pub fn is_continue(self) -> bool {
        matches!(self, WalkControl::Continue)
    }
}

/// Visitor trait for the arena-based AST.
///
/// Override `visit_default` to handle every node type uniformly.
/// Override specific `visit_*` methods for targeted handling.
pub trait ArenaVisitor {
    type Output: Default;

    /// Called for every node before visiting children.
    /// Returns `WalkControl` to continue or stop traversal.
    fn visit_node(&mut self, arena: &Arena<Node>, id: NodeId) -> (Self::Output, WalkControl) {
        let node = arena.get(id);
        match node {
            Node::Program { statements, .. } => self.visit_program(arena, id, statements),
            Node::ExpressionStatement { expression, .. } => {
                self.visit_expression_statement(arena, id, *expression)
            }
            Node::LetStatement {
                name,
                value,
                mutable,
                type_annotation,
                ..
            } => self.visit_let_statement(arena, id, *name, *value, *mutable, *type_annotation),
            Node::ConstStatement { name, value, .. } => {
                self.visit_const_statement(arena, id, *name, *value)
            }
            Node::ReturnStatement { value, .. } => self.visit_return_statement(arena, id, *value),
            Node::BlockStatement { statements, .. } => {
                self.visit_block_statement(arena, id, statements)
            }
            Node::UnsafeBlockStatement { body, .. } => {
                self.visit_unsafe_block_statement(arena, id, *body)
            }
            Node::IfStatement {
                condition,
                consequence,
                alternative,
                ..
            } => self.visit_if_statement(arena, id, *condition, *consequence, *alternative),
            Node::WhileStatement {
                condition, body, ..
            } => self.visit_while_statement(arena, id, *condition, *body),
            Node::ForStatement {
                variable,
                iterable,
                end,
                body,
                ..
            } => self.visit_for_statement(arena, id, *variable, *iterable, *end, *body),
            Node::CStyleForStatement {
                init,
                condition,
                update,
                body,
                ..
            } => self.visit_c_style_for_statement(arena, id, *init, *condition, *update, *body),
            Node::BreakStatement { .. } => self.visit_break_statement(arena, id),
            Node::ContinueStatement { .. } => self.visit_continue_statement(arena, id),
            Node::SwitchStatement {
                discriminant,
                arms,
                default,
                ..
            } => self.visit_switch_statement(arena, id, *discriminant, arms, *default),
            Node::SwitchArm { value, body, .. } => self.visit_switch_arm(arena, id, *value, *body),
            Node::ImportStatement {
                module_path, alias, ..
            } => self.visit_import_statement(arena, id, module_path, *alias),
            Node::ExternStatement {
                name,
                params,
                return_type,
                ..
            } => self.visit_extern_statement(arena, id, *name, params, *return_type),
            Node::Identifier { name, .. } => self.visit_identifier(arena, id, *name),
            Node::NumberLiteral { value, .. } => self.visit_number_literal(arena, id, *value),
            Node::FloatLiteral { value, .. } => self.visit_float_literal(arena, id, *value),
            Node::StringLiteral { value, .. } => self.visit_string_literal(arena, id, *value),
            Node::CharLiteral { value, .. } => self.visit_char_literal(arena, id, *value),
            Node::BoolLiteral { value, .. } => self.visit_bool_literal(arena, id, *value),
            Node::PrefixExpression {
                operator, right, ..
            } => self.visit_prefix_expression(arena, id, *operator, *right),
            Node::CastExpression {
                expression,
                target_type,
                is_unsafe,
                ..
            } => self.visit_cast_expression(arena, id, *expression, *target_type, *is_unsafe),
            Node::InfixExpression {
                left,
                operator,
                right,
                ..
            } => self.visit_infix_expression(arena, id, *left, *operator, *right),
            Node::CallExpression {
                function,
                arguments,
                generic_args,
                ..
            } => self.visit_call_expression(arena, id, *function, arguments, generic_args),
            Node::IndexExpression { left, index, .. } => {
                self.visit_index_expression(arena, id, *left, *index)
            }
            Node::ArrayLiteral { elements, .. } => self.visit_array_literal(arena, id, elements),
            Node::MapLiteral { pairs, .. } => self.visit_map_literal(arena, id, pairs),
            Node::FunctionLiteral {
                params,
                body,
                return_type,
                ..
            } => self.visit_function_literal(arena, id, params, *body, *return_type),
            Node::IfExpression {
                condition,
                consequence,
                alternative,
                ..
            } => self.visit_if_expression(arena, id, *condition, *consequence, *alternative),
            Node::MatchExpression { value, arms, .. } => {
                self.visit_match_expression(arena, id, *value, arms)
            }
            Node::ConditionalExpression {
                discriminant,
                branches,
                default,
                ..
            } => self.visit_conditional_expression(arena, id, *discriminant, branches, *default),
            Node::LoopExpression { kind, body, .. } => {
                self.visit_loop_expression(arena, id, kind.clone(), *body)
            }
            Node::StructLiteral { name, fields, .. } => {
                self.visit_struct_literal(arena, id, *name, fields)
            }
            Node::FieldAccess { object, field, .. } => {
                self.visit_field_access(arena, id, *object, *field)
            }
            Node::MethodCall {
                object,
                method,
                arguments,
                ..
            } => self.visit_method_call(arena, id, *object, *method, arguments),
            Node::StructFieldValue { name, value, .. } => {
                self.visit_struct_field_value(arena, id, *name, *value)
            }
            Node::ReferenceExpression {
                target, mutable, ..
            } => self.visit_reference_expression(arena, id, *target, *mutable),
            Node::DereferenceExpression { target, .. } => {
                self.visit_dereference_expression(arena, id, *target)
            }
            Node::OptionalValue { inner, .. } => self.visit_optional_value(arena, id, *inner),
            Node::FunctionDeclaration {
                name,
                params,
                return_type,
                body,
                is_public,
                is_async,
                generics,
                ..
            } => self.visit_function_declaration(
                arena,
                id,
                *name,
                params,
                *return_type,
                *body,
                *is_public,
                *is_async,
                generics,
            ),
            Node::StructDeclaration {
                name,
                fields,
                is_public,
                generics,
                ..
            } => self.visit_struct_declaration(arena, id, *name, fields, *is_public, generics),
            Node::EnumDeclaration {
                name,
                variants,
                is_public,
                generics,
                ..
            } => self.visit_enum_declaration(arena, id, *name, variants, *is_public, generics),
            Node::TraitDeclaration {
                name,
                methods,
                associated_types,
                bounds,
                is_public,
                ..
            } => self.visit_trait_declaration(
                arena,
                id,
                *name,
                methods,
                associated_types,
                bounds,
                *is_public,
            ),
            Node::ImplDeclaration {
                type_name,
                trait_name,
                generics,
                target_pattern,
                methods,
                associated_types,
                is_public,
                ..
            } => self.visit_impl_declaration(
                arena,
                id,
                *type_name,
                *trait_name,
                generics,
                *target_pattern,
                methods,
                associated_types,
                *is_public,
            ),
            Node::TypeAliasDeclaration {
                name,
                underlying,
                is_public,
                ..
            } => self.visit_type_alias_declaration(arena, id, *name, *underlying, *is_public),
            Node::PatternIdentifier { name, .. } => self.visit_pattern_identifier(arena, id, *name),
            Node::PatternLiteral { value, .. } => self.visit_pattern_literal(arena, id, *value),
            Node::PatternWildcard { .. } => self.visit_pattern_wildcard(arena, id),
            Node::PatternStruct {
                name, fields, rest, ..
            } => self.visit_pattern_struct(arena, id, *name, fields, *rest),
            Node::PatternEnum {
                name,
                variant,
                args,
                ..
            } => self.visit_pattern_enum(arena, id, *name, *variant, args),
            Node::PatternOr { patterns, .. } => self.visit_pattern_or(arena, id, patterns),
            Node::PatternRange { low, high, .. } => {
                self.visit_pattern_range(arena, id, *low, *high)
            }
            Node::FunctionParameter {
                name,
                type_annotation,
                mutable,
                ..
            } => self.visit_function_parameter(arena, id, *name, *type_annotation, *mutable),
            Node::StructField {
                name,
                type_annotation,
                is_public,
                ..
            } => self.visit_struct_field(arena, id, *name, *type_annotation, *is_public),
            Node::EnumVariant { name, fields, .. } => {
                self.visit_enum_variant(arena, id, *name, fields)
            }
            Node::TraitMethod {
                name,
                params,
                return_type,
                default_body,
                is_async,
                ..
            } => self.visit_trait_method(
                arena,
                id,
                *name,
                params,
                *return_type,
                *default_body,
                *is_async,
            ),
            Node::TraitAssociatedType {
                name,
                bounds,
                underlying_type,
                ..
            } => self.visit_trait_associated_type(arena, id, *name, bounds, *underlying_type),
            Node::MatchArm {
                pattern,
                guard,
                body,
                ..
            } => self.visit_match_arm(arena, id, *pattern, *guard, *body),
            Node::TypeAnnotation { name, params, .. } => {
                self.visit_type_annotation(arena, id, *name, params)
            }
            Node::WhereClause { bounds, .. } => self.visit_where_clause(arena, id, bounds),
            Node::WhereBound {
                type_param,
                trait_name,
                ..
            } => self.visit_where_bound(arena, id, *type_param, *trait_name),
            Node::GenericParam {
                name,
                bounds,
                const_type,
                ..
            } => self.visit_generic_param(arena, id, *name, bounds, *const_type),
        }
    }

    // ── Default implementations ──────────────────────────────────
    // These call `visit_default` which just returns `T::default()`.
    // Override any of them for custom behavior.

    fn visit_program(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &stmt in statements {
            self.visit_node(arena, stmt);
        }
        self.visit_default(arena, id)
    }
    fn visit_expression_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        expression: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, expression);
        self.visit_default(arena, id)
    }
    fn visit_let_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        value: NodeId,
        _mutable: bool,
        type_annotation: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        if let Some(ta) = type_annotation {
            self.visit_node(arena, ta);
        }
        self.visit_node(arena, value);
        self.visit_default(arena, id)
    }
    fn visit_const_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        value: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, value);
        self.visit_default(arena, id)
    }
    fn visit_return_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        if let Some(v) = value {
            self.visit_node(arena, v);
        }
        self.visit_default(arena, id)
    }
    fn visit_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &s in statements {
            if !self.visit_node(arena, s).1.is_continue() {
                break;
            }
        }
        self.visit_default(arena, id)
    }
    fn visit_unsafe_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_if_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, condition);
        self.visit_node(arena, consequence);
        if let Some(a) = alternative {
            self.visit_node(arena, a);
        }
        self.visit_default(arena, id)
    }
    fn visit_while_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, condition);
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_for_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        variable: NodeId,
        iterable: NodeId,
        end: NodeId,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, variable);
        self.visit_node(arena, iterable);
        self.visit_node(arena, end);
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_c_style_for_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        init: Option<NodeId>,
        condition: Option<NodeId>,
        update: Option<NodeId>,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        if let Some(i) = init {
            self.visit_node(arena, i);
        }
        if let Some(c) = condition {
            self.visit_node(arena, c);
        }
        if let Some(u) = update {
            self.visit_node(arena, u);
        }
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_break_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_continue_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_switch_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        discriminant: NodeId,
        arms: &[NodeId],
        default: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, discriminant);
        for &a in arms {
            self.visit_node(arena, a);
        }
        if let Some(d) = default {
            self.visit_node(arena, d);
        }
        self.visit_default(arena, id)
    }
    fn visit_switch_arm(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, value);
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_import_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _module_path: &[SymbolId],
        _alias: Option<SymbolId>,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_extern_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        params: &[NodeId],
        _return_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_default(arena, id)
    }
    fn visit_identifier(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_number_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _value: i64,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_float_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _value: f64,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_string_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _value: SymbolId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_char_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _value: char,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_bool_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _value: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_prefix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _operator: SymbolId,
        right: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, right);
        self.visit_default(arena, id)
    }
    fn visit_cast_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        expression: NodeId,
        target_type: NodeId,
        _is_unsafe: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, expression);
        self.visit_node(arena, target_type);
        self.visit_default(arena, id)
    }
    fn visit_infix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        _operator: SymbolId,
        right: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, left);
        self.visit_node(arena, right);
        self.visit_default(arena, id)
    }
    fn visit_call_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        function: NodeId,
        arguments: &[NodeId],
        generic_args: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, function);
        for &a in arguments {
            self.visit_node(arena, a);
        }
        for &ga in generic_args {
            self.visit_node(arena, ga);
        }
        self.visit_default(arena, id)
    }
    fn visit_index_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        index: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, left);
        self.visit_node(arena, index);
        self.visit_default(arena, id)
    }
    fn visit_array_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        elements: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &e in elements {
            self.visit_node(arena, e);
        }
        self.visit_default(arena, id)
    }
    fn visit_map_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        pairs: &[(NodeId, NodeId)],
    ) -> (Self::Output, WalkControl) {
        for &(k, v) in pairs {
            self.visit_node(arena, k);
            self.visit_node(arena, v);
        }
        self.visit_default(arena, id)
    }
    fn visit_function_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        params: &[NodeId],
        body: NodeId,
        _return_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_if_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, condition);
        self.visit_node(arena, consequence);
        if let Some(a) = alternative {
            self.visit_node(arena, a);
        }
        self.visit_default(arena, id)
    }
    fn visit_match_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
        arms: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, value);
        for &a in arms {
            self.visit_node(arena, a);
        }
        self.visit_default(arena, id)
    }

    fn visit_conditional_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        discriminant: Option<NodeId>,
        branches: &[ConditionalBranch],
        default: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        if let Some(d) = discriminant {
            let _ = self.visit_node(arena, d);
        }
        for branch in branches {
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => {
                    let _ = self.visit_node(arena, *c);
                }
                ConditionalBranchKind::IfLet(_, val) => {
                    let _ = self.visit_node(arena, *val);
                }
                ConditionalBranchKind::Pattern(p) => {
                    let _ = self.visit_node(arena, *p);
                }
                ConditionalBranchKind::SwitchValue(v) => {
                    let _ = self.visit_node(arena, *v);
                }
                ConditionalBranchKind::Default => {}
            }
            let _ = self.visit_node(arena, branch.consequence);
        }
        if let Some(d) = default {
            let _ = self.visit_node(arena, d);
        }
        self.visit_default(arena, id)
    }

    fn visit_loop_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        kind: LoopKind,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        match kind {
            LoopKind::While(cond) => {
                let _ = self.visit_node(arena, cond);
            }
            LoopKind::Repeat(count) => {
                let _ = self.visit_node(arena, count);
            }
            LoopKind::For(var, iter) => {
                let _ = self.visit_node(arena, var);
                let _ = self.visit_node(arena, iter);
            }
            LoopKind::Loop => {}
        }
        let _ = self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_struct_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        fields: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &f in fields {
            self.visit_node(arena, f);
        }
        self.visit_default(arena, id)
    }
    fn visit_field_access(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        _field: SymbolId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, object);
        self.visit_default(arena, id)
    }
    fn visit_method_call(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        _method: SymbolId,
        arguments: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, object);
        for &a in arguments {
            self.visit_node(arena, a);
        }
        self.visit_default(arena, id)
    }
    fn visit_struct_field_value(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        value: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, value);
        self.visit_default(arena, id)
    }
    fn visit_reference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
        _mutable: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, target);
        self.visit_default(arena, id)
    }
    fn visit_dereference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, target);
        self.visit_default(arena, id)
    }
    fn visit_optional_value(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        inner: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        if let Some(inner) = inner {
            self.visit_node(arena, inner);
        }
        self.visit_default(arena, id)
    }
    fn visit_function_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        params: &[NodeId],
        _return_type: Option<NodeId>,
        body: NodeId,
        _is_public: bool,
        _is_async: bool,
        _generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_struct_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        fields: &[NodeId],
        _is_public: bool,
        _generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &f in fields {
            self.visit_node(arena, f);
        }
        self.visit_default(arena, id)
    }
    fn visit_enum_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        variants: &[NodeId],
        _is_public: bool,
        _generics: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &v in variants {
            self.visit_node(arena, v);
        }
        self.visit_default(arena, id)
    }
    fn visit_trait_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        methods: &[NodeId],
        associated_types: &[NodeId],
        bounds: &[NodeId],
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        for &m in methods {
            self.visit_node(arena, m);
        }
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        for &b in bounds {
            self.visit_node(arena, b);
        }
        self.visit_default(arena, id)
    }
    fn visit_impl_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        type_name: NodeId,
        _trait_name: Option<NodeId>,
        _generics: &[NodeId],
        _target_pattern: Option<SymbolId>,
        methods: &[NodeId],
        associated_types: &[NodeId],
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, type_name);
        for &m in methods {
            self.visit_node(arena, m);
        }
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        self.visit_default(arena, id)
    }
    fn visit_type_alias_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        underlying: NodeId,
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, underlying);
        self.visit_default(arena, id)
    }
    fn visit_pattern_identifier(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_pattern_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, value);
        self.visit_default(arena, id)
    }
    fn visit_pattern_wildcard(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_pattern_struct(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        fields: &[(SymbolId, NodeId)],
        _rest: bool,
    ) -> (Self::Output, WalkControl) {
        for &(_, v) in fields {
            self.visit_node(arena, v);
        }
        self.visit_default(arena, id)
    }
    fn visit_pattern_enum(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        _variant: SymbolId,
        args: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &a in args {
            self.visit_node(arena, a);
        }
        self.visit_default(arena, id)
    }
    fn visit_pattern_or(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        patterns: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &p in patterns {
            self.visit_node(arena, p);
        }
        self.visit_default(arena, id)
    }
    fn visit_pattern_range(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        low: NodeId,
        high: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, low);
        self.visit_node(arena, high);
        self.visit_default(arena, id)
    }
    fn visit_function_parameter(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        type_annotation: Option<NodeId>,
        _mutable: bool,
    ) -> (Self::Output, WalkControl) {
        if let Some(t) = type_annotation {
            self.visit_node(arena, t);
        }
        self.visit_default(arena, id)
    }
    fn visit_struct_field(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        type_annotation: NodeId,
        _is_public: bool,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, type_annotation);
        self.visit_default(arena, id)
    }
    fn visit_enum_variant(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        fields: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &f in fields {
            self.visit_node(arena, f);
        }
        self.visit_default(arena, id)
    }
    fn visit_trait_method(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        params: &[NodeId],
        _return_type: Option<NodeId>,
        default_body: Option<NodeId>,
        _is_async: bool,
    ) -> (Self::Output, WalkControl) {
        for &p in params {
            self.visit_node(arena, p);
        }
        if let Some(b) = default_body {
            self.visit_node(arena, b);
        }
        self.visit_default(arena, id)
    }
    fn visit_trait_associated_type(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        bounds: &[NodeId],
        underlying_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        for &b in bounds {
            self.visit_node(arena, b);
        }
        if let Some(ut) = underlying_type {
            self.visit_node(arena, ut);
        }
        self.visit_default(arena, id)
    }
    fn visit_match_arm(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        pattern: NodeId,
        _guard: Option<NodeId>,
        body: NodeId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, pattern);
        self.visit_node(arena, body);
        self.visit_default(arena, id)
    }
    fn visit_type_annotation(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        _params: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        self.visit_default(arena, id)
    }
    fn visit_where_clause(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        bounds: &[NodeId],
    ) -> (Self::Output, WalkControl) {
        for &b in bounds {
            self.visit_node(arena, b);
        }
        self.visit_default(arena, id)
    }
    fn visit_where_bound(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        type_param: NodeId,
        _trait_name: SymbolId,
    ) -> (Self::Output, WalkControl) {
        self.visit_node(arena, type_param);
        self.visit_default(arena, id)
    }
    fn visit_generic_param(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        bounds: &[NodeId],
        const_type: Option<NodeId>,
    ) -> (Self::Output, WalkControl) {
        for &b in bounds {
            self.visit_node(arena, b);
        }
        if let Some(ct) = const_type {
            self.visit_node(arena, ct);
        }
        self.visit_default(arena, id)
    }

    /// Default handler — called by every specialized method.
    /// Override this for global behavior (e.g., counting all nodes).
    fn visit_default(&mut self, _arena: &Arena<Node>, _id: NodeId) -> (Self::Output, WalkControl) {
        (Self::Output::default(), WalkControl::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::convert_program;
    use crate::intern::SpanTable;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::source_manager::FileId;

    struct NodeCounter {
        count: usize,
    }

    impl ArenaVisitor for NodeCounter {
        type Output = ();
        fn visit_default(&mut self, _arena: &Arena<Node>, _id: NodeId) -> ((), WalkControl) {
            self.count += 1;
            ((), WalkControl::Continue)
        }
    }

    #[test]
    fn test_visitor_counts_all_nodes() {
        let source = "دالة foo() { متغير س = 1 + 2; رجع س }";
        let lexer = Lexer::new(source);
        let mut _session = crate::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut _session, FileId::new());
        let program = parser.parse_program();
        let mut pool = crate::intern::InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&program, &mut pool, &mut spans);

        let mut counter = NodeCounter { count: 0 };
        counter.visit_node(&arena, root);
        // At least: Program, FunctionDeclaration, BlockStatement,
        //           LetStatement, InfixExpression, NumberLiteral(1),
        //           NumberLiteral(2), ReturnStatement, Identifier
        assert!(
            counter.count >= 9,
            "Expected at least 9 nodes, got {}",
            counter.count
        );
    }
}
