use crate::ast_arena::ConditionalBranchKind;
use crate::ast_arena::Node;
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::semantic_arena::ArenaTypeKind;

#[derive(Debug, Clone)]
pub struct MatchDiagnostic {
    pub message: String,
    pub node: Option<NodeId>,
}

#[derive(Debug, Clone)]
pub struct PatternInfo {
    pub kind: PatternKind,
    pub node: NodeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternKind {
    Wildcard,
    Binding(SymbolId),
    EnumVariant(SymbolId, SymbolId),
    BoolLiteral(bool),
    NumberLiteral(i64),
    StringLiteral(SymbolId),
    Other,
}

/// Coverage state tracked during pattern analysis.
struct PatternCoverage {
    covered_variants: std::collections::HashSet<SymbolId>,
    covered_bools: std::collections::HashSet<bool>,
    covered_numbers: std::collections::HashSet<i64>,
    covered_strings: std::collections::HashSet<SymbolId>,
    has_catch_all: bool,
}

impl PatternCoverage {
    fn new() -> Self {
        Self {
            covered_variants: std::collections::HashSet::new(),
            covered_bools: std::collections::HashSet::new(),
            covered_numbers: std::collections::HashSet::new(),
            covered_strings: std::collections::HashSet::new(),
            has_catch_all: false,
        }
    }
}

/// Canonical match checker for MatchArm-based expressions (pre-normalization).
pub fn check_match(
    scrutinee_type: &ArenaTypeKind,
    arm_nodes: &[NodeId],
    arena: &Arena<Node>,
    pool: &InternPool,
) -> Vec<MatchDiagnostic> {
    let patterns: Vec<PatternInfo> = arm_nodes
        .iter()
        .map(|&arm_id| {
            if let Node::MatchArm { pattern, .. } = arena.get(arm_id) {
                extract_pattern_info(*pattern, arena, pool, scrutinee_type)
            } else {
                PatternInfo {
                    kind: PatternKind::Other,
                    node: arm_id,
                }
            }
        })
        .collect();

    let mut cov = PatternCoverage::new();
    let mut diagnostics = analyze_patterns(&patterns, &mut cov, pool);
    if !cov.has_catch_all {
        diagnostics.extend(check_exhaustiveness(scrutinee_type, &cov, pool));
    }
    diagnostics
}

/// Match checker for normalized ConditionalExpression with Pattern branches.
pub fn check_match_conditional(
    scrutinee_type: &ArenaTypeKind,
    branches: &[crate::ast_arena::ConditionalBranch],
    has_default: bool,
    arena: &Arena<Node>,
    pool: &InternPool,
) -> Vec<MatchDiagnostic> {
    let patterns: Vec<PatternInfo> = branches
        .iter()
        .filter_map(|b| {
            if let ConditionalBranchKind::Pattern(p) = b.kind {
                Some(extract_pattern_info(p, arena, pool, scrutinee_type))
            } else {
                None
            }
        })
        .collect();

    let mut cov = PatternCoverage::new();
    let mut diagnostics = analyze_patterns(&patterns, &mut cov, pool);

    // Default branch (wildcard) also covers everything
    if has_default {
        cov.has_catch_all = true;
    }

    if !cov.has_catch_all {
        diagnostics.extend(check_exhaustiveness(scrutinee_type, &cov, pool));
    }

    diagnostics
}

/// Analyze patterns: detect unreachable/duplicates, collect coverage.
fn analyze_patterns(
    patterns: &[PatternInfo],
    cov: &mut PatternCoverage,
    pool: &InternPool,
) -> Vec<MatchDiagnostic> {
    let mut diagnostics = Vec::new();

    for pi in patterns {
        if cov.has_catch_all {
            diagnostics.push(MatchDiagnostic {
                message: "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                node: Some(pi.node),
            });
            continue;
        }
        match &pi.kind {
            PatternKind::Wildcard | PatternKind::Binding(_) => {
                cov.has_catch_all = true;
            }
            PatternKind::EnumVariant(_type_sym, variant_sym) => {
                if cov.covered_variants.contains(variant_sym) {
                    diagnostics.push(MatchDiagnostic {
                        message: "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                        node: Some(pi.node),
                    });
                }
                cov.covered_variants.insert(*variant_sym);
            }
            PatternKind::BoolLiteral(v) => {
                if cov.covered_bools.contains(v) {
                    diagnostics.push(MatchDiagnostic {
                        message: "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                        node: Some(pi.node),
                    });
                }
                cov.covered_bools.insert(*v);
            }
            PatternKind::NumberLiteral(v) => {
                if cov.covered_numbers.contains(v) {
                    diagnostics.push(MatchDiagnostic {
                        message: "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                        node: Some(pi.node),
                    });
                }
                cov.covered_numbers.insert(*v);
            }
            PatternKind::StringLiteral(s) => {
                if cov.covered_strings.contains(s) {
                    diagnostics.push(MatchDiagnostic {
                        message: "نمط طابق غير قابل للوصول (redundant pattern)".to_string(),
                        node: Some(pi.node),
                    });
                }
                cov.covered_strings.insert(*s);
            }
            PatternKind::Other => {
                cov.has_catch_all = true;
            }
        }
    }

    diagnostics
}

fn check_exhaustiveness(
    scrutinee_type: &ArenaTypeKind,
    cov: &PatternCoverage,
    pool: &InternPool,
) -> Vec<MatchDiagnostic> {
    let mut diagnostics = Vec::new();
    match scrutinee_type {
        ArenaTypeKind::Enum(_name, variants) => {
            let missing: Vec<String> = variants
                .iter()
                .filter(|v| !cov.covered_variants.contains(&v.name))
                .map(|v| pool.get(v.name).to_string())
                .collect();
            if !missing.is_empty() {
                diagnostics.push(MatchDiagnostic {
                    message: format!(
                        "تعبير 'طابق' غير شامل للتعداد. المتغيرات غير المغطاة: {}",
                        missing.join("، ")
                    ),
                    node: None,
                });
            }
        }
        ArenaTypeKind::Boolean => {
            if cov.covered_bools.len() < 2 {
                let missing = if cov.covered_bools.contains(&true) {
                    "خطأ"
                } else {
                    "صحيح"
                };
                diagnostics.push(MatchDiagnostic {
                    message: format!("تعبير 'طابق' للقيمة المنطقية غير شامل. يفتقد: {}", missing),
                    node: None,
                });
            }
        }
        ArenaTypeKind::Number
        | ArenaTypeKind::Int32
        | ArenaTypeKind::Int64
        | ArenaTypeKind::Float
        | ArenaTypeKind::Float32
        | ArenaTypeKind::Float64 => {
            diagnostics.push(MatchDiagnostic {
                message: "تعبير 'طابق' للنوع العددي يتطلب غصناً شاملاً (wildcard _)".to_string(),
                node: None,
            });
        }
        ArenaTypeKind::Optional(_) => {
            let covered_names: Vec<String> = cov
                .covered_variants
                .iter()
                .map(|v| pool.get(*v).to_string())
                .collect();
            let has_some = covered_names.iter().any(|n| n == "بعض");
            let has_none = covered_names.iter().any(|n| n == "لا_شئ");
            if !has_some || !has_none {
                let mut missing = Vec::new();
                if !has_some {
                    missing.push("بعض(...)".to_string());
                }
                if !has_none {
                    missing.push("لا_شئ".to_string());
                }
                diagnostics.push(MatchDiagnostic {
                    message: format!(
                        "تعبير 'طابق' للنوع الاختياري غير شامل. يفتقد: {}",
                        missing.join("، ")
                    ),
                    node: None,
                });
            }
        }
        ArenaTypeKind::Str => {
            diagnostics.push(MatchDiagnostic {
                message: "تعبير 'طابق' للنوع النصي يتطلب غصناً شاملاً (wildcard _)".to_string(),
                node: None,
            });
        }
        _ => {}
    }
    diagnostics
}

/// Check arm type consistency given pre-collected body types.
pub fn check_arm_types(body_types: &[ArenaTypeKind], arm_nodes: &[NodeId]) -> Vec<MatchDiagnostic> {
    let mut diagnostics = Vec::new();
    if body_types.is_empty() {
        return diagnostics;
    }
    let first = &body_types[0];
    let skippable =
        |k: &ArenaTypeKind| matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_));
    if skippable(first) {
        return diagnostics;
    }
    for (i, bt) in body_types.iter().enumerate().skip(1) {
        if skippable(bt) {
            continue;
        }
        if first != bt {
            diagnostics.push(MatchDiagnostic {
                message: format!(
                    "نوع نتيجة غصن الطابق '{:?}' لا يتطابق مع الأنواع السابقة '{:?}'",
                    bt, first
                ),
                node: Some(arm_nodes[i]),
            });
        }
    }
    diagnostics
}

