//! P1/T2 — `Option<T>` / `Result<T, E>` Copy propagation controls (L-01).
//!
//! The arena ownership pipeline is exercised end to end:
//! lexer → parser → normalizer → convert → SemanticArena → OwnershipPass →
//! ArenaToMir. A Copy composite may be reused after a copy; an owning
//! composite must be consumed by the first use.

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

fn pipeline(src: &str) -> Result<(), Vec<String>> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, symbol_strings.clone());

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errors.push(d.display_message(&symbol_strings));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn accept(src: &str) {
    if let Err(diags) = pipeline(src) {
        panic!("expected ACCEPT, got {:?}\nsource: {}", diags, src);
    }
}

fn reject(src: &str) {
    match pipeline(src) {
        Ok(()) => panic!("expected REJECT (ownership move), got ACCEPT\nsource: {}", src),
        Err(diags) => assert!(
            diags.iter().any(|d| d.contains("بعد نقله")
                || d.contains("بعد نقل")
                || d.contains("نقل")
                || d.contains("used after move")),
            "rejection must be an ownership move diagnostic, got {:?}\nsource: {}",
            diags,
            src
        ),
    }
}

#[test]
fn t2_option_number_copy_assignment_reuse_accepted() {
    accept(
        r#"دالة main() -> عدد {
    متغير س = بعض(42);
    متغير ص = س;
    اطبع(س);
    اطبع(ص);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_option_number_double_match_accepted() {
    accept(
        r#"دالة main() -> عدد {
    متغير س = بعض(42);
    طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} };
    طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} };
    ارجع 0
}"#,
    );
}

#[test]
fn t2_option_number_after_function_return_copy_accepted() {
    accept(
        r#"دالة بعض_عدد() -> خيار<عدد> {
    ارجع بعض(7)
}
دالة main() -> عدد {
    متغير أ = بعض_عدد();
    متغير ب = أ;
    اطبع(أ);
    اطبع(ب);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_option_string_move_assignment_rejected() {
    reject(
        r#"دالة main() -> عدد {
    متغير س = بعض("نص");
    متغير ص = س;
    اطبع(س);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_option_string_double_match_rejected() {
    reject(
        r#"دالة main() -> عدد {
    متغير س = بعض("نص");
    طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} };
    طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} };
    ارجع 0
}"#,
    );
}

#[test]
fn t2_nested_option_number_copy_accepted() {
    accept(
        r#"دالة main() -> عدد {
    متغير س: خيار<خيار<عدد>> = بعض(بعض(1));
    متغير ص = س;
    اطبع(س);
    اطبع(ص);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_nested_option_string_move_rejected() {
    reject(
        r#"دالة main() -> عدد {
    متغير س: خيار<خيار<نص>> = بعض(بعض("نص"));
    متغير ص = س;
    اطبع(س);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_result_copy_payloads_assignment_reuse_accepted() {
    accept(
        r#"دالة main() -> عدد {
    متغير س: نتيجه<عدد، عدد> = نجاح(1);
    متغير ص = س;
    اطبع(س);
    اطبع(ص);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_result_owned_error_move_rejected() {
    reject(
        r#"دالة main() -> عدد {
    متغير س: نتيجه<عدد، نص> = نجاح(1);
    متغير ص = س;
    اطبع(س);
    ارجع 0
}"#,
    );
}

#[test]
fn t2_result_owned_ok_move_rejected() {
    reject(
        r#"دالة main() -> عدد {
    متغير س: نتيجه<نص، عدد> = نجاح("نص");
    متغير ص = س;
    اطبع(س);
    ارجع 0
}"#,
    );
}
