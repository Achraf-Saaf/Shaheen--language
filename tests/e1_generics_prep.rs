//! E1-PREP-GENERICS — Phase C: Parser prototype tests (Team 2).
//!
//! Proves the pipeline  source → lexer → parser → old AST → (normalizer → convert → Arena<Node>)
//! for generic function/struct declarations WITHOUT running semantic analysis or compilation.
//!
//! Scope guard: these tests lock the SYNTAX contract only. They must not depend on
//! type-engine authority internals (TypeVar promotion, monomorphization).

use shahin::ast::{FunctionStatement, Statement, StructStatement, TypeParameterKind};
use shahin::ast_arena::{get_node_name, Node};
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

fn parse(src: &str) -> shahin::ast::Program {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors for {:?}: {:?}",
        src,
        parser.errors()
    );
    program
}

fn first_function(program: &shahin::ast::Program) -> &FunctionStatement {
    for stmt in &program.statements {
        if let Some(f) = stmt.as_any().downcast_ref::<FunctionStatement>() {
            return f;
        }
    }
    panic!("no FunctionStatement at top level");
}

// ---------------------------------------------------------------------------
// 1. Single type param: دالة جمع<ت>(أ: ت، ب: ت) -> ت
// ---------------------------------------------------------------------------

#[test]
fn generic_fn_single_param_parses() {
    let program = parse("دالة جمع<ت>(أ: ت، ب: ت) -> ت { رجع أ }");
    let f = first_function(&program);
    assert_eq!(f.name.value, "جمع");
    assert_eq!(f.type_params.len(), 1, "expected exactly one generic param");
    let tp = &f.type_params[0];
    assert_eq!(tp.name.value, "ت");
    assert!(tp.bounds.is_empty(), "unbounded param must have no bounds");
    assert!(matches!(tp.kind, TypeParameterKind::Type));
    assert_eq!(f.parameters.len(), 2);
    assert!(
        f.return_type.as_ref().map(|r| r.value.clone()) == Some("ت".to_string()),
        "return type must be the type param"
    );
}

#[test]
fn generic_fn_identity_parses() {
    // NOTE: identifier normalization folds final ة → ه (هوية → هويه).
    // This is a language-wide lexer/normalizer policy (same class as مصفوفة→مصفوفه
    // seen in the ABI registry), NOT a generics issue. Test locks the folded form.
    let program = parse("دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة }");
    let f = first_function(&program);
    assert_eq!(f.name.value, "هويه");
    assert_eq!(f.type_params.len(), 1);
    assert_eq!(f.type_params[0].name.value, "ت");
    assert_eq!(f.parameters.len(), 1);
}

// ---------------------------------------------------------------------------
// 2. Multiple type params: دالة foo<ت، ك>(...)  — Arabic AND ASCII commas
// ---------------------------------------------------------------------------

// E1-GEN-SURFACE: multi-param capture proven end-to-end. NOTE: ك is RESERVED
// (lexer.rs:376 maps ك → Token::As, the cast operator), so examples use ص.
// A reserved keyword inside <...> now produces a hard parser error (G1 fix),
// covered by keyword_type_param_is_hard_error below.

#[test]
fn generic_fn_two_params_arabic_comma() {
    // U+060C Arabic comma between params (lexer.rs maps '،' → Token::Comma)
    let program = parse("دالة زوج<ت، ص>(أ: ت، ب: ص) -> ت { رجع أ }");
    let f = first_function(&program);
    assert_eq!(f.type_params.len(), 2, "both params must survive the list");
    assert_eq!(f.type_params[0].name.value, "ت");
    assert_eq!(f.type_params[1].name.value, "ص");
}

#[test]
fn generic_fn_two_params_ascii_comma() {
    let program = parse("دالة زوج<ت, ص>(أ: ت, ب: ص) -> ت { رجع أ }");
    let f = first_function(&program);
    assert_eq!(f.type_params.len(), 2);
}

#[test]
fn both_params_reach_arena() {
    // Director gate: GenericParam[0]=ت AND GenericParam[1]=ص must reach the Arena.
    let program = parse("دالة زوج<ت، ص>(أ: ت، ب: ص) -> ت { رجع أ }");
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, _root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut saw_fn = false;
    for (_id, node) in arena.iter() {
        if let Node::FunctionDeclaration { name, generics, .. } = node {
            if *name != pool.intern("زوج") {
                continue;
            }
            saw_fn = true;
            assert_eq!(
                generics.len(),
                2,
                "silent param loss must stay fixed at Arena level"
            );
            assert_eq!(
                get_node_name(arena.get(generics[0])),
                Some(pool.intern("ت"))
            );
            assert_eq!(
                get_node_name(arena.get(generics[1])),
                Some(pool.intern("ص"))
            );
        }
    }
    assert!(saw_fn);
}

