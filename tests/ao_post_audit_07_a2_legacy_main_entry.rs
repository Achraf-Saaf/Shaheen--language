// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-07 — A2: legacy entry-point recognition for the bare
// `رئيسية` / `رئيسيه` spelling (no definite article).
//
// Defect: `ast_to_mir::lower_function` only recognised `الرئيسية` /
// `الرئيسيه` (and Latin `main`). A program whose entry was named `رئيسية`
// left every function without `is_entry`, so `mir_to_ir::add_main_wrapper`
// fell through to "first zero-argument function" and silently executed an
// arbitrary helper. The arena path already accepted the bare form, so the
// two pipelines disagreed on which function is the program entry.
//
// Fix: one shared predicate (`is_entry_function_name`) drives both the
// `is_entry` flag and the `shahin_main` runtime alias.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::ast_to_mir::{builtin_runtime_name, generate_mir_from_program};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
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

/// The helper is declared first and takes no parameters, so the old
/// "first zero-argument function" fallback in `add_main_wrapper` would have
/// selected it. The declared entry must win on `is_entry` alone.
fn assert_bare_entry_is_shahin_main(source: &str) {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let (mir, mut sema) = lower_production(&source);

        let entries: Vec<&MirFunction> = mir.iter().filter(|f| f.is_entry).collect();
        assert_eq!(
            entries.len(),
            1,
            "exactly one entry expected, got {:?}",
            mir.iter()
                .map(|f| (f.name.clone(), f.is_entry, f.entry_priority))
                .collect::<Vec<_>>()
        );
        let entry = entries[0];
        assert_eq!(entry.name.as_deref(), Some("shahin_main"));
        assert_eq!(
            entry.entry_priority, 1,
            "explicit mains must carry the highest priority"
        );

        let helper = mir
            .iter()
            .find(|f| f.name.as_deref() != Some("shahin_main"))
            .expect("helper function must still be lowered");
        assert!(
            !helper.is_entry,
            "helper declared first must not become the entry"
        );

        let ir = generate_ir_from_mir(&mir, "ao07_a2", &mut sema, &HashMap::new(), &HashMap::new())
            .expect("generate LLVM IR for entry fixture");
        assert!(
            ir.contains("call i64 @shahin_main()"),
            "main wrapper must call the declared entry, IR:\n{}",
            ir
        );
    });
}

#[test]
fn bare_entry_name_with_taa_marbuta_is_shahin_main() {
    assert_bare_entry_is_shahin_main(
        r#"
            دالة مساعدة() -> عدد {
                ارجع 7
            }

            دالة رئيسية() -> عدد {
                ارجع 5
            }
        "#,
    );
}

#[test]
fn bare_entry_name_with_haa_is_shahin_main() {
    assert_bare_entry_is_shahin_main(
        r#"
            دالة مساعدة() -> عدد {
                ارجع 7
            }

            دالة رئيسيه() -> عدد {
                ارجع 5
            }
        "#,
    );
}

#[test]
fn all_entry_spellings_alias_to_shahin_main() {
    shahin::with_compiler_stack(|| {
        for name in [
            "الرئيسيه",
            "الرئيسية",
            "رئيسيه",
            "رئيسية",
            "main",
            "Main",
            "MAIN",
        ] {
            assert_eq!(
                builtin_runtime_name(name),
                Some("shahin_main"),
                "entry spelling {name:?} must alias to shahin_main"
            );
        }
    });
}