/// G6 (F03-3): validate pattern arms against a REAL enum/optional
/// discriminant — every enum-variant pattern must reference an existing
/// variant with the correct payload arity. Wildcard `_` and default branches
/// do NOT bypass this validation. Bindings produced by INVALID patterns are
/// returned so the caller can keep them from surviving as escapable TypeVars.
pub fn validate_match_patterns(
    scrutinee_type: &ArenaTypeKind,
    branches: &[crate::ast_arena::ConditionalBranch],
    arena: &Arena<Node>,
    pool: &InternPool,
) -> (Vec<MatchDiagnostic>, Vec<SymbolId>) {
    let mut diagnostics = Vec::new();
    let mut invalid_bindings = Vec::new();
    for branch in branches {
        if let ConditionalBranchKind::Pattern(pid) = branch.kind {
            validate_pattern(
                arena,
                pool,
                scrutinee_type,
                pid,
                &mut diagnostics,
                &mut invalid_bindings,
            );
        }
    }
    (diagnostics, invalid_bindings)
}

fn validate_pattern(
    arena: &Arena<Node>,
    pool: &InternPool,
    scr: &ArenaTypeKind,
    pid: NodeId,
    diagnostics: &mut Vec<MatchDiagnostic>,
    invalid_bindings: &mut Vec<SymbolId>,
) {
    match arena.get(pid) {
        Node::PatternEnum {
            name,
            variant,
            args,
            ..
        } => {
            let vname = if pool.get(*variant).is_empty() {
                *name
            } else {
                *variant
            };
            let vstr = pool.get(vname).to_string();
            match scr {
                ArenaTypeKind::Enum(_ename, variants) => {
                    match variants.iter().find(|v| v.name == vname) {
                        None => {
                            diagnostics.push(MatchDiagnostic {
                                message: format!(
                                    "لم يُعثر على المتغير '{}' في التعداد '{}'",
                                    vstr,
                                    pool.get(*_ename)
                                ),
                                node: Some(pid),
                            });
                            collect_binding_names(arena, args, invalid_bindings);
                        }
                        Some(vi) => {
                            let n = vi.fields.len();
                            let a = args.len();
                            // A bare variant pattern (0 args, e.g. `ثلاثي::أحمر`
                            // on أحمر(عدد)) binds nothing and remains legal
                            // (G5-approved leniency). An arity mismatch is only
                            // diagnosed when the pattern carries arguments that
                            // do not fill the payload.
                            if !(a == n || (a == 0 && n > 0)) {
                                diagnostics.push(MatchDiagnostic {
                                    message: format!(
                                        "المتغير '{}' يتوقع {} حقول لكن النمط يمرر {} قيمة",
                                        vstr, n, a
                                    ),
                                    node: Some(pid),
                                });
                                collect_binding_names(arena, args, invalid_bindings);
                            }
                        }
                    }
                }
                ArenaTypeKind::Optional(_) => match vstr.as_str() {
                    "بعض" => {
                        if args.len() != 1 {
                            diagnostics.push(MatchDiagnostic {
                                message: "نمط 'بعض(...)' يمرِّر قيمة واحدة بالضبط للحمولة"
                                    .to_string(),
                                node: Some(pid),
                            });
                            collect_binding_names(arena, args, invalid_bindings);
                        }
                    }
                    "لا_شئ" => {
                        if !args.is_empty() {
                            diagnostics.push(MatchDiagnostic {
                                message: "النمط 'لا_شئ' لا يقبل أي حمولة".to_string(),
                                node: Some(pid),
                            });
                            collect_binding_names(arena, args, invalid_bindings);
                        }
                    }
                    other => {
                        diagnostics.push(MatchDiagnostic {
                            message: format!(
                                "النمط '{}' غير صالح للنوع الاختياري؛ استخدم بعض(...) أو لا_شئ",
                                other
                            ),
                            node: Some(pid),
                        });
                        collect_binding_names(arena, args, invalid_bindings);
                    }
                },
                ArenaTypeKind::Result(_, _) => match vstr.as_str() {
                    "نجاح" | "فشل" => {
                        if args.len() != 1 {
                            diagnostics.push(MatchDiagnostic {
                                message: format!("نمط '{}' يمرِّر قيمة واحدة بالضبط للحمولة", vstr),
                                node: Some(pid),
                            });
                            collect_binding_names(arena, args, invalid_bindings);
                        }
                    }
                    other => {
                        diagnostics.push(MatchDiagnostic {
                            message: format!(
                                "النمط '{}' غير صالح للنوع نتيجه؛ استخدم نجاح(...) أو فشل(...)",
                                other
                            ),
                            node: Some(pid),
                        });
                        collect_binding_names(arena, args, invalid_bindings);
                    }
                },
                ArenaTypeKind::Number
                | ArenaTypeKind::Float
                | ArenaTypeKind::Int32
                | ArenaTypeKind::Int64
                | ArenaTypeKind::Float32
                | ArenaTypeKind::Float64
                | ArenaTypeKind::Boolean
                | ArenaTypeKind::Char
                | ArenaTypeKind::Byte
                | ArenaTypeKind::Str => {
                    diagnostics.push(MatchDiagnostic {
                        message: format!("النمط '{}' غير صالح لهذا النوع لأنه ليس تعدادًا", vstr),
                        node: Some(pid),
                    });
                    collect_binding_names(arena, args, invalid_bindings);
                }
                _ => {}
            }
        }
        Node::PatternOr { patterns, .. } => {
            for p in patterns {
                validate_pattern(arena, pool, scr, *p, diagnostics, invalid_bindings);
            }
        }
        _ => {}
    }
}

