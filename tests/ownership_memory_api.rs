// ═══════════════════════════════════════════════════════════════════════
// Memory API ownership/ABI contract (legacy `ast_to_mir` path)
//
// The stdlib declares four memory entry points that had no runtime symbol:
//   ذاكرة_انسخ(من, إلى, حجم), ذاكرة_إعادة(مؤشر, حجم),
//   ذاكرة_امحح(مؤشر, حجم), ذاكرة_قارن(أ, ب, حجم) -> منطقي
//
// Contract asserted here:
//   * each source name resolves to its dedicated runtime symbol (no mangled
//     user symbol, no swapped operands);
//   * the source argument order is preserved verbatim — in particular
//     `ذاكرة_انسخ` is source-first while `shahin_copy_memory` is dest-first,
//     so the two must not alias each other;
//   * the runtime declarations are emitted only for symbols the module calls;
//   * `ذاكرة_قارن` returns Boolean and is declared as `i1`.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::mir::{Constant, MirFunction, Operand, Place, Terminator};
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn lower_production(source: &str) -> (Vec<MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    let mut sema = SemanticArena::new();
    let (mir, collector) = generate_mir_from_program(
        &[&program],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let mir_errors: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(mir_errors.is_empty(), "MIR errors: {:?}", mir_errors);
    (mir, sema)
}

fn main_function(mir: &[MirFunction]) -> &MirFunction {
    mir.iter()
        .find(|f| f.name.as_deref() == Some("shahin_main"))
        .unwrap_or_else(|| {
            panic!(
                "main not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

fn callee_name(op: &Operand) -> Option<&str> {
    match op {
        Operand::Constant(_, Constant::String(name)) => Some(name.as_str()),
        _ => None,
    }
}

fn arg_local_name(op: &Operand, f: &MirFunction) -> Option<String> {
    match op {
        Operand::Copy(_, Place::Local { local, .. })
        | Operand::Move(_, Place::Local { local, .. }) => {
            f.locals.get(*local).and_then(|l| l.name.clone())
        }
        _ => None,
    }
}

const MEMORY_CALLS: &str = r#"
خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_انسخ(من: مؤشر, إلى: مؤشر, حجم: عدد)
خارجي دالة ذاكرة_امحح(مؤشر: مؤشر, حجم: عدد)
خارجي دالة ذاكرة_قارن(أ: مؤشر, ب: مؤشر, حجم: عدد) -> منطقي
خارجي دالة ذاكرة_إعادة(مؤشر: مؤشر, حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

دالة الرئيسية() {
    متغير أ: مؤشر
    متغير ب: مؤشر
    غير_آمن {
        أ = ذاكرة_احصل(8)
        ب = ذاكرة_احصل(8)
        ذاكرة_امحح(أ, 8)
        ذاكرة_انسخ(أ, ب, 8)
        متغير متساويان = ذاكرة_قارن(أ, ب, 8)
        متغير ج = ذاكرة_إعادة(أ, 16)
        ذاكرة_أرجع(ب)
        ذاكرة_أرجع(ج)
        اذا متساويان {
            اطبع_نص("متساويان")
        }
    }
}
"#;

#[test]
fn memory_api_names_resolve_to_dedicated_runtime_symbols() {
    shahin::with_compiler_stack(|| {
        let (mir, mut sema) = lower_production(MEMORY_CALLS);
        let f = main_function(&mir);

        let calls: Vec<(
            &str,
            Vec<Option<String>>,
            Option<shahin::semantic_arena::TypeId>,
        )> = f
            .blocks
            .iter()
            .filter_map(|b| match &b.terminator {
                Terminator::Call {
                    func,
                    args,
                    return_type,
                    ..
                } => Some((
                    callee_name(func)?,
                    args.iter().map(|a| arg_local_name(a, f)).collect(),
                    *return_type,
                )),
                _ => None,
            })
            .collect();

        let find = |symbol: &str| {
            calls
                .iter()
                .find(|(name, _, _)| *name == symbol)
                .unwrap_or_else(|| {
                    panic!(
                        "expected a call to {symbol}; calls = {:?}",
                        calls.iter().map(|(n, _, _)| *n).collect::<Vec<_>>()
                    )
                })
        };

        // Source order `ذاكرة_انسخ(من, إلى, حجم)` must reach the runtime
        // verbatim: from-local first, to-local second.
        let (_, copy_args, _) = find("shahin_memory_copy");
        assert_eq!(
            copy_args,
            &vec![Some("ا".to_string()), Some("ب".to_string()), None],
            "ذاكرة_انسخ must pass (source, destination, size) in declared order"
        );

        let (_, zero_args, _) = find("shahin_zero_memory");
        assert_eq!(
            zero_args,
            &vec![Some("ا".to_string()), None],
            "ذاكرة_امحح must pass (pointer, size)"
        );

        let (_, equal_args, equal_ret) = find("shahin_memory_equal");
        assert_eq!(
            equal_args,
            &vec![Some("ا".to_string()), Some("ب".to_string()), None],
            "ذاكرة_قارن must pass (a, b, size)"
        );
        let equal_ret = equal_ret.expect("call must carry its return type");
        assert!(
            matches!(
                sema.type_id_to_shahin_type_opt(equal_ret),
                Some(ShahinType::Boolean)
            ),
            "ذاكرة_قارن must return Boolean"
        );

        let (_, realloc_args, realloc_ret) = find("shahin_realloc");
        assert_eq!(
            realloc_args,
            &vec![Some("ا".to_string()), None],
            "ذاكرة_إعادة must pass (pointer, size)"
        );
        let realloc_ret = realloc_ret.expect("call must carry its return type");
        assert!(
            matches!(
                sema.type_id_to_shahin_type_opt(realloc_ret),
                Some(ShahinType::Pointer(_))
            ),
            "ذاكرة_إعادة must return a raw pointer"
        );

        let ir = generate_ir_from_mir(
            &mir,
            "memory_api",
            &mut sema,
            &HashMap::new(),
            &HashMap::new(),
        )
        .expect("generate LLVM IR for memory-API fixture");

        for declaration in [
            "declare i8* @shahin_realloc(i8*, i64)",
            "declare void @shahin_memory_copy(i8*, i8*, i64)",
            "declare void @shahin_zero_memory(i8*, i64)",
            "declare i1 @shahin_memory_equal(i8*, i8*, i64)",
        ] {
            assert!(
                ir.contains(declaration),
                "missing runtime declaration `{declaration}`:\n{ir}"
            );
        }
    });
}

#[test]
fn memory_api_declarations_are_not_emitted_when_unused() {
    shahin::with_compiler_stack(|| {
        let source = r#"
            دالة الرئيسية() {
                متغير س = 1
                اطبع_عدد(س)
            }
        "#;
        let (mir, mut sema) = lower_production(source);
        let ir = generate_ir_from_mir(
            &mir,
            "memory_api_neutral",
            &mut sema,
            &HashMap::new(),
            &HashMap::new(),
        )
        .expect("generate LLVM IR for neutral fixture");

        for symbol in [
            "shahin_realloc",
            "shahin_memory_copy",
            "shahin_zero_memory",
            "shahin_memory_equal",
        ] {
            assert!(
                !ir.contains(symbol),
                "unused memory-API symbol `{symbol}` must not be declared:\n{ir}"
            );
        }
    });
}
