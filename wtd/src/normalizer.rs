// AST Normalizer for Shahin
use crate::ast::*;

// Convert Box<dyn Expression> to Box<dyn Expression> (identity)
fn box_to_expr(e: Box<dyn Expression>) -> Box<dyn Expression> {
    e
}

// Convert BlockStatement to Box<dyn Expression>
fn block_to_expr(block: BlockStatement) -> Box<dyn Expression> {
    Box::new(BlockExpression {
        token: block.token.clone(),
        block,
    })
}

// Convert IfExpression to ConditionalExpression
fn if_to_conditional(if_expr: &IfExpression) -> ConditionalExpression {
    let mut branches = Vec::new();
    branches.push(ConditionalBranch {
        kind: ConditionalBranchKind::Condition(if_expr.condition.clone_box()),
        consequence: block_to_expr(BlockStatement {
            span: if_expr.consequence.span,
            token: if_expr.consequence.token.clone(),
            statements: if_expr
                .consequence
                .statements
                .iter()
                .map(|s| normalize_statement(s.as_ref()))
                .collect(),
        }),
    });

    let default = if_expr.alternative.as_ref().map(|alt| {
        // If alternative is IfExpression, chain it, otherwise wrap in Default
        if let Some(inner_if) = alt.as_any().downcast_ref::<IfExpression>() {
            let inner_cond = if_to_conditional(inner_if);
            box_to_expr(normalize_expression(&inner_cond))
        } else if let Some(inner_block) = alt.as_any().downcast_ref::<BlockStatement>() {
            block_to_expr(BlockStatement {
                span: inner_block.span,
                token: inner_block.token.clone(),
                statements: inner_block
                    .statements
                    .iter()
                    .map(|s| normalize_statement(s.as_ref()))
                    .collect(),
            })
        } else {
            block_to_expr(BlockStatement {
                span: if_expr.span,
                token: if_expr.token.clone(),
                statements: vec![normalize_statement(alt.as_ref())],
            })
        }
    });

    ConditionalExpression {
        span: if_expr.span,
        token: if_expr.token.clone(),
        discriminant: None,
        branches,
        default,
    }
}

// Convert IfLetExpression to ConditionalExpression
fn if_let_to_conditional(if_let: &IfLetExpression) -> ConditionalExpression {
    let mut branches = Vec::new();
    branches.push(ConditionalBranch {
        kind: ConditionalBranchKind::IfLet(
            if_let.pattern.clone(),
            normalize_expression(if_let.initializer.as_ref()),
        ),
        consequence: block_to_expr(BlockStatement {
            span: if_let.consequence.span,
            token: if_let.consequence.token.clone(),
            statements: if_let
                .consequence
                .statements
                .iter()
                .map(|s| normalize_statement(s.as_ref()))
                .collect(),
        }),
    });

    let default = if_let.alternative.as_ref().map(|alt| {
        block_to_expr(BlockStatement {
            span: if_let.span,
            token: if_let.token.clone(),
            statements: vec![normalize_statement(alt.as_ref())],
        })
    });

    ConditionalExpression {
        span: if_let.span,
        token: if_let.token.clone(),
        discriminant: None,
        branches,
        default,
    }
}

// Convert MatchExpression to ConditionalExpression
fn match_to_conditional(match_expr: &MatchExpression) -> ConditionalExpression {
    let branches = match_expr
        .arms
        .iter()
        .map(|arm| ConditionalBranch {
            kind: ConditionalBranchKind::Pattern(arm.pattern.clone()),
            consequence: normalize_expression(arm.consequence.as_ref()),
        })
        .collect();

    ConditionalExpression {
        span: match_expr.span,
        token: match_expr.token.clone(),
        discriminant: Some(normalize_expression(match_expr.expression.as_ref())),
        branches,
        default: None,
    }
}

