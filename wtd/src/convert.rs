use crate::ast::*;
use crate::ast_arena::{
    ConditionalBranch as ArenaConditionalBranch,
    ConditionalBranchKind as ArenaConditionalBranchKind, LoopKind as ArenaLoopKind, Node, Variance,
};
use crate::intern::{Arena, InternPool, NodeId, Span, SpanId};
use crate::source_manager::SourceSpan;

/// Resolves an AST `SourceSpan` (byte-based) into 1-based (start_line,
/// start_column, end_line, end_column) tuples for the arena `SpanTable`.
/// Implementations know the source text (e.g. a `SourceManager`).
/// Returns `None` when the file/position is unknown; callers then fall back to
/// a dummy span.
pub trait SourceSpanResolver {
    fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)>;
}

/// Resolver that never resolves — every converted node falls back to a dummy span.
pub struct NullResolver;

impl SourceSpanResolver for NullResolver {
    fn resolve(&self, _span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
        None
    }
}

pub fn convert_program(
    program: &Program,
    pool: &mut InternPool,
    spans: &mut crate::intern::SpanTable,
) -> (Arena<Node>, NodeId) {
    convert_program_with_resolver(program, pool, spans, &NullResolver)
}

pub fn convert_program_with_resolver(
    program: &Program,
    pool: &mut InternPool,
    spans: &mut crate::intern::SpanTable,
    resolver: &dyn SourceSpanResolver,
) -> (Arena<Node>, NodeId) {
    let mut arena = Arena::new();
    let mut stmt_ids = Vec::new();
    for stmt in &program.statements {
        stmt_ids.push(convert_stmt(
            stmt.as_ref(),
            &mut arena,
            pool,
            spans,
            resolver,
        ));
    }
    // Second pass: emit ImplDeclarations for inline struct methods
    for stmt in &program.statements {
        if let Some(s) = stmt.as_any().downcast_ref::<StructStatement>() {
            if !s.methods.is_empty() {
                let type_name = arena.alloc(Node::Identifier {
                    name: pool.intern(&s.name.value),
                    span: real_span(spans, s.name.span, resolver),
                });
                let mut methods = Vec::new();
                for m in &s.methods {
                    methods.push(convert_stmt(m.as_ref(), &mut arena, pool, spans, resolver));
                }
                stmt_ids.push(arena.alloc(Node::ImplDeclaration {
                    type_name,
                    trait_name: None,
                    generics: Vec::new(),
                    target_pattern: None,
                    methods,
                    associated_types: Vec::new(),
                    is_public: true,
                    span: real_span(spans, s.span, resolver),
                }));
            }
        }
    }
    let node = Node::Program {
        statements: stmt_ids,
        span: dummy_span(spans),
    };
    let root = arena.alloc(node);
    (arena, root)
}

fn dummy_span(spans: &mut crate::intern::SpanTable) -> SpanId {
    spans.alloc(Span::dummy())
}

fn real_span(
    spans: &mut crate::intern::SpanTable,
    src: SourceSpan,
    resolver: &dyn SourceSpanResolver,
) -> SpanId {
    if src == SourceSpan::UNKNOWN {
        return spans.alloc(Span::dummy());
    }
    match resolver.resolve(src) {
        Some((sl, sc, el, ec)) => spans.alloc(Span::new(
            sl,
            sc,
            el,
            ec,
            crate::intern::FileId(src.file.as_u32() as usize),
        )),
        None => spans.alloc(Span::dummy()),
    }
}