#[test]
fn keyword_type_param_is_hard_error() {
    // G1 regression lock: ك lexes to Token::As (reserved). Old behavior silently
    // produced type_params=[ت]; new behavior is a hard parser error.
    let src = "دالة زوج<ت، ك>(أ: ت) -> ت { رجع أ }";
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let _ = parser.parse_program();
    assert!(
        !parser.errors().is_empty(),
        "reserved keyword inside <...> must be a hard error, not silent drop"
    );
}

// ---------------------------------------------------------------------------
// 3. Trait bounds: <ت: قابل_للجمع> and multi-bound <ت: أ + ب>
// ---------------------------------------------------------------------------

#[test]
fn generic_fn_single_trait_bound() {
    let program = parse("دالة مجموع<ت: قابل_للجمع>(أ: ت، ب: ت) -> ت { رجع أ }");
    let f = first_function(&program);
    assert_eq!(f.type_params.len(), 1);
    assert_eq!(f.type_params[0].bounds.len(), 1);
    assert_eq!(f.type_params[0].bounds[0].value, "قابل_للجمع");
}

#[test]
fn generic_fn_multi_bounds_require_plus() {
    let program = parse("دالة مجموع<ت: قابل_للجمع + قابل_للطباعة>(أ: ت) -> ت { رجع أ }");
    let f = first_function(&program);
    assert_eq!(
        f.type_params[0].bounds.len(),
        2,
        "'+' separated bounds both captured"
    );
    assert_eq!(f.type_params[0].bounds[0].value, "قابل_للجمع");
    assert_eq!(
        f.type_params[0].bounds[1].value, "قابل_للطباعه",
        "ة→ه folding applies to bounds too"
    );
}

// ---------------------------------------------------------------------------
// 4. Const generic param: <ثابت N: عدد>
// ---------------------------------------------------------------------------

#[test]
fn generic_const_param_with_type() {
    let program = parse("دالة مصفوفة<ثابت ن: عدد>(قيمة: عدد) -> عدد { رجع قيمة }");
    let f = first_function(&program);
    assert_eq!(f.type_params.len(), 1);
    match &f.type_params[0].kind {
        TypeParameterKind::Const { ty } => {
            assert!(
                ty.as_ref().map(|t| t.value.clone()) == Some("عدد".to_string()),
                "const param must carry its type annotation"
            );
        }
        TypeParameterKind::Type => panic!("ثابت param must be Kind::Const"),
    }
}

// ---------------------------------------------------------------------------
// 5. Ambiguity guards: '<'/'>' as operators must NOT be eaten by generics
// ---------------------------------------------------------------------------

#[test]
fn comparison_not_misread_as_generics() {
    let src = "دالة أصغر(س: عدد) -> منطقي { إذا س < 10 { رجع صحيح } رجع خطأ }";
    let program = parse(src);
    let f = first_function(&program);
    assert!(
        f.type_params.is_empty(),
        "non-generic fn must have zero type params even when body contains '<'"
    );
}

#[test]
fn nested_comparison_chain_not_generics() {
    let src = "دالة فحص(س: عدد، ص: عدد) -> منطقي { إذا س < ص && ص > 2 { رجع صحيح } رجع خطأ }";
    let program = parse(src);
    let f = first_function(&program);
    assert!(f.type_params.is_empty());
}

// ---------------------------------------------------------------------------
// 6. Turbofish explicit args: foo::<عدد>(...)
// ---------------------------------------------------------------------------

// E1-GEN-SURFACE (G2 fix): turbofish accepts BOTH name classes — user
// identifiers (Token::Identifier) and built-in type keywords (Token::Type).
// The type-name text is stored verbatim; no Identifier coercion happens.

#[test]
fn turbofish_call_parses_without_errors() {
    let src = "دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة } هوية::<عدد>(5)";
    let program = parse(src);
    assert_eq!(program.statements.len(), 2, "decl + call statement");
}

#[test]
fn turbofish_builtin_type_string_arg() {
    // NOTE: اطبع is itself an integrated keyword (print command) with its own
    // statement grammar — do not use it as a plain function name in syntax tests.
    let src = "دالة طبق<ت>(قيمة: ت) -> ت { رجع قيمة } طبق::<نص>(\"مرحبا\")";
    let program = parse(src);
    assert_eq!(program.statements.len(), 2);
}