// Convert SwitchStatement to ConditionalExpression
fn switch_to_conditional(switch: &SwitchStatement) -> ConditionalExpression {
    let branches = switch
        .arms
        .iter()
        .map(|arm| ConditionalBranch {
            kind: ConditionalBranchKind::SwitchValue(normalize_expression(arm.value.as_ref())),
            consequence: block_to_expr(BlockStatement {
                span: arm.body.span,
                token: arm.body.token.clone(),
                statements: arm
                    .body
                    .statements
                    .iter()
                    .map(|s| normalize_statement(s.as_ref()))
                    .collect(),
            }),
        })
        .collect();

    let default = switch.default.as_ref().map(|def| {
        block_to_expr(BlockStatement {
            span: def.span,
            token: def.token.clone(),
            statements: def
                .statements
                .iter()
                .map(|s| normalize_statement(s.as_ref()))
                .collect(),
        })
    });

    ConditionalExpression {
        span: switch.span,
        token: switch.token.clone(),
        discriminant: Some(normalize_expression(switch.discriminant.as_ref())),
        branches,
        default,
    }
}

// Convert WhileExpression to LoopExpression
fn while_to_loop(while_expr: &WhileExpression) -> LoopExpression {
    let mut normalized_body = Vec::new();
    for s in &while_expr.body.statements {
        normalized_body.push(normalize_statement(s.as_ref()));
    }
    LoopExpression {
        span: while_expr.span,
        token: while_expr.token.clone(),
        kind: LoopKind::While(normalize_expression(while_expr.condition.as_ref())),
        body: BlockStatement {
            span: while_expr.body.span,
            token: while_expr.body.token.clone(),
            statements: normalized_body,
        },
    }
}

// Convert RepeatExpression to LoopExpression
fn repeat_to_loop(repeat_expr: &RepeatExpression) -> LoopExpression {
    let mut normalized_body = Vec::new();
    for s in &repeat_expr.body.statements {
        normalized_body.push(normalize_statement(s.as_ref()));
    }
    LoopExpression {
        span: repeat_expr.span,
        token: repeat_expr.token.clone(),
        kind: LoopKind::Repeat(normalize_expression(repeat_expr.count.as_ref())),
        body: BlockStatement {
            span: repeat_expr.body.span,
            token: repeat_expr.body.token.clone(),
            statements: normalized_body,
        },
    }
}

pub fn normalize_program(program: &Program) -> Program {
    let mut normalized_statements = Vec::new();
    for stmt in &program.statements {
        normalized_statements.push(normalize_statement(stmt.as_ref()));
    }
    merge_entry_prologue(Program {
        span: program.span,
        statements: normalized_statements,
    })
}

/// #176: the *legacy* lowerer consumes the raw parsed program (unlike both
/// analyzers and the arena route, which consume `normalize_program`), so the
/// entry-prologue rewrite has to be applied to the raw tree as well. This
/// reuses `merge_entry_prologue` without re-running any other normalization,
/// keeping the legacy lowering input otherwise unchanged.
pub fn merge_entry_prologue_into(program: &Program) -> Program {
    merge_entry_prologue(Program {
        span: program.span,
        statements: program.statements.iter().map(|s| s.clone_box()).collect(),
    })
}

/// #176 (AO-TOPLEVEL-INIT-NOT-EXECUTED-01): program-level statements must run
/// before a user-declared `main`, in the same scope. Both lowerers build an
/// implicit entry function from those statements and the explicit `main` wins
/// the entry slot, so the statements were dropped in silence and any name they
/// declared read as 0.
///
/// The canonical program shape rewrites them into the entry body instead:
/// `[ثابت ج = 3, دالة main() { … }]` ⇒ `[دالة main() { ثابت ج = 3; … }]`.
/// Declarations (functions, structs, enums, impls, traits, externs, type
/// aliases) and imports stay at program level; only executable statements move.
/// With no explicit entry function the implicit main is unchanged.
fn merge_entry_prologue(program: Program) -> Program {
    let has_entry = program.statements.iter().any(|stmt| {
        stmt.as_any()
            .downcast_ref::<FunctionStatement>()
            .map(|f| is_entry_name(&f.name.value))
            .unwrap_or(false)
    });
    if !has_entry {
        return program;
    }

    let mut prologue: Vec<Box<dyn Statement>> = Vec::new();
    let mut kept: Vec<Box<dyn Statement>> = Vec::new();
    for stmt in program.statements {
        if is_executable_program_statement(stmt.as_ref()) {
            prologue.push(stmt);
        } else {
            kept.push(stmt);
        }
    }
    if prologue.is_empty() {
        return Program {
            span: program.span,
            statements: kept,
        };
    }

    let statements = kept
        .into_iter()
        .map(|stmt| {
            let Some(func) = stmt.as_any().downcast_ref::<FunctionStatement>() else {
                return stmt;
            };
            if !is_entry_name(&func.name.value) {
                return stmt;
            }
            let mut body_statements: Vec<Box<dyn Statement>> = Vec::new();
            body_statements.extend(prologue.iter().map(|s| s.clone_box()));
            body_statements.extend(func.body.statements.iter().map(|s| s.clone_box()));
            Box::new(FunctionStatement {
                token: func.token.clone(),
                name: func.name.clone(),
                parameters: func.parameters.clone(),
                return_type: func.return_type.clone(),
                body: BlockStatement {
                    span: func.body.span,
                    token: func.body.token.clone(),
                    statements: body_statements,
                },
                type_params: func.type_params.clone(),
                where_clause: func.where_clause.clone(),
                is_inline: func.is_inline,
                is_public: func.is_public,
                is_async: func.is_async,
                span: func.span,
            })
        })
        .collect();

    Program {
        span: program.span,
        statements,
    }
}