fn convert_stmt(
    stmt: &dyn Statement,
    arena: &mut Arena<Node>,
    pool: &mut InternPool,
    spans: &mut crate::intern::SpanTable,
    resolver: &dyn SourceSpanResolver,
) -> NodeId {
    let any = stmt.as_any();

    if let Some(s) = any.downcast_ref::<VarStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let value = match &s.value {
            Some(v) => convert_expr(v.as_ref(), arena, pool, spans, resolver),
            // C2 (D3): annotated var without an initializer
            // (`متغير أ: مصفوفة[عدد, 2+3]`) — the type annotation string is
            // carried into the arena as a TypeAnnotation value node, resolved
            // by visit_type_annotation (which evaluates const array sizes via
            // the single engine).
            None => {
                let ann = s
                    .var_type
                    .as_ref()
                    .expect("value-less var must carry a type annotation");
                arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&ann.value),
                    params: Vec::new(),
                    span,
                })
            }
        };
        let type_ann = s.var_type.as_ref().map(|ann| {
            arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&ann.value),
                params: Vec::new(),
                span,
            })
        });
        arena.alloc(Node::LetStatement {
            name,
            value,
            mutable: true,
            type_annotation: type_ann,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<ConstStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let value = convert_expr(
            s.value
                .as_ref()
                .expect("ConstStatement without value — parser should prevent this")
                .as_ref(),
            arena,
            pool,
            spans,
            resolver,
        );
        arena.alloc(Node::ConstStatement { name, value, span })
    } else if let Some(s) = any.downcast_ref::<ExpressionStatement>() {
        let span = real_span(spans, s.span, resolver);
        let expression = convert_expr(
            s.expression
                .as_ref()
                .expect(
                    "ICE-020: ExpressionStatement without expression — parser invariant violated",
                )
                .as_ref(),
            arena,
            pool,
            spans,
            resolver,
        );
        arena.alloc(Node::ExpressionStatement { expression, span })
    } else if let Some(s) = any.downcast_ref::<BlockStatement>() {
        let span = real_span(spans, s.span, resolver);
        let mut statements = Vec::new();
        for inner in &s.statements {
            statements.push(convert_stmt(inner.as_ref(), arena, pool, spans, resolver));
        }
        arena.alloc(Node::BlockStatement { statements, span })
    } else if let Some(s) = any.downcast_ref::<FunctionStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut params = Vec::new();
        for p in &s.parameters {
            let pname = pool.intern(&p.name.value);
            let type_annotation = p.param_type.as_ref().map(|pt| {
                arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&pt.value),
                    params: Vec::new(),
                    span,
                })
            });
            params.push(arena.alloc(Node::FunctionParameter {
                name: pname,
                type_annotation,
                mutable: true,
                span,
            }));
        }
        let return_type = s.return_type.as_ref().map(|rt| {
            arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&rt.value),
                params: Vec::new(),
                span,
            })
        });
        let body = convert_stmt(&s.body, arena, pool, spans, resolver);
        let generics: Vec<NodeId> = s
            .type_params
            .iter()
            .map(|tp| {
                let bounds: Vec<NodeId> = tp
                    .bounds
                    .iter()
                    .map(|b| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&b.value),
                            params: Vec::new(),
                            span,
                        })
                    })
                    .collect();
                let const_type = match &tp.kind {
                    crate::ast::TypeParameterKind::Const { ty } => ty.as_ref().map(|t| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&t.value),
                            params: Vec::new(),
                            span,
                        })
                    }),
                    _ => None,
                };
                arena.alloc(Node::GenericParam {
                    name: pool.intern(&tp.name.value),
                    bounds,
                    const_type,
                    where_clause: None,
                    variance: Variance::Invariant,
                    span,
                })
            })
            .collect();
        arena.alloc(Node::FunctionDeclaration {
            name,
            params,
            return_type,
            body,
            is_public: s.is_public,
            is_async: s.is_async,
            span,
            generics,
        })
    } else if let Some(s) = any.downcast_ref::<ReturnStatement>() {
        let span = real_span(spans, s.span, resolver);
        let value = s
            .return_value
            .as_ref()
            .map(|v| convert_expr(v.as_ref(), arena, pool, spans, resolver));
        arena.alloc(Node::ReturnStatement { value, span })
    } else if let Some(s) = any.downcast_ref::<BreakStatement>() {
        let span = real_span(spans, s.span, resolver);
        arena.alloc(Node::BreakStatement { span })
    } else if let Some(s) = any.downcast_ref::<ContinueStatement>() {
        let span = real_span(spans, s.span, resolver);
        arena.alloc(Node::ContinueStatement { span })
    } else if let Some(s) = any.downcast_ref::<ForStatement>() {
        let span = real_span(spans, s.span, resolver);
        let variable = arena.alloc(Node::Identifier {
            name: pool.intern(&s.variable.value),
            span,
        });
        let iterable = convert_expr(s.start.as_ref(), arena, pool, spans, resolver);
        let end = convert_expr(s.end.as_ref(), arena, pool, spans, resolver);
        let body = convert_stmt(&s.body, arena, pool, spans, resolver);
        arena.alloc(Node::ForStatement {
            variable,
            iterable,
            end,
            body,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<PrintStatement>() {
        let span = real_span(spans, s.span, resolver);
        let expression = convert_expr(s.expression.as_ref(), arena, pool, spans, resolver);
        let func_name = pool.intern("اطبع");
        let func_id = arena.alloc(Node::Identifier {
            name: func_name,
            span,
        });
        arena.alloc(Node::CallExpression {
            function: func_id,
            arguments: vec![expression],
            generic_args: Vec::new(),
            span,
        })
    } else if let Some(s) = any.downcast_ref::<InputStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.variable.value);
        let value = arena.alloc(Node::Identifier {
            name: pool.intern(""),
            span,
        });
        arena.alloc(Node::LetStatement {
            name,
            value,
            mutable: true,
            type_annotation: None,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<ExternStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut params = Vec::new();
        for (i, p) in s.parameters.iter().enumerate() {
            let pname = pool.intern(&p.value);
            let type_annotation = if i < s.parameter_types.len() {
                Some(arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&s.parameter_types[i].value),
                    params: Vec::new(),
                    span,
                }))
            } else {
                None
            };
            params.push(arena.alloc(Node::FunctionParameter {
                name: pname,
                type_annotation,
                mutable: false,
                span,
            }));
        }
        let return_type = s.return_type.as_ref().map(|rt| {
            arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&rt.value),
                params: Vec::new(),
                span,
            })
        });
        let c_symbol = s.c_symbol.as_ref().map(|sym| pool.intern(sym));
        arena.alloc(Node::ExternStatement {
            name,
            params,
            return_type,
            c_symbol,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<StructStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut fields = Vec::new();
        for f in &s.fields {
            let fname = pool.intern(&f.name.value);
            let type_annotation = arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&f.field_type.value),
                params: Vec::new(),
                span,
            });
            fields.push(arena.alloc(Node::StructField {
                name: fname,
                type_annotation,
                is_public: false,
                span,
            }));
        }
        let generics: Vec<NodeId> = s
            .type_params
            .iter()
            .map(|tp| {
                let bounds: Vec<NodeId> = tp
                    .bounds
                    .iter()
                    .map(|b| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&b.value),
                            params: Vec::new(),
                            span,
                        })
                    })
                    .collect();
                let const_type = match &tp.kind {
                    crate::ast::TypeParameterKind::Const { ty } => ty.as_ref().map(|t| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&t.value),
                            params: Vec::new(),
                            span,
                        })
                    }),
                    _ => None,
                };
                arena.alloc(Node::GenericParam {
                    name: pool.intern(&tp.name.value),
                    bounds,
                    const_type,
                    where_clause: None,
                    variance: Variance::Invariant,
                    span,
                })
            })
            .collect();
        arena.alloc(Node::StructDeclaration {
            name,
            fields,
            is_public: s.is_public,
            span,
            generics,
        })
    } else if let Some(s) = any.downcast_ref::<EnumStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut variants = Vec::new();
        for v in &s.variants {
            // #153: the variant's own span, not the declaration's — a
            // discriminant diagnostic must land on the variant's line.
            let variant_span = real_span(spans, v.span, resolver);
            let vname = pool.intern(&v.name.value);
            let mut fields = Vec::new();
            for f in &v.fields {
                let ename = pool.intern(&f.name.value);
                let type_annotation = arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&f.field_type.value),
                    params: Vec::new(),
                    span,
                });
                fields.push(arena.alloc(Node::StructField {
                    name: ename,
                    type_annotation,
                    is_public: false,
                    span,
                }));
            }
            let discriminant = v
                .discriminant
                .as_ref()
                .map(|d| convert_expr(d.as_ref(), arena, pool, spans, resolver));
            variants.push(arena.alloc(Node::EnumVariant {
                name: vname,
                fields,
                discriminant,
                span: variant_span,
            }));
        }
        let generics: Vec<NodeId> = s
            .type_params
            .iter()
            .map(|tp| {
                let bounds: Vec<NodeId> = tp
                    .bounds
                    .iter()
                    .map(|b| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&b.value),
                            params: Vec::new(),
                            span,
                        })
                    })
                    .collect();
                let const_type = match &tp.kind {
                    crate::ast::TypeParameterKind::Const { ty } => ty.as_ref().map(|t| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&t.value),
                            params: Vec::new(),
                            span,
                        })
                    }),
                    _ => None,
                };
                arena.alloc(Node::GenericParam {
                    name: pool.intern(&tp.name.value),
                    bounds,
                    const_type,
                    where_clause: None,
                    variance: Variance::Invariant,
                    span,
                })
            })
            .collect();
        arena.alloc(Node::EnumDeclaration {
            name,
            variants,
            is_public: s.is_public,
            span,
            generics,
        })
    } else if let Some(s) = any.downcast_ref::<ImplStatement>() {
        let span = real_span(spans, s.span, resolver);
        let type_name = arena.alloc(Node::Identifier {
            name: pool.intern(&s.struct_name.value),
            span,
        });
        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        for m in &s.methods {
            let conv = convert_stmt(m.as_ref(), arena, pool, spans, resolver);
            let node = arena.get(conv);
            if matches!(node, Node::TraitAssociatedType { .. }) {
                associated_types.push(conv);
            } else {
                methods.push(conv);
            }
        }
        arena.alloc(Node::ImplDeclaration {
            type_name,
            trait_name: None,
            generics: Vec::new(),
            target_pattern: None,
            methods,
            associated_types,
            is_public: true,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<ImplTraitStatement>() {
        let span = real_span(spans, s.span, resolver);
        let type_name = arena.alloc(Node::Identifier {
            name: pool.intern(&s.struct_name.value),
            span,
        });
        let trait_name = Some(arena.alloc(Node::Identifier {
            name: pool.intern(&s.trait_name.value),
            span,
        }));
        let generics = s
            .type_params
            .iter()
            .map(|tp| {
                let name = pool.intern(&tp.name.value);
                let bounds = tp
                    .bounds
                    .iter()
                    .map(|b| {
                        arena.alloc(Node::Identifier {
                            name: pool.intern(&b.value),
                            span,
                        })
                    })
                    .collect();
                let const_type = match &tp.kind {
                    TypeParameterKind::Type => None,
                    TypeParameterKind::Const { ty } => ty.as_ref().map(|t| {
                        arena.alloc(Node::Identifier {
                            name: pool.intern(&t.value),
                            span,
                        })
                    }),
                };
                arena.alloc(Node::GenericParam {
                    name,
                    bounds,
                    const_type,
                    where_clause: None,
                    variance: Variance::Invariant,
                    span,
                })
            })
            .collect();
        let target_pattern = Some(pool.intern(&s.target_pattern));
        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        for m in &s.methods {
            let conv = convert_stmt(m.as_ref(), arena, pool, spans, resolver);
            let node = arena.get(conv);
            if matches!(node, Node::TraitAssociatedType { .. }) {
                associated_types.push(conv);
            } else {
                methods.push(conv);
            }
        }
        arena.alloc(Node::ImplDeclaration {
            type_name,
            trait_name,
            generics,
            target_pattern,
            methods,
            associated_types,
            is_public: true,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<TypeAliasStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let underlying = arena.alloc(Node::TypeAnnotation {
            name: pool.intern(&s.underlying_type.value),
            params: Vec::new(),
            span,
        });
        arena.alloc(Node::TypeAliasDeclaration {
            name,
            underlying,
            is_public: s.is_public,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<TraitStatement>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut methods = Vec::new();
        for m in &s.methods {
            let mname = pool.intern(&m.name.value);
            let default_body = m
                .default_body
                .as_ref()
                .map(|b| convert_stmt(b.as_ref(), arena, pool, spans, resolver));
            let params = m
                .parameters
                .iter()
                .map(|p| {
                    let pname = pool.intern(&p.name.value);
                    let t = p.param_type.as_ref().map(|pt| {
                        arena.alloc(Node::TypeAnnotation {
                            name: pool.intern(&pt.value),
                            params: Vec::new(),
                            span,
                        })
                    });
                    arena.alloc(Node::FunctionParameter {
                        name: pname,
                        type_annotation: t,
                        mutable: false,
                        span,
                    })
                })
                .collect();
            let return_type = m.return_type.as_ref().map(|rt| {
                arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&rt.value),
                    params: Vec::new(),
                    span,
                })
            });
            methods.push(arena.alloc(Node::TraitMethod {
                name: mname,
                params,
                return_type,
                default_body,
                is_async: m.is_async,
                span,
            }));
        }
        let mut associated_types = Vec::new();
        for at in &s.associated_types {
            let at_name = pool.intern(&at.name.value);
            let mut bounds = Vec::new();
            for b in &at.bounds {
                bounds.push(arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&b.value),
                    params: Vec::new(),
                    span,
                }));
            }
            let underlying_type = at.underlying_type.as_ref().map(|ut| {
                arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&ut.value),
                    params: Vec::new(),
                    span,
                })
            });
            associated_types.push(arena.alloc(Node::TraitAssociatedType {
                name: at_name,
                bounds,
                underlying_type,
                span,
            }));
        }
        let mut converted_bounds = Vec::new();
        for b in &s.bounds {
            let params: Vec<NodeId> = b
                .generic_args
                .iter()
                .map(|ga| {
                    arena.alloc(Node::TypeAnnotation {
                        name: pool.intern(ga),
                        params: Vec::new(),
                        span,
                    })
                })
                .collect();
            converted_bounds.push(arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&b.trait_name),
                params,
                span,
            }));
        }
        arena.alloc(Node::TraitDeclaration {
            name,
            methods,
            associated_types,
            bounds: converted_bounds,
            is_public: s.is_public,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<TraitAssociatedType>() {
        let span = real_span(spans, s.span, resolver);
        let at_name = pool.intern(&s.name.value);
        let mut bounds = Vec::new();
        for b in &s.bounds {
            bounds.push(arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&b.value),
                params: Vec::new(),
                span,
            }));
        }
        let underlying_type = s.underlying_type.as_ref().map(|ut| {
            arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&ut.value),
                params: Vec::new(),
                span,
            })
        });
        arena.alloc(Node::TraitAssociatedType {
            name: at_name,
            bounds,
            underlying_type,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<UnsafeBlockStatement>() {
        let span = real_span(spans, s.span, resolver);
        let body = convert_stmt(&s.body, arena, pool, spans, resolver);
        arena.alloc(Node::UnsafeBlockStatement { body, span })
    } else if let Some(s) = any.downcast_ref::<CForStatement>() {
        let span = real_span(spans, s.span, resolver);
        let init = s
            .init
            .as_ref()
            .map(|i| convert_stmt(i.as_ref(), arena, pool, spans, resolver));
        let condition = s
            .condition
            .as_ref()
            .map(|c| convert_expr(c.as_ref(), arena, pool, spans, resolver));
        let update = s
            .update
            .as_ref()
            .map(|u| convert_expr(u.as_ref(), arena, pool, spans, resolver));
        let body = convert_stmt(&s.body, arena, pool, spans, resolver);
        arena.alloc(Node::CStyleForStatement {
            init,
            condition,
            update,
            body,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<SwitchStatement>() {
        let span = real_span(spans, s.span, resolver);
        let value = convert_expr(s.discriminant.as_ref(), arena, pool, spans, resolver);
        let mut arms = Vec::new();
        for arm in &s.arms {
            let pattern = convert_expr(arm.value.as_ref(), arena, pool, spans, resolver);
            let body = convert_stmt(&arm.body, arena, pool, spans, resolver);
            arms.push(arena.alloc(Node::SwitchArm {
                value: pattern,
                body,
                span,
            }));
        }
        let default = s
            .default
            .as_ref()
            .map(|d| convert_stmt(d, arena, pool, spans, resolver));
        arena.alloc(Node::SwitchStatement {
            discriminant: value,
            arms,
            default,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<ImportStatement>() {
        let span = real_span(spans, s.span, resolver);
        let module_path: Vec<_> = s
            .path
            .value
            .split("::")
            .map(|part| pool.intern(part))
            .collect();
        arena.alloc(Node::ImportStatement {
            module_path,
            alias: None,
            span,
        })
    } else if let Some(s) = any.downcast_ref::<StructMethod>() {
        let span = real_span(spans, s.span, resolver);
        let name = pool.intern(&s.name.value);
        let mut params = Vec::new();
        // Reconstruct self parameter if receiver is present
        if let Some(recv) = &s.receiver {
            let self_name = match recv {
                Receiver::SelfValue => "ذات",
                Receiver::SelfRef => "ذات",
                Receiver::SelfMutRef => "ذات",
            };
            let self_type = match recv {
                Receiver::SelfValue => None,
                Receiver::SelfRef => Some(arena.alloc(Node::TypeAnnotation {
                    name: pool.intern("ذات"),
                    params: Vec::new(),
                    span,
                })),
                Receiver::SelfMutRef => Some(arena.alloc(Node::TypeAnnotation {
                    name: pool.intern("ذات"),
                    params: Vec::new(),
                    span,
                })),
            };
            params.push(arena.alloc(Node::FunctionParameter {
                name: pool.intern(self_name),
                type_annotation: self_type,
                mutable: true,
                span,
            }));
        }
        for p in &s.parameters {
            let pname = pool.intern(&p.name.value);
            let type_annotation = p.param_type.as_ref().map(|pt| {
                arena.alloc(Node::TypeAnnotation {
                    name: pool.intern(&pt.value),
                    params: Vec::new(),
                    span,
                })
            });
            params.push(arena.alloc(Node::FunctionParameter {
                name: pname,
                type_annotation,
                mutable: true,
                span,
            }));
        }
        let return_type = s.return_type.as_ref().map(|rt| {
            arena.alloc(Node::TypeAnnotation {
                name: pool.intern(&rt.value),
                params: Vec::new(),
                span,
            })
        });
        let body_stmts: Vec<NodeId> = s
            .body
            .statements
            .iter()
            .map(|st| convert_stmt(st.as_ref(), arena, pool, spans, resolver))
            .collect();
        let body = arena.alloc(Node::BlockStatement {
            statements: body_stmts,
            span,
        });
        arena.alloc(Node::FunctionDeclaration {
            name,
            params,
            return_type,
            body,
            is_public: s.is_public,
            is_async: s.is_async,
            span,
            generics: Vec::new(),
        })
    } else {
        panic!("ICE-021: Unknown statement type in converter — exhaustive match broken");
    }
}

fn convert_expr(
    expr: &dyn Expression,
    arena: &mut Arena<Node>,
    pool: &mut InternPool,
    spans: &mut crate::intern::SpanTable,
    resolver: &dyn SourceSpanResolver,
) -> NodeId {
    let any = expr.as_any();

    if let Some(e) = any.downcast_ref::<Identifier>() {
        let span = real_span(spans, e.span, resolver);
        let name = pool.intern(&e.value);
        arena.alloc(Node::Identifier { name, span })
    } else if let Some(e) = any.downcast_ref::<IntegerLiteral>() {
        let span = real_span(spans, e.span, resolver);
        arena.alloc(Node::NumberLiteral {
            value: e.value,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<FloatLiteral>() {
        let span = real_span(spans, e.span, resolver);
        arena.alloc(Node::FloatLiteral {
            value: e.value,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<StringLiteral>() {
        let span = real_span(spans, e.span, resolver);
        let value = pool.intern(&e.value);
        arena.alloc(Node::StringLiteral { value, span })
    } else if let Some(e) = any.downcast_ref::<BooleanLiteral>() {
        let span = real_span(spans, e.span, resolver);
        arena.alloc(Node::BoolLiteral {
            value: e.value,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<PrefixExpression>() {
        let span = real_span(spans, e.span, resolver);
        let operator = pool.intern(&e.operator);
        let right = convert_expr(e.right.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::PrefixExpression {
            operator,
            right,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<InfixExpression>() {
        let span = real_span(spans, e.span, resolver);
        let left = convert_expr(e.left.as_ref(), arena, pool, spans, resolver);
        let operator = pool.intern(&e.operator);
        let right = convert_expr(e.right.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::InfixExpression {
            left,
            operator,
            right,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<CallExpression>() {
        let span = real_span(spans, e.span, resolver);
        let function = convert_expr(e.function.as_ref(), arena, pool, spans, resolver);
        let mut arguments = Vec::new();
        for a in &e.arguments {
            arguments.push(convert_expr(a.as_ref(), arena, pool, spans, resolver));
        }
        let generic_args: Vec<NodeId> = e
            .generic_args
            .iter()
            .map(|ga| {
                arena.alloc(Node::Identifier {
                    name: pool.intern(ga),
                    span,
                })
            })
            .collect();
        arena.alloc(Node::CallExpression {
            function,
            arguments,
            generic_args,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<IndexExpression>() {
        let span = real_span(spans, e.span, resolver);
        let left = convert_expr(e.left.as_ref(), arena, pool, spans, resolver);
        let index = convert_expr(e.index.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::IndexExpression { left, index, span })
    } else if let Some(e) = any.downcast_ref::<ArrayLiteral>() {
        let span = real_span(spans, e.span, resolver);
        let mut elements = Vec::new();
        for el in &e.elements {
            elements.push(convert_expr(el.as_ref(), arena, pool, spans, resolver));
        }
        arena.alloc(Node::ArrayLiteral { elements, span })
    } else if let Some(e) = any.downcast_ref::<FunctionLiteral>() {
        let span = real_span(spans, e.span, resolver);
        // E0.3.2-B1: carry closure parameters into the arena as
        // FunctionParameter nodes so SemanticArena registers them in the
        // closure scope (previously dropped → "متغير غير معروف" inside closures).
        let params: Vec<NodeId> = e
            .parameters
            .iter()
            .map(|p| {
                let pspan = real_span(spans, p.span, resolver);
                let name = pool.intern(&p.value);
                arena.alloc(Node::FunctionParameter {
                    name,
                    type_annotation: None,
                    mutable: false,
                    span: pspan,
                })
            })
            .collect();
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::FunctionLiteral {
            params,
            body,
            return_type: None,
            is_move: false,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<IfExpression>() {
        let span = real_span(spans, e.span, resolver);
        let condition = convert_expr(e.condition.as_ref(), arena, pool, spans, resolver);
        let consequence = convert_stmt(&e.consequence, arena, pool, spans, resolver);
        let alternative = e
            .alternative
            .as_ref()
            .map(|a| convert_stmt(a.as_ref(), arena, pool, spans, resolver));
        arena.alloc(Node::IfExpression {
            condition,
            consequence,
            alternative,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<MatchExpression>() {
        let span = real_span(spans, e.span, resolver);
        let value = convert_expr(e.expression.as_ref(), arena, pool, spans, resolver);
        let mut arms = Vec::new();
        for arm in &e.arms {
            let pattern = convert_pattern(&arm.pattern, arena, pool, spans, resolver);
            let body = convert_expr(arm.consequence.as_ref(), arena, pool, spans, resolver);
            arms.push(arena.alloc(Node::MatchArm {
                pattern,
                guard: None,
                body,
                span,
            }));
        }
        arena.alloc(Node::MatchExpression { value, arms, span })
    } else if let Some(e) = any.downcast_ref::<StructLiteral>() {
        let span = real_span(spans, e.span, resolver);
        let name = pool.intern(&e.struct_type.value);
        let mut fields = Vec::new();
        for f in &e.fields {
            let fname = pool.intern(&f.name.value);
            let value = convert_expr(f.value.as_ref(), arena, pool, spans, resolver);
            fields.push(arena.alloc(Node::StructFieldValue {
                name: fname,
                value,
                span,
            }));
        }
        arena.alloc(Node::StructLiteral { name, fields, span })
    } else if let Some(e) = any.downcast_ref::<FieldAccess>() {
        let span = real_span(spans, e.span, resolver);
        let field = pool.intern(&e.field.value);
        let obj = convert_expr(e.object.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::FieldAccess {
            object: obj,
            field,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<MethodCall>() {
        let span = real_span(spans, e.span, resolver);
        let method = pool.intern(&e.method.value);
        let obj = convert_expr(e.object.as_ref(), arena, pool, spans, resolver);
        let mut args = Vec::new();
        for a in &e.arguments {
            args.push(convert_expr(a.as_ref(), arena, pool, spans, resolver));
        }
        arena.alloc(Node::MethodCall {
            object: obj,
            method,
            arguments: args,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<EnumConstructor>() {
        let span = real_span(spans, e.span, resolver);
        let ename = pool.intern(&format!("{}::{}", e.enum_name.value, e.variant_name.value));
        let function = arena.alloc(Node::Identifier { name: ename, span });
        let mut arguments = Vec::new();
        for a in &e.arguments {
            arguments.push(convert_expr(a.as_ref(), arena, pool, spans, resolver));
        }
        arena.alloc(Node::CallExpression {
            function,
            arguments,
            generic_args: vec![],
            span,
        })
    } else if let Some(e) = any.downcast_ref::<EnumVariantAccess>() {
        let span = real_span(spans, e.enum_type.span, resolver);
        let name = pool.intern(&format!("{}::{}", e.enum_type.value, e.variant.value));
        arena.alloc(Node::Identifier { name, span })
    } else if let Some(e) = any.downcast_ref::<NoneExpression>() {
        let span = real_span(spans, e.span, resolver);
        arena.alloc(Node::OptionalValue { inner: None, span })
    } else if let Some(e) = any.downcast_ref::<NullExpression>() {
        let span = real_span(spans, e.span, resolver);
        let name = pool.intern("فارغ");
        arena.alloc(Node::Identifier { name, span })
    } else if let Some(e) = any.downcast_ref::<ReferenceExpression>() {
        let span = real_span(spans, e.span, resolver);
        let target = convert_expr(e.expression.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::ReferenceExpression {
            target,
            mutable: e.is_mutable,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<DereferenceExpression>() {
        convert_expr(e.expression.as_ref(), arena, pool, spans, resolver)
    } else if let Some(e) = any.downcast_ref::<AwaitExpression>() {
        // Do not erase await into its operand. The arena semantic pass recognizes
        // this private marker and rejects the unsupported construct before MIR.
        let span = real_span(spans, e.span, resolver);
        let marker = pool.intern("\0SHAHIN_INTERNAL_UNSUPPORTED_AWAIT");
        arena.alloc(Node::Identifier { name: marker, span })
    } else if let Some(e) = any.downcast_ref::<TryCatchExpression>() {
        let span = real_span(spans, e.span, resolver);
        let fname = pool.intern("جرب");
        let function = arena.alloc(Node::Identifier { name: fname, span });
        let try_block = convert_stmt(&e.try_block, arena, pool, spans, resolver);
        let catch_block = convert_stmt(&e.catch_block, arena, pool, spans, resolver);
        arena.alloc(Node::CallExpression {
            function,
            arguments: vec![try_block, catch_block],
            generic_args: vec![],
            span,
        })
    } else if let Some(e) = any.downcast_ref::<ThrowExpression>() {
        convert_expr(e.value.as_ref(), arena, pool, spans, resolver)
    } else if let Some(e) = any.downcast_ref::<ClosureLiteral>() {
        let span = real_span(spans, e.span, resolver);
        // E0.3.2-B1: same as FunctionLiteral above — pipe-params must reach
        // the arena so the closure scope knows its own parameters.
        let params: Vec<NodeId> = e
            .parameters
            .iter()
            .map(|p| {
                let pspan = real_span(spans, p.name.span, resolver);
                let name = pool.intern(&p.name.value);
                let type_annotation = p.param_type.as_ref().map(|pt| {
                    arena.alloc(Node::TypeAnnotation {
                        name: pool.intern(&pt.value),
                        params: Vec::new(),
                        span: pspan,
                    })
                });
                arena.alloc(Node::FunctionParameter {
                    name,
                    type_annotation,
                    mutable: false,
                    span: pspan,
                })
            })
            .collect();
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::FunctionLiteral {
            params,
            body,
            return_type: None,
            is_move: e.is_move,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<ConditionalExpression>() {
        let span = real_span(spans, e.span, resolver);
        let discriminant = e
            .discriminant
            .as_ref()
            .map(|d| convert_expr(d.as_ref(), arena, pool, spans, resolver));
        let branches = e
            .branches
            .iter()
            .map(|branch| ArenaConditionalBranch {
                kind: match &branch.kind {
                    ConditionalBranchKind::Condition(c) => ArenaConditionalBranchKind::Condition(
                        convert_expr(c.as_ref(), arena, pool, spans, resolver),
                    ),
                    ConditionalBranchKind::IfLet(p, i) => {
                        // extract string from Pattern::Binding (or use placeholder for other patterns)
                        let name = match p {
                            Pattern::Binding(s) => s.clone(),
                            _ => "p".to_string(),
                        };
                        ArenaConditionalBranchKind::IfLet(
                            pool.intern(&name),
                            convert_expr(i.as_ref(), arena, pool, spans, resolver),
                        )
                    }
                    ConditionalBranchKind::Pattern(p) => ArenaConditionalBranchKind::Pattern(
                        convert_pattern(p, arena, pool, spans, resolver),
                    ),
                    ConditionalBranchKind::SwitchValue(v) => {
                        ArenaConditionalBranchKind::SwitchValue(convert_expr(
                            v.as_ref(),
                            arena,
                            pool,
                            spans,
                            resolver,
                        ))
                    }
                    ConditionalBranchKind::Default => ArenaConditionalBranchKind::Default,
                },
                consequence: convert_expr(
                    branch.consequence.as_ref(),
                    arena,
                    pool,
                    spans,
                    resolver,
                ),
            })
            .collect();
        let default = e
            .default
            .as_ref()
            .map(|d| convert_expr(d.as_ref(), arena, pool, spans, resolver));
        arena.alloc(Node::ConditionalExpression {
            discriminant,
            branches,
            default,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<LoopExpression>() {
        let span = real_span(spans, e.span, resolver);
        let kind = match &e.kind {
            LoopKind::While(c) => {
                ArenaLoopKind::While(convert_expr(c.as_ref(), arena, pool, spans, resolver))
            }
            LoopKind::Repeat(count) => {
                ArenaLoopKind::Repeat(convert_expr(count.as_ref(), arena, pool, spans, resolver))
            }
        };
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::LoopExpression { kind, body, span })
    } else if let Some(e) = any.downcast_ref::<WhileExpression>() {
        let span = real_span(spans, e.span, resolver);
        let fname = pool.intern("بينما");
        let function = arena.alloc(Node::Identifier { name: fname, span });
        let condition = convert_expr(e.condition.as_ref(), arena, pool, spans, resolver);
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::CallExpression {
            function,
            arguments: vec![condition, body],
            generic_args: vec![],
            span,
        })
    } else if let Some(e) = any.downcast_ref::<BlockExpression>() {
        convert_stmt(&e.block, arena, pool, spans, resolver)
    } else if let Some(e) = any.downcast_ref::<RepeatExpression>() {
        let span = real_span(spans, e.span, resolver);
        let fname = pool.intern("كرر");
        let function = arena.alloc(Node::Identifier { name: fname, span });
        let count = convert_expr(e.count.as_ref(), arena, pool, spans, resolver);
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::CallExpression {
            function,
            arguments: vec![count, body],
            generic_args: vec![],
            span,
        })
    } else if let Some(e) = any.downcast_ref::<SomeExpression>() {
        let span = real_span(spans, e.span, resolver);
        let inner = convert_expr(e.value.as_ref(), arena, pool, spans, resolver);
        arena.alloc(Node::OptionalValue {
            inner: Some(inner),
            span,
        })
    } else if let Some(e) = any.downcast_ref::<SliceExpression>() {
        convert_expr(e.array.as_ref(), arena, pool, spans, resolver)
    } else if let Some(e) = any.downcast_ref::<CastExpression>() {
        let span = real_span(spans, e.span, resolver);
        let expression = convert_expr(e.expression.as_ref(), arena, pool, spans, resolver);
        let target_type = arena.alloc(Node::TypeAnnotation {
            name: pool.intern(&e.target_type.value),
            params: Vec::new(),
            span,
        });
        arena.alloc(Node::CastExpression {
            expression,
            target_type,
            is_unsafe: e.is_unsafe,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<QuestionExpression>() {
        convert_expr(e.expression.as_ref(), arena, pool, spans, resolver)
    } else if let Some(e) = any.downcast_ref::<IfLetExpression>() {
        let span = real_span(spans, e.span, resolver);
        let condition = convert_expr(e.initializer.as_ref(), arena, pool, spans, resolver);
        let consequence = convert_stmt(&e.consequence, arena, pool, spans, resolver);
        let alternative = e
            .alternative
            .as_ref()
            .map(|a| convert_stmt(a.as_ref(), arena, pool, spans, resolver));
        arena.alloc(Node::IfExpression {
            condition,
            consequence,
            alternative,
            span,
        })
    } else if let Some(e) = any.downcast_ref::<WhileLetExpression>() {
        let span = real_span(spans, e.span, resolver);
        let fname = pool.intern("بينما");
        let function = arena.alloc(Node::Identifier { name: fname, span });
        let init = convert_expr(e.initializer.as_ref(), arena, pool, spans, resolver);
        let body = convert_stmt(&e.body, arena, pool, spans, resolver);
        arena.alloc(Node::CallExpression {
            function,
            arguments: vec![init, body],
            generic_args: vec![],
            span,
        })
    } else {
        panic!("ICE-022: Unknown expression type in converter — exhaustive match broken");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler_session::CompilerSession;
    use crate::intern::SpanTable;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::source_manager::FileId;

    fn convert_source(source: &str) -> (Arena<Node>, NodeId, InternPool) {
        let lexer = Lexer::new(source);
        let mut _session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut _session, FileId::new());
        let program = parser.parse_program();
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&program, &mut pool, &mut spans);
        (arena, root, pool)
    }

    #[test]
    fn test_convert_let_statement() {
        let (arena, root, pool) = convert_source("متغير س = 42");
        let program = arena.get(root);
        if let Node::Program { ref statements, .. } = program {
            assert_eq!(statements.len(), 1);
            let stmt = arena.get(statements[0]);
            if let Node::LetStatement {
                name,
                value,
                mutable,
                ..
            } = stmt
            {
                assert_eq!(pool.get(*name), "س");
                assert!(*mutable);
                let val = arena.get(*value);
                if let Node::NumberLiteral { value: v, .. } = val {
                    assert_eq!(*v, 42);
                } else {
                    panic!("Expected NumberLiteral");
                }
            } else {
                panic!("Expected LetStatement");
            }
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn unsafe_block_scope_survives_conversion() {
        let (arena, root, _) = convert_source("غير_امن { 1 }");
        let Node::Program { statements, .. } = arena.get(root) else {
            panic!("expected program")
        };
        let [statement] = statements.as_slice() else {
            panic!("expected one statement")
        };
        let Node::UnsafeBlockStatement { body, .. } = arena.get(*statement) else {
            panic!("unsafe block was erased during conversion")
        };
        assert!(matches!(arena.get(*body), Node::BlockStatement { .. }));
    }

    #[test]
    fn unsafe_cast_and_target_type_survive_conversion() {
        let (arena, root, pool) = convert_source("1 كـ_غير_آمن مؤشر");
        let Node::Program { statements, .. } = arena.get(root) else {
            panic!("expected program")
        };
        let Node::ExpressionStatement { expression, .. } = arena.get(statements[0]) else {
            panic!("expected expression statement")
        };
        let Node::CastExpression {
            expression: value,
            target_type,
            is_unsafe,
            ..
        } = arena.get(*expression)
        else {
            panic!("cast was erased during conversion")
        };
        assert!(*is_unsafe);
        assert!(matches!(
            arena.get(*value),
            Node::NumberLiteral { value: 1, .. }
        ));
        let Node::TypeAnnotation { name, .. } = arena.get(*target_type) else {
            panic!("cast target type was not retained")
        };
        assert_eq!(pool.get(*name), "مؤشر");
    }

    #[test]
    fn test_convert_function() {
        let (arena, root, pool) = convert_source("دالة foo() { رجع 0 }");
        let program = arena.get(root);
        if let Node::Program { ref statements, .. } = program {
            assert_eq!(statements.len(), 1);
            let stmt = arena.get(statements[0]);
            if let Node::FunctionDeclaration {
                name,
                return_type,
                body,
                ..
            } = stmt
            {
                assert_eq!(pool.get(*name), "foo");
                assert!(return_type.is_none());
                let body_node = arena.get(*body);
                if let Node::BlockStatement { ref statements, .. } = body_node {
                    let ret = arena.get(statements[0]);
                    if let Node::ReturnStatement { value, .. } = ret {
                        let val = arena.get(value.unwrap());
                        if let Node::NumberLiteral { value: v, .. } = val {
                            assert_eq!(*v, 0);
                        } else {
                            panic!("Expected NumberLiteral");
                        }
                    } else {
                        panic!("Expected ReturnStatement");
                    }
                } else {
                    panic!("Expected BlockStatement");
                }
            } else {
                panic!("Expected FunctionDeclaration");
            }
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn test_convert_infix() {
        let (arena, root, pool) = convert_source("متغير س = 1 + 2");
        let program = arena.get(root);
        if let Node::Program { ref statements, .. } = program {
            let stmt = arena.get(statements[0]);
            if let Node::LetStatement { value, .. } = stmt {
                let val = arena.get(*value);
                if let Node::InfixExpression {
                    left,
                    operator,
                    right,
                    ..
                } = val
                {
                    assert_eq!(pool.get(*operator), "+");
                    let l = arena.get(*left);
                    let r = arena.get(*right);
                    if let Node::NumberLiteral { value: lv, .. } = l {
                        assert_eq!(*lv, 1);
                    } else {
                        panic!();
                    }
                    if let Node::NumberLiteral { value: rv, .. } = r {
                        assert_eq!(*rv, 2);
                    } else {
                        panic!();
                    }
                } else {
                    panic!("Expected InfixExpression");
                }
            } else {
                panic!("Expected LetStatement");
            }
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn test_convert_enum() {
        let (arena, root, _pool) = convert_source("نوع خيار {\n    نعم\n    لا\n}");
        let program = arena.get(root);
        if let Node::Program { ref statements, .. } = program {
            let stmt = arena.get(statements[0]);
            if let Node::EnumDeclaration {
                name: _, variants, ..
            } = stmt
            {
                assert_eq!(variants.len(), 2);
            } else {
                panic!("Expected EnumDeclaration");
            }
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn test_convert_full_program() {
        let source = "دالة foo() {\n    اطبع(\"hello\")\n    رجع 0\n}";
        let (arena, root, _) = convert_source(source);
        let program = arena.get(root);
        if let Node::Program {
            statements: ref stmts,
            ..
        } = program
        {
            assert_eq!(stmts.len(), 1);
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn test_convert_via_parser_api() {
        let (arena, root, pool) = convert_source("متغير س = 42");
        let program = arena.get(root);
        if let Node::Program { ref statements, .. } = program {
            assert_eq!(statements.len(), 1);
            let stmt = arena.get(statements[0]);
            if let Node::LetStatement { name, value, .. } = stmt {
                assert_eq!(pool.get(*name), "س");
                let val = arena.get(*value);
                if let Node::NumberLiteral { value: v, .. } = val {
                    assert_eq!(*v, 42);
                } else {
                    panic!("Expected NumberLiteral");
                }
            } else {
                panic!("Expected LetStatement");
            }
        } else {
            panic!("Expected Program");
        }
    }

    #[test]
    fn test_convert_all_100_ast_files() {
        use std::fs;
        use std::path::Path;
        let test_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("ast_100");
        let mut files: Vec<_> = fs::read_dir(&test_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map_or(false, |ext| ext == "sha"))
            .collect();
        files.sort_by_key(|e| e.path());
        assert!(!files.is_empty(), "No test files found in {:?}", test_dir);
        let total = files.len();
        let mut passed = 0;
        let mut failed = 0;
        for entry in &files {
            let path = entry.path();
            let source = fs::read_to_string(&path).unwrap();
            let lexer = Lexer::new(&source);
            let mut _session = CompilerSession::default();
            let mut parser = Parser::new(lexer, &mut _session, FileId::new());
            let program = parser.parse_program();
            if !parser.errors().is_empty() {
                // If the parser errors, the file might be syntactically invalid — skip
                eprintln!(
                    "SKIP {} (parser errors)",
                    path.file_name().unwrap().to_string_lossy()
                );
                continue;
            }
            let mut pool = InternPool::new();
            let mut spans = SpanTable::new();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                convert_program(&program, &mut pool, &mut spans)
            }));
            match result {
                Ok((arena, root)) => {
                    // Verify structural integrity
                    let prog = arena.get(root);
                    if let Node::Program { ref statements, .. } = prog {
                        assert_eq!(
                            statements.len(),
                            program.statements.len(),
                            "Mismatched statement count in {}",
                            path.display()
                        );
                    }
                    passed += 1;
                }
                Err(_) => {
                    eprintln!(
                        "FAIL {} (converter panicked)",
                        path.file_name().unwrap().to_string_lossy()
                    );
                    failed += 1;
                }
            }
        }
        eprintln!(
            "ast_100 test results: {}/{} passed, {}/{} failed",
            passed, total, failed, total
        );
        assert_eq!(failed, 0, "{} converter failures in ast_100 files", failed);
    }
}

fn convert_pattern(
    pattern: &Pattern,
    arena: &mut Arena<Node>,
    pool: &mut InternPool,
    spans: &mut crate::intern::SpanTable,
    resolver: &dyn SourceSpanResolver,
) -> NodeId {
    let span = dummy_span(spans);
    match pattern {
        Pattern::Wildcard => arena.alloc(Node::PatternWildcard { span }),
        Pattern::IntLiteral(v) => {
            let value = arena.alloc(Node::NumberLiteral { value: *v, span });
            arena.alloc(Node::PatternLiteral { value, span })
        }
        Pattern::StrLiteral(s) => {
            let value = arena.alloc(Node::StringLiteral {
                value: pool.intern(s),
                span,
            });
            arena.alloc(Node::PatternLiteral { value, span })
        }
        Pattern::BoolLiteral(b) => {
            let value = arena.alloc(Node::BoolLiteral { value: *b, span });
            arena.alloc(Node::PatternLiteral { value, span })
        }
        Pattern::Binding(name) => arena.alloc(Node::PatternIdentifier {
            name: pool.intern(name),
            span,
        }),
        Pattern::EnumUnit { enum_name, variant } => arena.alloc(Node::PatternEnum {
            name: pool.intern(enum_name),
            variant: pool.intern(variant),
            args: Vec::new(),
            span,
        }),
        Pattern::EnumTuple {
            enum_name,
            variant,
            bindings,
        } => {
            let name = pool.intern(enum_name);
            let variant_name = pool.intern(variant);
            let mut args = Vec::new();
            for b in bindings {
                args.push(arena.alloc(Node::PatternIdentifier {
                    name: pool.intern(b),
                    span,
                }));
            }
            arena.alloc(Node::PatternEnum {
                name,
                variant: variant_name,
                args,
                span,
            })
        }
        Pattern::Struct {
            struct_name,
            fields,
        } => {
            let mut f = Vec::new();
            for pf in fields {
                f.push((
                    pool.intern(&pf.name),
                    convert_pattern(&pf.pattern, arena, pool, spans, resolver),
                ));
            }
            arena.alloc(Node::PatternStruct {
                name: pool.intern(struct_name),
                fields: f,
                rest: false,
                span,
            })
        }
        Pattern::Array { patterns, rest: _ } => {
            let mut ids = Vec::new();
            for p in patterns {
                ids.push(convert_pattern(p, arena, pool, spans, resolver));
            }
            arena.alloc(Node::PatternOr {
                patterns: ids,
                span,
            })
        }
        Pattern::Range {
            start,
            end,
            inclusive: _,
        } => {
            let low = arena.alloc(Node::NumberLiteral {
                value: *start,
                span,
            });
            let high = arena.alloc(Node::NumberLiteral { value: *end, span });
            arena.alloc(Node::PatternRange { low, high, span })
        }
        Pattern::Or(pats) => {
            let mut ids = Vec::new();
            for p in pats {
                ids.push(convert_pattern(p, arena, pool, spans, resolver));
            }
            arena.alloc(Node::PatternOr {
                patterns: ids,
                span,
            })
        }
    }
}
