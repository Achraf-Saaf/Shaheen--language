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
use std::collections::HashMap;
use std::io::Write;

fn dump_errors(src: &str) -> Vec<String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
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
    ownership.set_spans(spans);
    ownership.run(&arena, root, symbol_strings);
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

#[test]
fn dump_e3_gaps() {
    let probes = vec![
        (
            "c2_5_match_arm_type_mismatch",
            "دالة main() -> عدد { طابق صحيح { صحيح => 1, خطأ => \"نص\" } ارجع 0 }",
        ),
        (
            "c3_4b_cfor_semantic",
            "دالة main() -> عدد { لكل (س = 0; س < 5; س = س + 1) { اطبع(س) }; ارجع 0 }",
        ),
    ];
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("diag_output4.txt");
    let mut f = std::fs::File::create(&out).unwrap();
    for (name, src) in probes {
        let errs = dump_errors(src);
        writeln!(f, "=== {} ===", name).unwrap();
        if errs.is_empty() {
            writeln!(f, "  (no errors - program accepted)").unwrap();
        } else {
            for e in &errs {
                writeln!(f, "  ERR: {}", e).unwrap();
            }
        }
    }
}
