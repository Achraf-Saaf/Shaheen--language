use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> (usize, OwnershipPass) {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let errs = _session.diagnostics.diagnostics().len();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    (errs, pass)
}

#[test]
fn dump_r4_match_variants() {
    let variants: [(&str, &str); 4] = [
        (
            "orig_=>",
            r#"
        تعداد نتيجة<ت, خ> { نجح(ت) فشل(خ) }

        دالة foo() {
            متغير نتيجة = نتيجة.نجح(5);
            طابق نتيجة {
                نتيجة.نجح(ع) => { }
                نتيجة.فشل(_) => { }
            }
        }
        "#,
        ),
        (
            "arrow_->",
            r#"
        تعداد نتيجة<ت, خ> { نجح(ت) فشل(خ) }

        دالة foo() {
            متغير نتيجة = نتيجة.نجح(5);
            طابق نتيجة {
                نتيجة.نجح(ع) -> { }
                نتيجة.فشل(_) -> { }
            }
        }
        "#,
        ),
        (
            "simple_pat",
            r#"
        دالة foo() {
            متغير نتيجة = 5;
            طابق نتيجة {
                ع -> { }
                _ -> { }
            }
        }
        "#,
        ),
        (
            "simple_pat_fat",
            r#"
        دالة foo() {
            متغير نتيجة = 5;
            طابق نتيجة {
                ع => { }
                _ => { }
            }
        }
        "#,
        ),
    ];
    for (label, src) in variants {
        let (errs, pass) = run_ownership_pass(src);
        println!("=== {label} parse_errs={errs} valid={} ===", pass.valid());
        for d in pass.diagnostics() {
            println!("  diag: {:?}", d);
        }
    }
}