fn is_entry_name(name: &str) -> bool {
    matches!(
        name,
        "الرئيسيه" | "الرئيسية" | "رئيسيه" | "رئيسية" | "main" | "Main" | "MAIN"
    )
}

fn is_executable_program_statement(stmt: &dyn Statement) -> bool {
    let any = stmt.as_any();
    !(any.downcast_ref::<FunctionStatement>().is_some()
        || any.downcast_ref::<StructStatement>().is_some()
        || any.downcast_ref::<EnumStatement>().is_some()
        || any.downcast_ref::<ImplStatement>().is_some()
        || any.downcast_ref::<ImplTraitStatement>().is_some()
        || any.downcast_ref::<TraitStatement>().is_some()
        || any.downcast_ref::<ExternStatement>().is_some()
        || any.downcast_ref::<TypeAliasStatement>().is_some()
        || any.downcast_ref::<ImportStatement>().is_some())
}

fn normalize_statement(stmt: &dyn Statement) -> Box<dyn Statement> {
    if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
        Box::new(VarStatement {
            span: var_stmt.span,
            name: var_stmt.name.clone(),
            value: var_stmt
                .value
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            var_type: var_stmt.var_type.clone(),
            token: var_stmt.token.clone(),
        })
    } else if let Some(const_stmt) = stmt.as_any().downcast_ref::<ConstStatement>() {
        Box::new(ConstStatement {
            span: const_stmt.span,
            name: const_stmt.name.clone(),
            value: const_stmt
                .value
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            const_type: const_stmt.const_type.clone(),
            token: const_stmt.token.clone(),
        })
    } else if let Some(func_stmt) = stmt.as_any().downcast_ref::<FunctionStatement>() {
        let mut normalized_body = Vec::new();
        for s in &func_stmt.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(FunctionStatement {
            span: func_stmt.span,
            name: func_stmt.name.clone(),
            parameters: func_stmt.parameters.clone(),
            return_type: func_stmt.return_type.clone(),
            body: BlockStatement {
                span: func_stmt.body.span,
                statements: normalized_body,
                token: func_stmt.body.token.clone(),
            },
            is_inline: func_stmt.is_inline,
            is_public: func_stmt.is_public,
            is_async: func_stmt.is_async,
            token: func_stmt.token.clone(),
            type_params: func_stmt.type_params.clone(),
            where_clause: func_stmt.where_clause.clone(),
        })
    } else if let Some(print_stmt) = stmt.as_any().downcast_ref::<PrintStatement>() {
        Box::new(PrintStatement {
            span: print_stmt.span,
            expression: normalize_expression(print_stmt.expression.as_ref()),
            token: print_stmt.token.clone(),
        })
    } else if let Some(input_stmt) = stmt.as_any().downcast_ref::<InputStatement>() {
        Box::new(input_stmt.clone())
    } else if let Some(expr_stmt) = stmt.as_any().downcast_ref::<ExpressionStatement>() {
        Box::new(ExpressionStatement {
            span: expr_stmt.span,
            expression: expr_stmt
                .expression
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            token: expr_stmt.token.clone(),
        })
    } else if let Some(block_stmt) = stmt.as_any().downcast_ref::<BlockStatement>() {
        let mut normalized_statements = Vec::new();
        for s in &block_stmt.statements {
            normalized_statements.push(normalize_statement(s.as_ref()));
        }
        Box::new(BlockStatement {
            span: block_stmt.span,
            statements: normalized_statements,
            token: block_stmt.token.clone(),
        })
    } else if let Some(ret_stmt) = stmt.as_any().downcast_ref::<ReturnStatement>() {
        Box::new(ReturnStatement {
            span: ret_stmt.span,
            return_value: ret_stmt
                .return_value
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            token: ret_stmt.token.clone(),
        })
    } else if let Some(break_stmt) = stmt.as_any().downcast_ref::<BreakStatement>() {
        Box::new(break_stmt.clone())
    } else if let Some(continue_stmt) = stmt.as_any().downcast_ref::<ContinueStatement>() {
        Box::new(continue_stmt.clone())
    } else if let Some(unsafe_stmt) = stmt.as_any().downcast_ref::<UnsafeBlockStatement>() {
        let mut normalized_body = Vec::new();
        for s in &unsafe_stmt.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(UnsafeBlockStatement {
            span: unsafe_stmt.span,
            body: BlockStatement {
                span: unsafe_stmt.body.span,
                statements: normalized_body,
                token: unsafe_stmt.body.token.clone(),
            },
            token: unsafe_stmt.token.clone(),
        })
    } else if let Some(switch_stmt) = stmt.as_any().downcast_ref::<SwitchStatement>() {
        let cond = switch_to_conditional(switch_stmt);
        Box::new(ExpressionStatement {
            span: switch_stmt.span,
            expression: Some(Box::new(cond)),
            token: switch_stmt.token.clone(),
        })
    } else if let Some(for_stmt) = stmt.as_any().downcast_ref::<ForStatement>() {
        let normalized_start = normalize_expression(for_stmt.start.as_ref());
        let normalized_end = normalize_expression(for_stmt.end.as_ref());
        let mut normalized_body = Vec::new();
        for s in &for_stmt.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(ForStatement {
            span: for_stmt.span,
            variable: for_stmt.variable.clone(),
            start: normalized_start,
            end: normalized_end,
            body: BlockStatement {
                span: for_stmt.body.span,
                statements: normalized_body,
                token: for_stmt.body.token.clone(),
            },
            token: for_stmt.token.clone(),
        })
    } else if let Some(c_for_stmt) = stmt.as_any().downcast_ref::<CForStatement>() {
        let normalized_init = c_for_stmt
            .init
            .as_ref()
            .map(|s| normalize_statement(s.as_ref()));
        let normalized_cond = c_for_stmt
            .condition
            .as_ref()
            .map(|e| normalize_expression(e.as_ref()));
        let normalized_update = c_for_stmt
            .update
            .as_ref()
            .map(|e| normalize_expression(e.as_ref()));
        let mut normalized_body = Vec::new();
        for s in &c_for_stmt.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(CForStatement {
            span: c_for_stmt.span,
            init: normalized_init,
            condition: normalized_cond,
            update: normalized_update,
            body: BlockStatement {
                span: c_for_stmt.body.span,
                statements: normalized_body,
                token: c_for_stmt.body.token.clone(),
            },
            token: c_for_stmt.token.clone(),
        })
    } else if let Some(struct_stmt) = stmt.as_any().downcast_ref::<StructStatement>() {
        struct_stmt.clone_box()
    } else if let Some(enum_stmt) = stmt.as_any().downcast_ref::<EnumStatement>() {
        Box::new((*enum_stmt).clone())
    } else if let Some(impl_stmt) = stmt.as_any().downcast_ref::<ImplStatement>() {
        let mut normalized_methods = Vec::new();
        for method in &impl_stmt.methods {
            normalized_methods.push(normalize_statement(method.as_ref()));
        }
        Box::new(ImplStatement {
            span: impl_stmt.span,
            struct_name: impl_stmt.struct_name.clone(),
            methods: normalized_methods,
            token: impl_stmt.token.clone(),
        })
    } else if let Some(impl_trait_stmt) = stmt.as_any().downcast_ref::<ImplTraitStatement>() {
        let mut normalized_methods = Vec::new();
        for method in &impl_trait_stmt.methods {
            normalized_methods.push(normalize_statement(method.as_ref()));
        }
        Box::new(ImplTraitStatement {
            span: impl_trait_stmt.span,
            trait_name: impl_trait_stmt.trait_name.clone(),
            struct_name: impl_trait_stmt.struct_name.clone(),
            type_params: impl_trait_stmt.type_params.clone(),
            target_pattern: impl_trait_stmt.target_pattern.clone(),
            methods: normalized_methods,
            token: impl_trait_stmt.token.clone(),
        })
    } else if let Some(trait_stmt) = stmt.as_any().downcast_ref::<TraitStatement>() {
        let mut normalized_methods = Vec::new();
        for method in &trait_stmt.methods {
            normalized_methods.push(TraitMethod {
                span: method.span,
                name: method.name.clone(),
                parameters: method.parameters.clone(),
                return_type: method.return_type.clone(),
                is_async: method.is_async,
                has_default_impl: method.has_default_impl,
                default_body: method
                    .default_body
                    .as_ref()
                    .map(|body| normalize_statement(body.as_ref())),
            });
        }
        let normalized_nested = trait_stmt.nested_traits.clone();
        let normalized_associated = trait_stmt.associated_types.clone();
        Box::new(TraitStatement {
            span: trait_stmt.span,
            token: trait_stmt.token.clone(),
            name: trait_stmt.name.clone(),
            methods: normalized_methods,
            associated_types: normalized_associated,
            is_public: trait_stmt.is_public,
            bounds: trait_stmt.bounds.clone(),
            where_clause: trait_stmt.where_clause.clone(),
            nested_traits: normalized_nested,
        })
    } else if let Some(import_stmt) = stmt.as_any().downcast_ref::<ImportStatement>() {
        Box::new(import_stmt.clone())
    } else if let Some(type_alias_stmt) = stmt.as_any().downcast_ref::<TypeAliasStatement>() {
        Box::new((*type_alias_stmt).clone())
    } else if let Some(extern_stmt) = stmt.as_any().downcast_ref::<ExternStatement>() {
        Box::new(extern_stmt.clone())
    } else {
        panic!("[ICE-028] INV-N1 violated: unsupported canonical AST node reached Normalizer");
    }
}