#[test]
fn turbofish_generic_args_reach_arena() {
    // Director gate: GenericArgs[] must reach the Arena. Current representation
    // contract: each arg becomes Node::Identifier{ name } holding the TYPE NAME
    // (arena_to_mir resolves it via name_to_shahin_type). Locked here so any
    // future GenericArgument node-type migration updates this test deliberately.
    let src = "دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة } هوية::<عدد>(5)";
    let program = parse(src);
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, _root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut saw_call_with_args = false;
    for (_id, node) in arena.iter() {
        if let Node::CallExpression { generic_args, .. } = node {
            if generic_args.is_empty() {
                continue;
            }
            saw_call_with_args = true;
            assert_eq!(generic_args.len(), 1);
            match arena.get(generic_args[0]) {
                Node::Identifier { name, .. } => {
                    assert_eq!(
                        *name,
                        pool.intern("عدد"),
                        "type-name text preserved verbatim"
                    );
                }
                other => panic!(
                    "generic arg must be Identifier-named today, got {:?}",
                    std::mem::discriminant(other)
                ),
            }
        }
    }
    assert!(
        saw_call_with_args,
        "turbofish args must survive conversion into Arena"
    );
}

// ---------------------------------------------------------------------------
// 7. Multi-char Arabic identifiers as type params (underscore names)
// ---------------------------------------------------------------------------

#[test]
fn arabic_underscored_type_param() {
    let program = parse("دالة هوية<نوع_بيانات>(قيمة: نوع_بيانات) -> نوع_بيانات { رجع قيمة }");
    let f = first_function(&program);
    assert_eq!(f.type_params[0].name.value, "نوع_بيانات");
}

// ---------------------------------------------------------------------------
// 8. Generic struct declaration parses
// ---------------------------------------------------------------------------

#[test]
fn generic_struct_parses() {
    let src = "هيكل صندوق<ت> { القيمة: ت }";
    let program = parse(src);
    let mut found = false;
    for stmt in &program.statements {
        if let Some(s) = stmt.as_any().downcast_ref::<StructStatement>() {
            found = true;
            assert_eq!(s.name.value, "صندوق");
            assert_eq!(s.type_params.len(), 1);
            assert_eq!(s.type_params[0].name.value, "ت");
        }
    }
    assert!(found, "StructStatement expected at top level");
}

// ---------------------------------------------------------------------------
// 9. Conversion contract: old AST type_params → Arena Node::GenericParam
//    (normalizer → convert_program). This is the bridge Team 1 relies on.
// ---------------------------------------------------------------------------

#[test]
fn conversion_fn_generics_reach_arena() {
    let program = parse("دالة مجموع<ت: قابل_للجمع>(أ: ت، ب: ت) -> ت { رجع أ }");
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, _root) = convert_program(&normalized, &mut pool, &mut spans);

    let te = pool.intern("ت");
    let bound = pool.intern("قابل_للجمع");
    let mut saw_fn = false;
    for (_id, node) in arena.iter() {
        if let Node::FunctionDeclaration { name, generics, .. } = node {
            if *name != pool.intern("مجموع") {
                continue;
            }
            saw_fn = true;
            assert_eq!(
                generics.len(),
                1,
                "FunctionDeclaration.generics must carry params"
            );
            match arena.get(generics[0]) {
                Node::GenericParam {
                    name,
                    bounds,
                    const_type,
                    ..
                } => {
                    assert_eq!(*name, te, "GenericParam name must intern to 'ت'");
                    assert_eq!(bounds.len(), 1, "bound must be carried into arena");
                    if let Node::TypeAnnotation { name: bn, .. } = arena.get(bounds[0]) {
                        assert_eq!(*bn, bound, "bound annotation must intern to 'قابل_للجمع'");
                    } else {
                        panic!("bound must be a TypeAnnotation node");
                    }
                    assert!(const_type.is_none(), "type param must not be const");
                }
                other => panic!(
                    "generics entry must be GenericParam, got {:?}",
                    get_node_name(other)
                ),
            }
        }
    }
    assert!(
        saw_fn,
        "converted FunctionDeclaration 'مجموع' not found in arena"
    );
}

#[test]
fn conversion_struct_generics_reach_arena() {
    let program = parse("هيكل صندوق<ت> { القيمة: ت }");
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, _root) = convert_program(&normalized, &mut pool, &mut spans);

    let te = pool.intern("ت");
    let mut saw_struct = false;
    for (_id, node) in arena.iter() {
        if let Node::StructDeclaration { name, generics, .. } = node {
            if *name != pool.intern("صندوق") {
                continue;
            }
            saw_struct = true;
            assert_eq!(generics.len(), 1);
            if let Node::GenericParam { name, .. } = arena.get(generics[0]) {
                assert_eq!(*name, te);
            } else {
                panic!("struct generics entry must be GenericParam");
            }
        }
    }
    assert!(
        saw_struct,
        "converted StructDeclaration 'صندوق' not found in arena"
    );
}
