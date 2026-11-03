use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn compile_arena(source: &str) -> Result<String, Vec<String>> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut semantic = SemanticArena::new();
    semantic.set_pool(pool);
    semantic.analyze(&arena, root);
    if !semantic.valid {
        return Err(semantic
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect());
    }

    let mut lowerer = ArenaToMir::new(&semantic);
    let (functions, errors) = lowerer.generate_mir(&arena, &semantic, root);
    if !errors.is_empty() {
        return Err(errors);
    }

    generate_ir_from_mir(
        &functions,
        "arena_standard_trait_bound_test",
        &mut semantic,
        &HashMap::new(),
        &HashMap::new(),
    )
    .map_err(|error| vec![format!("LLVM generation failed: {error}")])
}

#[test]
fn arena_accepts_builtin_printable_bound_for_number_and_string() {
    // These are built-in implementations of قابل_للطباعة. The legacy
    // semantic path accepts both; Arena must consult the same shared
    // standard-trait authority before rejecting a generic instantiation.
    let source = r#"
        دالة يقبل_الطباعة<ت: قابل_للطباعة>(قيمة: ت) -> عدد { ارجع 0 }
        دالة main() -> عدد {
            يقبل_الطباعة(42)
            يقبل_الطباعة("مرحبا")
            ارجع 0
        }
    "#;

    let ir = compile_arena(source).unwrap_or_else(|errors| {
        panic!("Arena rejected built-in قابل_للطباعة implementations: {errors:#?}")
    });
    assert!(ir.contains("shahin_main") || ir.contains("main"));
}

#[test]
fn arena_does_not_grant_builtin_printable_to_arbitrary_structs() {
    let source = r#"
        هيكل نقطة { س: عدد }
        دالة يقبل_الطباعة<ت: قابل_للطباعة>(قيمة: ت) -> عدد { ارجع 0 }
        دالة main() -> عدد {
            متغير ن = نقطة { س: 1 }
            يقبل_الطباعة(ن)
            ارجع 0
        }
    "#;

    let errors = compile_arena(source)
        .expect_err("an arbitrary struct without a قابل_للطباعة impl must remain rejected");
    assert!(
        errors.iter().any(|error| error.contains("لا يحقق القيد")),
        "expected a trait-bound rejection, got: {errors:#?}"
    );
}

#[test]
fn arena_generic_printable_function_without_return_annotation_gets_canonical_void() {
    // G-063: a declared generic function whose body calls the built-in printer
    // has an implicit Void return. That return type must reach MIR/IR even though
    // declared generic functions are intentionally absent from function_registry.
    let source = r#"
        دالة طباعة<ت: قابل_للطباعة>(قيمة: ت) { اطبع(قيمة) }
        دالة main() -> عدد {
            طباعة(42)
            طباعة("مرحبا")
            ارجع 0
        }
    "#;

    let ir = compile_arena(source).unwrap_or_else(|errors| {
        panic!("Arena failed to lower G-063 generic printable function: {errors:#?}")
    });
    assert!(
        ir.contains("ret void"),
        "expected the specialized generic printer to have a canonical Void return type"
    );
}
