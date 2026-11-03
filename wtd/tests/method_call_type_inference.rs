//! Method-call return-type authority and missing-return diagnostics.
//!
//! `infer_type_from_expression` had no `MethodCall` arm, so an unannotated
//! `متغير p = نقطة.جديد(...)` was declared as a NUMBER while the call
//! destination held the struct. Every later `p.method()` then lost the
//! receiver's type and lowering emitted a call to an `Unknown#...` symbol.
//! Lowering and inference now share one return-type resolver.
//!
//! A non-Void body that can reach its end without a value used to return a
//! fabricated `0`. It is now a MIR diagnostic; the emitted value exists only so
//! `--force` can continue. A body whose every path returns (including an
//! all-arms-return `if`) must stay clean: a join block left behind by the `if`
//! lowering is not a fall-through.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::diagnostic::error_codes;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::mir::{Constant, MirFunction, Operand, Terminator};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;
use shahin::ShahinType;

struct Lowered {
    mir: Vec<MirFunction>,
    sema: SemanticArena,
    errors: Vec<(shahin::diagnostic::ErrorCode, String)>,
}

fn lower(source: &str) -> Lowered {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut sema);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    let programs = [&program];
    let _ = sema.materialize_move_facts_ast(&programs[..]);
    sema.materialize_borrow_facts_ast(&programs[..]);

    let structs_view = sema.iter_structs_legacy().into_iter().collect();
    let enums_view = sema.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let errors = collector
        .diagnostics()
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    Lowered { mir, sema, errors }
}

const CONSTRUCTOR_AND_METHOD: &str = r#"
هيكل نقطة {
    س: عدد
    ص: عدد
    دالة جديد(س: عدد, ص: عدد) -> نقطة {
        متغير ن = نقطة { س: س, ص: ص }
        أرجع ن
    }
    دالة المساحة(&ذات) -> عدد {
        أرجع ذات.س * ذات.ص
    }
}
دالة main() {
    متغير p = نقطة.جديد(5, 10)
    متغير م = p.المساحة()
    اطبع(م)
}
"#;

fn local_type_of(lowered: &Lowered, name: &str) -> ShahinType {
    let entry = lowered
        .mir
        .iter()
        .find(|f| f.is_entry)
        .expect("the fixture has an entry function");
    for decl in &entry.locals {
        if decl.name.as_deref() == Some(name) {
            return lowered
                .sema
                .type_id_to_shahin_type_opt(decl.ty)
                .unwrap_or_else(|| panic!("local '{name}' has no resolvable type"));
        }
    }
    panic!("local '{name}' not found in the entry function");
}

fn call_targets(lowered: &Lowered) -> Vec<String> {
    lowered
        .mir
        .iter()
        .flat_map(|f| f.blocks.iter())
        .filter_map(|block| match &block.terminator {
            Terminator::Call { func, .. } => match func {
                Operand::Constant(_, Constant::String(name)) => Some(name.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn constructor_call_types_the_binding_with_the_returned_struct() {
    let lowered = lower(CONSTRUCTOR_AND_METHOD);
    assert!(
        lowered.errors.is_empty(),
        "MIR errors: {:?}",
        lowered.errors
    );

    let p = local_type_of(&lowered, "p");
    let ShahinType::Struct(name, fields) = p else {
        panic!("`p` must be typed as the returned struct, got {p:?}");
    };
    assert_eq!(name, "نقطة");
    assert_eq!(fields.len(), 2, "the binding keeps the struct's fields");

    let area = local_type_of(&lowered, "م");
    assert_eq!(area, ShahinType::Number);

    let targets = call_targets(&lowered);
    let method_targets: Vec<&String> = targets.iter().filter(|t| t.starts_with("w_")).collect();
    assert_eq!(
        method_targets.len(),
        2,
        "the fixture makes exactly two user-method calls, targets = {targets:?}"
    );
    for target in &method_targets {
        assert!(
            lowered
                .mir
                .iter()
                .any(|f| f.name.as_deref() == Some(target.as_str())),
            "every method-call target must name a lowered function; '{target}' does not (targets = {targets:?})"
        );
    }
    assert!(
        targets.iter().all(|t| !t.contains("Unknown")),
        "no call may target a fabricated `Unknown` receiver, targets = {targets:?}"
    );
}

#[test]
fn instance_call_passes_the_receiver_by_reference_to_the_struct() {
    let lowered = lower(CONSTRUCTOR_AND_METHOD);
    // The instance call is the one user-method call with exactly one argument
    // (the receiver); the static constructor takes two explicit arguments.
    let call = lowered
        .mir
        .iter()
        .flat_map(|f| f.blocks.iter())
        .find_map(|block| match &block.terminator {
            Terminator::Call { func, args, .. }
                if args.len() == 1
                    && matches!(
                        func,
                        Operand::Constant(_, Constant::String(name)) if name.starts_with("w_")
                    ) =>
            {
                Some(args.clone())
            }
            _ => None,
        })
        .expect("the fixture calls the instance method");

    let (Operand::Copy(ty, _) | Operand::Move(ty, _)) = &call[0] else {
        panic!("the receiver must be a place operand, got {:?}", call[0]);
    };
    let receiver_ty = lowered
        .sema
        .type_id_to_shahin_type_opt(*ty)
        .expect("the receiver operand's type resolves");
    let inner = match receiver_ty {
        ShahinType::Ref(inner, _) => inner,
        ShahinType::Pointer(inner) => inner,
        other => panic!("an instance receiver is passed by reference, got {other:?}"),
    };
    assert!(
        matches!(&*inner, ShahinType::Struct(name, fields) if name == "نقطة" && fields.len() == 2),
        "the receiver reference must point at the full struct, got {inner:?}"
    );
}

#[test]
fn a_missing_return_is_reported_instead_of_fabricating_zero() {
    let lowered = lower(
        r#"
دالة f() -> عدد {
    متغير س = 1
}
دالة main() {
    اطبع(f())
}
"#,
    );
    assert!(
        lowered
            .errors
            .iter()
            .any(|(code, _)| *code == error_codes::MIR_MISSING_RETURN),
        "a non-Void body that falls through is a diagnostic, got {:?}",
        lowered.errors
    );
}

#[test]
fn a_missing_method_return_is_reported() {
    let lowered = lower(
        r#"
هيكل ص {
    قيمة: عدد
    دالة اقرأ(&ذات) -> عدد {
        متغير س = 1
    }
}
دالة main() {
    متغير ك = ص { قيمة: 3 }
    اطبع(ك.اقرأ())
}
"#,
    );
    assert!(
        lowered
            .errors
            .iter()
            .any(|(code, _)| *code == error_codes::MIR_MISSING_RETURN),
        "a non-Void method that falls through is a diagnostic, got {:?}",
        lowered.errors
    );
}

#[test]
fn every_path_returning_is_not_a_missing_return() {
    let lowered = lower(
        r#"
دالة f(س: عدد) -> عدد {
    اذا (س > 0) {
        أرجع 1
    } والا {
        أرجع 2
    }
}
دالة main() {
    اطبع(f(5))
}
"#,
    );
    assert!(
        lowered.errors.is_empty(),
        "an `if` whose arms both return has no fall-through path, got {:?}",
        lowered.errors
    );
}