fn collect_binding_names(arena: &Arena<Node>, args: &[NodeId], out: &mut Vec<SymbolId>) {
    for arg in args {
        match arena.get(*arg) {
            Node::PatternIdentifier { name, .. } => out.push(*name),
            Node::PatternEnum {
                args: inner_args, ..
            } => collect_binding_names(arena, inner_args, out),
            Node::PatternOr { patterns, .. } => collect_binding_names(arena, patterns, out),
            _ => {}
        }
    }
}

/// Returns `(enum, variant)` when `name` is a variant of the scrutinee's enum type.
/// Used to classify a bare identifier arm as a variant test instead of a binding.
fn enum_variant_named(
    scrutinee_type: &ArenaTypeKind,
    name: SymbolId,
) -> Option<(SymbolId, SymbolId)> {
    if let ArenaTypeKind::Enum(enum_sym, variants) = scrutinee_type {
        if variants.iter().any(|v| v.name == name) {
            return Some((*enum_sym, name));
        }
    }
    None
}

fn extract_pattern_info(
    node: NodeId,
    arena: &Arena<Node>,
    pool: &InternPool,
    scrutinee_type: &ArenaTypeKind,
) -> PatternInfo {
    match arena.get(node) {
        Node::PatternWildcard { .. } => PatternInfo {
            kind: PatternKind::Wildcard,
            node,
        },
        Node::PatternIdentifier { name, .. } => PatternInfo {
            // AO-ARENA-MATCH-VARIANT-PATTERN-01: a bare identifier arm over an enum
            // scrutinee is a unit-variant test, not a catch-all binding — the same
            // resolution the shipping front-end applies
            // (AO-LEGACY-MATCH-VARIANT-PATTERN-01). Read as a binding, the first
            // such arm marked every later arm "redundant" (a false reject on a
            // program that runs correctly) and silenced exhaustiveness entirely,
            // because a catch-all was assumed to cover the remaining variants.
            kind: match enum_variant_named(scrutinee_type, *name) {
                Some((enum_sym, variant_sym)) => PatternKind::EnumVariant(enum_sym, variant_sym),
                None => PatternKind::Binding(*name),
            },
            node,
        },
        Node::PatternEnum { name, variant, .. } => {
            // convert.rs stores variant name in `name`, empty string in `variant`.
            // Use whichever field has the actual variant name for coverage tracking.
            let vname = if pool.get(*variant).is_empty() {
                *name
            } else {
                *variant
            };
            PatternInfo {
                kind: PatternKind::EnumVariant(*name, vname),
                node,
            }
        }
        Node::PatternLiteral { value, .. } => PatternInfo {
            kind: match arena.get(*value) {
                Node::BoolLiteral { value, .. } => PatternKind::BoolLiteral(*value),
                Node::NumberLiteral { value, .. } => PatternKind::NumberLiteral(*value),
                Node::StringLiteral { value, .. } => PatternKind::StringLiteral(*value),
                _ => PatternKind::Other,
            },
            node,
        },
        _ => PatternInfo {
            kind: PatternKind::Other,
            node,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp() -> crate::intern::SpanId {
        crate::intern::SpanId(0)
    }

    #[test]
    fn pattern_info_wildcard() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let node = arena.alloc(Node::PatternWildcard { span: sp() });
        let info = extract_pattern_info(node, &arena, &pool, &ArenaTypeKind::Unknown);
        assert_eq!(info.kind, PatternKind::Wildcard);
    }

    #[test]
    fn pattern_info_bool_literal() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let lit = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternLiteral {
            value: lit,
            span: sp(),
        });
        let info = extract_pattern_info(pat, &arena, &pool, &ArenaTypeKind::Unknown);
        assert_eq!(info.kind, PatternKind::BoolLiteral(true));
    }

    /// AO-ARENA-MATCH-VARIANT-PATTERN-01: a bare identifier naming a variant of the
    /// scrutinee's enum is a unit-variant test. The same identifier over a
    /// non-variant (any other scrutinee, or a name the enum does not declare) stays
    /// a catch-all binding.
    #[test]
    fn pattern_info_bare_identifier_resolves_to_enum_variant() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let sym_enum = pool.intern("دور");
        let sym_admin = pool.intern("مدير");
        let sym_unknown = pool.intern("س");
        let enum_ty = ArenaTypeKind::Enum(
            sym_enum,
            vec![crate::semantic_arena::ArenaEnumVariantInfo {
                name: sym_admin,
                fields: vec![],
                discriminant: 0,
            }],
        );
        let pat = arena.alloc(Node::PatternIdentifier {
            name: sym_admin,
            span: sp(),
        });
        assert_eq!(
            extract_pattern_info(pat, &arena, &pool, &enum_ty).kind,
            PatternKind::EnumVariant(sym_enum, sym_admin)
        );
        assert_eq!(
            extract_pattern_info(pat, &arena, &pool, &ArenaTypeKind::Number).kind,
            PatternKind::Binding(sym_admin)
        );
        let other = arena.alloc(Node::PatternIdentifier {
            name: sym_unknown,
            span: sp(),
        });
        assert_eq!(
            extract_pattern_info(other, &arena, &pool, &enum_ty).kind,
            PatternKind::Binding(sym_unknown)
        );
    }

    /// Before the resolution, the first bare arm became a catch-all binding and every
    /// later arm was reported unreachable — a false reject on a program the shipping
    /// path compiles and runs correctly.
    #[test]
    fn bare_variant_arms_are_not_redundant_and_are_covered() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let sym_enum = pool.intern("دور");
        let sym_admin = pool.intern("مدير");
        let sym_reader = pool.intern("قارئ");
        let enum_ty = ArenaTypeKind::Enum(
            sym_enum,
            vec![
                crate::semantic_arena::ArenaEnumVariantInfo {
                    name: sym_admin,
                    fields: vec![],
                    discriminant: 0,
                },
                crate::semantic_arena::ArenaEnumVariantInfo {
                    name: sym_reader,
                    fields: vec![],
                    discriminant: 1,
                },
            ],
        );
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let mut arms = Vec::new();
        for name in [sym_admin, sym_reader] {
            let pat = arena.alloc(Node::PatternIdentifier { name, span: sp() });
            arms.push(arena.alloc(Node::MatchArm {
                pattern: pat,
                guard: None,
                body,
                span: sp(),
            }));
        }
        assert_eq!(check_match(&enum_ty, &arms, &arena, &pool).len(), 0);

        // Dropping one arm now surfaces the real gap instead of a catch-all hiding it.
        assert_eq!(
            check_match(&enum_ty, &arms[0..1], &arena, &pool).len(),
            1,
            "an uncovered variant behind a bare-name arm must be reported"
        );
    }

    #[test]
    fn bool_incomplete_exhaustiveness() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let lit = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternLiteral {
            value: lit,
            span: sp(),
        });
        let arm = arena.alloc(Node::MatchArm {
            pattern: pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Boolean, &[arm], &arena, &pool);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("غير شامل"));
    }

    #[test]
    fn bool_complete_no_error() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let t_lit = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp(),
        });
        let t_pat = arena.alloc(Node::PatternLiteral {
            value: t_lit,
            span: sp(),
        });
        let t_arm = arena.alloc(Node::MatchArm {
            pattern: t_pat,
            guard: None,
            body,
            span: sp(),
        });
        let f_lit = arena.alloc(Node::BoolLiteral {
            value: false,
            span: sp(),
        });
        let f_pat = arena.alloc(Node::PatternLiteral {
            value: f_lit,
            span: sp(),
        });
        let f_arm = arena.alloc(Node::MatchArm {
            pattern: f_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Boolean, &[t_arm, f_arm], &arena, &pool);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn wildcard_satisfies_exhaustiveness() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let t_lit = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp(),
        });
        let t_pat = arena.alloc(Node::PatternLiteral {
            value: t_lit,
            span: sp(),
        });
        let t_arm = arena.alloc(Node::MatchArm {
            pattern: t_pat,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Boolean, &[t_arm, w_arm], &arena, &pool);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn arm_type_consistency_error() {
        let types = vec![ArenaTypeKind::Number, ArenaTypeKind::Str];
        let arms = vec![NodeId(0), NodeId(1)];
        let diagnostics = check_arm_types(&types, &arms);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("لا يتطابق"));
    }

    #[test]
    fn arm_type_consistency_skips_typevar() {
        let types = vec![ArenaTypeKind::TypeVar(0), ArenaTypeKind::Number];
        let arms = vec![NodeId(0), NodeId(1)];
        let diagnostics = check_arm_types(&types, &arms);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn enum_incomplete_exhaustiveness() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let sym_a = pool.intern("بعض");
        let sym_b = pool.intern("لا_شئ");
        let sym_t = pool.intern("خيار");
        let enum_ty = ArenaTypeKind::Enum(
            sym_t,
            vec![
                crate::semantic_arena::ArenaEnumVariantInfo {
                    name: sym_a,
                    fields: vec![],
                    discriminant: 0,
                },
                crate::semantic_arena::ArenaEnumVariantInfo {
                    name: sym_b,
                    fields: vec![],
                    discriminant: 1,
                },
            ],
        );
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternEnum {
            name: sym_t,
            variant: sym_a,
            args: vec![],
            span: sp(),
        });
        let arm = arena.alloc(Node::MatchArm {
            pattern: pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&enum_ty, &[arm], &arena, &pool);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("لا_شئ"));
    }

    #[test]
    fn pattern_info_number_literal() {
        let mut arena = Arena::new();
        let pool = InternPool::new();
        let lit = arena.alloc(Node::NumberLiteral {
            value: 42,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternLiteral {
            value: lit,
            span: sp(),
        });
        let info = extract_pattern_info(pat, &arena, &pool, &ArenaTypeKind::Unknown);
        assert_eq!(info.kind, PatternKind::NumberLiteral(42));
    }

    #[test]
    fn pattern_info_string_literal() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let sym = pool.intern("مرحبا");
        let lit = arena.alloc(Node::StringLiteral {
            value: sym,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternLiteral {
            value: lit,
            span: sp(),
        });
        let info = extract_pattern_info(pat, &arena, &pool, &ArenaTypeKind::Unknown);
        assert_eq!(info.kind, PatternKind::StringLiteral(sym));
    }

    #[test]
    fn number_literal_no_redundancy_across_values() {
        let mut arena = Arena::new();
        let pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::NumberLiteral {
            value: 2,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Number, &[arm1, arm2, w_arm], &arena, &pool);
        assert!(
            diagnostics.is_empty(),
            "distinct number literals + wildcard should be clean"
        );
    }

    #[test]
    fn number_literal_duplicate_redundancy() {
        let mut arena = Arena::new();
        let pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Number, &[arm1, arm2, w_arm], &arena, &pool);
        assert_eq!(
            diagnostics.len(),
            1,
            "duplicate number literal should be flagged"
        );
        assert!(diagnostics[0].message.contains("غير قابل للوصول"));
    }

    #[test]
    fn string_literal_no_redundancy_across_values() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s1 = pool.intern("foo");
        let s2 = pool.intern("bar");
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::StringLiteral {
            value: s1,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::StringLiteral {
            value: s2,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Str, &[arm1, arm2, w_arm], &arena, &pool);
        assert!(
            diagnostics.is_empty(),
            "distinct string literals + wildcard should be clean"
        );
    }

    #[test]
    fn string_literal_duplicate_redundancy() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s = pool.intern("foo");
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::StringLiteral {
            value: s,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::StringLiteral {
            value: s,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Str, &[arm1, arm2, w_arm], &arena, &pool);
        assert_eq!(
            diagnostics.len(),
            1,
            "duplicate string literal should be flagged"
        );
        assert!(diagnostics[0].message.contains("غير قابل للوصول"));
    }

    #[test]
    fn string_literal_not_treated_as_catch_all() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s = pool.intern("foo");
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit = arena.alloc(Node::StringLiteral {
            value: s,
            span: sp(),
        });
        let pat = arena.alloc(Node::PatternLiteral {
            value: lit,
            span: sp(),
        });
        let arm = arena.alloc(Node::MatchArm {
            pattern: pat,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Str, &[arm, w_arm], &arena, &pool);
        assert!(
            diagnostics.is_empty(),
            "string literal + wildcard should be valid"
        );
    }

    #[test]
    fn string_literal_with_wildcard_not_redundant() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s1 = pool.intern("foo");
        let s2 = pool.intern("bar");
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::StringLiteral {
            value: s1,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let arm1 = arena.alloc(Node::MatchArm {
            pattern: pat1,
            guard: None,
            body,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::StringLiteral {
            value: s2,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let arm2 = arena.alloc(Node::MatchArm {
            pattern: pat2,
            guard: None,
            body,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let w_arm = arena.alloc(Node::MatchArm {
            pattern: w_pat,
            guard: None,
            body,
            span: sp(),
        });
        let diagnostics = check_match(&ArenaTypeKind::Str, &[arm1, arm2, w_arm], &arena, &pool);
        assert!(
            diagnostics.is_empty(),
            "two distinct strings + wildcard should be valid"
        );
    }

    #[test]
    fn string_no_wildcard_conditional_exhaustiveness() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s1 = pool.intern("مرحبا");
        let s2 = pool.intern("عالم");
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::StringLiteral {
            value: s1,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::StringLiteral {
            value: s2,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let branches = vec![
            crate::ast_arena::ConditionalBranch {
                kind: ConditionalBranchKind::Pattern(pat1),
                consequence: body,
            },
            crate::ast_arena::ConditionalBranch {
                kind: ConditionalBranchKind::Pattern(pat2),
                consequence: body,
            },
        ];
        let diagnostics =
            check_match_conditional(&ArenaTypeKind::Str, &branches, false, &arena, &pool);
        assert_eq!(
            diagnostics.len(),
            1,
            "string match without wildcard should error"
        );
    }

    #[test]
    fn string_duplicate_conditional_redundancy() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let s = pool.intern("foo");
        let body = arena.alloc(Node::NumberLiteral {
            value: 0,
            span: sp(),
        });
        let lit1 = arena.alloc(Node::StringLiteral {
            value: s,
            span: sp(),
        });
        let pat1 = arena.alloc(Node::PatternLiteral {
            value: lit1,
            span: sp(),
        });
        let lit2 = arena.alloc(Node::StringLiteral {
            value: s,
            span: sp(),
        });
        let pat2 = arena.alloc(Node::PatternLiteral {
            value: lit2,
            span: sp(),
        });
        let w_pat = arena.alloc(Node::PatternWildcard { span: sp() });
        let branches = vec![
            crate::ast_arena::ConditionalBranch {
                kind: ConditionalBranchKind::Pattern(pat1),
                consequence: body,
            },
            crate::ast_arena::ConditionalBranch {
                kind: ConditionalBranchKind::Pattern(pat2),
                consequence: body,
            },
            crate::ast_arena::ConditionalBranch {
                kind: ConditionalBranchKind::Pattern(w_pat),
                consequence: body,
            },
        ];
        let diagnostics =
            check_match_conditional(&ArenaTypeKind::Str, &branches, false, &arena, &pool);
        assert_eq!(
            diagnostics.len(),
            1,
            "duplicate string in conditional should error"
        );
    }

    #[test]
    fn bool_incomplete_conditional_exhaustiveness() {
        let mut arena = Arena::new();
        let mut pool = InternPool::new();
        let body = arena.alloc(Node::NumberLiteral {
            value: 1,
            span: sp(),
        });
        let t_lit = arena.alloc(Node::BoolLiteral {
            value: true,
            span: sp(),
        });
        let t_pat = arena.alloc(Node::PatternLiteral {
            value: t_lit,
            span: sp(),
        });
        let branches = vec![crate::ast_arena::ConditionalBranch {
            kind: ConditionalBranchKind::Pattern(t_pat),
            consequence: body,
        }];
        let diagnostics =
            check_match_conditional(&ArenaTypeKind::Boolean, &branches, false, &arena, &pool);
        assert_eq!(diagnostics.len(), 1, "bool match missing arm should error");
    }
}