fn normalize_expression(expr: &dyn Expression) -> Box<dyn Expression> {
    if let Some(cond) = expr.as_any().downcast_ref::<ConditionalExpression>() {
        Box::new(ConditionalExpression {
            span: cond.span,
            token: cond.token.clone(),
            discriminant: cond
                .discriminant
                .as_ref()
                .map(|d| normalize_expression(d.as_ref())),
            branches: cond
                .branches
                .iter()
                .map(|b| ConditionalBranch {
                    kind: match &b.kind {
                        ConditionalBranchKind::Condition(c) => {
                            ConditionalBranchKind::Condition(normalize_expression(c.as_ref()))
                        }
                        ConditionalBranchKind::IfLet(p, i) => ConditionalBranchKind::IfLet(
                            p.clone(),
                            normalize_expression(i.as_ref()),
                        ),
                        ConditionalBranchKind::Pattern(p) => {
                            ConditionalBranchKind::Pattern(p.clone())
                        }
                        ConditionalBranchKind::SwitchValue(v) => {
                            ConditionalBranchKind::SwitchValue(normalize_expression(v.as_ref()))
                        }
                        ConditionalBranchKind::Default => ConditionalBranchKind::Default,
                    },
                    consequence: normalize_expression(b.consequence.as_ref()),
                })
                .collect(),
            default: cond
                .default
                .as_ref()
                .map(|d| normalize_expression(d.as_ref())),
        })
    } else if let Some(int_lit) = expr.as_any().downcast_ref::<IntegerLiteral>() {
        Box::new(int_lit.clone())
    } else if let Some(float_lit) = expr.as_any().downcast_ref::<FloatLiteral>() {
        Box::new(float_lit.clone())
    } else if let Some(str_lit) = expr.as_any().downcast_ref::<StringLiteral>() {
        Box::new(str_lit.clone())
    } else if let Some(bool_lit) = expr.as_any().downcast_ref::<BooleanLiteral>() {
        Box::new(bool_lit.clone())
    } else if let Some(some_expr) = expr.as_any().downcast_ref::<SomeExpression>() {
        Box::new(SomeExpression {
            span: some_expr.span,
            value: normalize_expression(some_expr.value.as_ref()),
            token: some_expr.token.clone(),
        })
    } else if let Some(none_expr) = expr.as_any().downcast_ref::<NoneExpression>() {
        Box::new(none_expr.clone())
    } else if let Some(null_expr) = expr.as_any().downcast_ref::<NullExpression>() {
        Box::new(null_expr.clone())
    } else if let Some(id) = expr.as_any().downcast_ref::<Identifier>() {
        Box::new(id.clone())
    } else if let Some(prefix_expr) = expr.as_any().downcast_ref::<PrefixExpression>() {
        Box::new(PrefixExpression {
            span: prefix_expr.span,
            right: normalize_expression(prefix_expr.right.as_ref()),
            operator: prefix_expr.operator.clone(),
            token: prefix_expr.token.clone(),
        })
    } else if let Some(cast_expr) = expr.as_any().downcast_ref::<CastExpression>() {
        Box::new(CastExpression {
            span: cast_expr.span,
            expression: normalize_expression(cast_expr.expression.as_ref()),
            target_type: cast_expr.target_type.clone(),
            is_unsafe: cast_expr.is_unsafe,
            token: cast_expr.token.clone(),
        })
    } else if let Some(infix) = expr.as_any().downcast_ref::<InfixExpression>() {
        let left = normalize_expression(infix.left.as_ref());
        let right = normalize_expression(infix.right.as_ref());
        Box::new(InfixExpression {
            span: infix.span,
            left,
            operator: infix.operator.clone(),
            right,
            token: infix.token.clone(),
        })
    } else if let Some(call) = expr.as_any().downcast_ref::<CallExpression>() {
        let mut normalized_args = Vec::new();
        for arg in &call.arguments {
            normalized_args.push(normalize_expression(arg.as_ref()));
        }
        Box::new(CallExpression {
            span: call.span,
            function: normalize_expression(call.function.as_ref()),
            arguments: normalized_args,
            generic_args: call.generic_args.clone(),
            token: call.token.clone(),
        })
    } else if let Some(arr_lit) = expr.as_any().downcast_ref::<ArrayLiteral>() {
        let mut normalized_elements = Vec::new();
        for elem in &arr_lit.elements {
            normalized_elements.push(normalize_expression(elem.as_ref()));
        }
        Box::new(ArrayLiteral {
            span: arr_lit.span,
            elements: normalized_elements,
            token: arr_lit.token.clone(),
        })
    } else if let Some(index_expr) = expr.as_any().downcast_ref::<IndexExpression>() {
        Box::new(IndexExpression {
            span: index_expr.span,
            left: normalize_expression(index_expr.left.as_ref()),
            index: normalize_expression(index_expr.index.as_ref()),
            token: index_expr.token.clone(),
        })
    } else if let Some(slice_expr) = expr.as_any().downcast_ref::<SliceExpression>() {
        Box::new(SliceExpression {
            span: slice_expr.span,
            array: normalize_expression(slice_expr.array.as_ref()),
            start: slice_expr
                .start
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            end: slice_expr
                .end
                .as_ref()
                .map(|e| normalize_expression(e.as_ref())),
            token: slice_expr.token.clone(),
        })
    } else if let Some(struct_lit) = expr.as_any().downcast_ref::<StructLiteral>() {
        let mut normalized_fields = Vec::new();
        for field in &struct_lit.fields {
            normalized_fields.push(StructFieldValue {
                span: field.span,
                name: field.name.clone(),
                value: normalize_expression(field.value.as_ref()),
            });
        }
        Box::new(StructLiteral {
            span: struct_lit.span,
            struct_type: struct_lit.struct_type.clone(),
            fields: normalized_fields,
            token: struct_lit.token.clone(),
        })
    } else if let Some(field_access) = expr.as_any().downcast_ref::<FieldAccess>() {
        Box::new(FieldAccess {
            span: field_access.span,
            object: normalize_expression(field_access.object.as_ref()),
            field: field_access.field.clone(),
            token: field_access.token.clone(),
        })
    } else if let Some(method_call) = expr.as_any().downcast_ref::<MethodCall>() {
        let mut normalized_args = Vec::new();
        for arg in &method_call.arguments {
            normalized_args.push(normalize_expression(arg.as_ref()));
        }
        Box::new(MethodCall {
            span: method_call.span,
            object: normalize_expression(method_call.object.as_ref()),
            method: method_call.method.clone(),
            arguments: normalized_args,
            token: method_call.token.clone(),
        })
    } else if let Some(enum_variant_access) = expr.as_any().downcast_ref::<EnumVariantAccess>() {
        Box::new(enum_variant_access.clone())
    } else if let Some(enum_ctor) = expr.as_any().downcast_ref::<EnumConstructor>() {
        let mut normalized_args = Vec::new();
        for arg in &enum_ctor.arguments {
            normalized_args.push(normalize_expression(arg.as_ref()));
        }
        Box::new(EnumConstructor {
            span: enum_ctor.span,
            enum_name: enum_ctor.enum_name.clone(),
            variant_name: enum_ctor.variant_name.clone(),
            arguments: normalized_args,
            token: enum_ctor.token.clone(),
        })
    } else if let Some(match_expr) = expr.as_any().downcast_ref::<MatchExpression>() {
        let cond = match_to_conditional(match_expr);
        Box::new(cond)
    } else if let Some(try_catch) = expr.as_any().downcast_ref::<TryCatchExpression>() {
        let mut normalized_try = Vec::new();
        for s in &try_catch.try_block.statements {
            normalized_try.push(normalize_statement(s.as_ref()));
        }
        let mut normalized_catch = Vec::new();
        for s in &try_catch.catch_block.statements {
            normalized_catch.push(normalize_statement(s.as_ref()));
        }
        Box::new(TryCatchExpression {
            span: try_catch.span,
            try_block: BlockStatement {
                span: try_catch.try_block.span,
                statements: normalized_try,
                token: try_catch.try_block.token.clone(),
            },
            catch_var: try_catch.catch_var.clone(),
            catch_block: BlockStatement {
                span: try_catch.catch_block.span,
                statements: normalized_catch,
                token: try_catch.catch_block.token.clone(),
            },
            token: try_catch.token.clone(),
        })
    } else if let Some(throw) = expr.as_any().downcast_ref::<ThrowExpression>() {
        Box::new(ThrowExpression {
            span: throw.span,
            value: normalize_expression(throw.value.as_ref()),
            token: throw.token.clone(),
        })
    } else if let Some(question) = expr.as_any().downcast_ref::<QuestionExpression>() {
        Box::new(QuestionExpression {
            span: question.span,
            expression: normalize_expression(question.expression.as_ref()),
            token: question.token.clone(),
        })
    } else if let Some(await_expr) = expr.as_any().downcast_ref::<AwaitExpression>() {
        Box::new(AwaitExpression {
            span: await_expr.span,
            value: normalize_expression(await_expr.value.as_ref()),
            token: await_expr.token.clone(),
        })
    } else if let Some(block_expr) = expr.as_any().downcast_ref::<BlockExpression>() {
        let mut normalized_body = Vec::new();
        for s in &block_expr.block.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(BlockExpression {
            block: BlockStatement {
                span: block_expr.block.span,
                statements: normalized_body,
                token: block_expr.block.token.clone(),
            },
            token: block_expr.token.clone(),
        })
    } else if let Some(ref_expr) = expr.as_any().downcast_ref::<ReferenceExpression>() {
        Box::new(ReferenceExpression {
            span: ref_expr.span,
            expression: normalize_expression(ref_expr.expression.as_ref()),
            is_mutable: ref_expr.is_mutable,
            token: ref_expr.token.clone(),
        })
    } else if let Some(deref_expr) = expr.as_any().downcast_ref::<DereferenceExpression>() {
        Box::new(DereferenceExpression {
            span: deref_expr.span,
            expression: normalize_expression(deref_expr.expression.as_ref()),
            token: deref_expr.token.clone(),
        })
    } else if let Some(func_lit) = expr.as_any().downcast_ref::<FunctionLiteral>() {
        let mut normalized_body = Vec::new();
        for s in &func_lit.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(FunctionLiteral {
            span: func_lit.span,
            parameters: func_lit.parameters.clone(),
            return_type: func_lit.return_type.clone(),
            body: BlockStatement {
                span: func_lit.body.span,
                statements: normalized_body,
                token: func_lit.body.token.clone(),
            },
            token: func_lit.token.clone(),
        })
    } else if let Some(closure_lit) = expr.as_any().downcast_ref::<ClosureLiteral>() {
        let mut normalized_body = Vec::new();
        for s in &closure_lit.body.statements {
            normalized_body.push(normalize_statement(s.as_ref()));
        }
        Box::new(ClosureLiteral {
            span: closure_lit.span,
            parameters: closure_lit.parameters.clone(),
            return_type: closure_lit.return_type.clone(),
            body: BlockStatement {
                span: closure_lit.body.span,
                statements: normalized_body,
                token: closure_lit.body.token.clone(),
            },
            is_move: closure_lit.is_move,
            captures: closure_lit.captures.clone(),
            token: closure_lit.token.clone(),
        })
    } else if let Some(if_expr) = expr.as_any().downcast_ref::<IfExpression>() {
        let cond = if_to_conditional(if_expr);
        Box::new(cond)
    } else if let Some(if_let) = expr.as_any().downcast_ref::<IfLetExpression>() {
        let cond = if_let_to_conditional(if_let);
        Box::new(cond)
    } else if let Some(while_let) = expr.as_any().downcast_ref::<WhileLetExpression>() {
        Box::new(WhileLetExpression {
            span: while_let.span,
            pattern: while_let.pattern.clone(),
            initializer: normalize_expression(while_let.initializer.as_ref()),
            body: {
                let mut normalized_body = Vec::new();
                for s in &while_let.body.statements {
                    normalized_body.push(normalize_statement(s.as_ref()));
                }
                BlockStatement {
                    span: while_let.body.span,
                    statements: normalized_body,
                    token: while_let.body.token.clone(),
                }
            },
            token: while_let.token.clone(),
        })
    } else if let Some(while_expr) = expr.as_any().downcast_ref::<WhileExpression>() {
        Box::new(while_to_loop(while_expr))
    } else if let Some(repeat_expr) = expr.as_any().downcast_ref::<RepeatExpression>() {
        Box::new(repeat_to_loop(repeat_expr))
    } else if let Some(pattern) = expr.as_any().downcast_ref::<Pattern>() {
        Box::new(pattern.clone())
    } else {
        panic!("[ICE-029] INV-N2 violated: unsupported expression reached Normalizer");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mock statement type not handled by normalize_statement
    #[derive(Clone)]
    struct UnsupportedStmt;
    impl crate::ast::Node for UnsupportedStmt {
        fn token_literal(&self) -> String {
            String::new()
        }
        fn string(&self) -> String {
            String::new()
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    impl crate::ast::Statement for UnsupportedStmt {
        fn statement_node(&self) {}
        fn clone_box(&self) -> Box<dyn crate::ast::Statement> {
            Box::new(self.clone())
        }
    }

    /// Mock expression type not handled by normalize_expression
    #[derive(Clone)]
    struct UnsupportedExpr;
    impl crate::ast::Node for UnsupportedExpr {
        fn token_literal(&self) -> String {
            String::new()
        }
        fn string(&self) -> String {
            String::new()
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    impl crate::ast::Expression for UnsupportedExpr {
        fn expression_node(&self) {}
        fn clone_box(&self) -> Box<dyn crate::ast::Expression> {
            Box::new(self.clone())
        }
    }

    #[test]
    fn ice028_unsupported_statement_panics_with_code() {
        let stmt = UnsupportedStmt;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| normalize_statement(&stmt)));
        assert!(result.is_err(), "normalize_statement must panic");
        if let Err(payload) = result {
            let msg = payload
                .downcast_ref::<&str>()
                .expect("panic with literal string produces &str");
            assert!(msg.contains("[ICE-028]"), "Expected [ICE-028] in: {}", msg);
        }
    }

    #[test]
    fn ice029_unsupported_expression_panics_with_code() {
        let expr = UnsupportedExpr;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| normalize_expression(&expr)));
        assert!(result.is_err(), "normalize_expression must panic");
        if let Err(payload) = result {
            let msg = payload
                .downcast_ref::<&str>()
                .expect("panic with literal string produces &str");
            assert!(msg.contains("[ICE-029]"), "Expected [ICE-029] in: {}", msg);
        }
    }
}
