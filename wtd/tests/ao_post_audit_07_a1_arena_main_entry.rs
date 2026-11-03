// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-07-A1 — Arena main entry detection (minimal)
// Scope: verify main recognition maps to shahin_main with is_entry
// Preserve existing behavior; do not expand matching blindly.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn lower_arena_mir(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let src = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&src);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        a2m.generate_mir(&arena, &sema, root)
    })
}

#[test]
fn a1_main_becomes_shahin_main_and_entry() {
    let source = r#"
        دالة الرئيسية() -> عدد {
            ارجع 0
        }
    "#;
    let (functions, mir_errors) = lower_arena_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
    let main_fn = functions
        .iter()
        .find(|f| f.name.as_deref() == Some("shahin_main"))
        .expect("expected shahin_main entry function");
    assert!(
        main_fn.is_entry,
        "shahin_main must be marked FunctionKind::Entry (is_entry)"
    );
}

#[test]
fn a1_arabic_variant_rasmiya_entry() {
    let source = r#"
        دالة الرئيسية() -> عدد {
            ارجع 1
        }
    "#;
    let (functions, mir_errors) = lower_arena_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    let main_fn = functions
        .iter()
        .find(|f| f.name.as_deref() == Some("shahin_main"))
        .expect("expected shahin_main");
    assert!(main_fn.is_entry);
}

#[test]
fn a1_raseeha_variant_entry() {
    let source = r#"
        دالة رئيسيه() -> عدد {
            ارجع 2
        }
    "#;
    let (functions, mir_errors) = lower_arena_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    let main_fn = functions
        .iter()
        .find(|f| f.name.as_deref() == Some("shahin_main"))
        .expect("expected shahin_main");
    assert!(main_fn.is_entry);
}
