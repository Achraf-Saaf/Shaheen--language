use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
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
    pass
}

const T_RESULT: &str = r#"
    تعداد نتيجة<ت, خ> { نجح(ت) فشل(خ) }
    
    دالة foo() {
        متغير نتيجة = نتيجة.نجح(5);
        طابق نتيجة {
            نتيجة.نجح(ع) => {
                // ع is عدد
            }
            نتيجة.فشل(_) => {
                // Handle error
            }
        }
    }
    "#;

const T_RESULT_NOCOMMENT: &str = r#"
    تعداد نتيجة<ت, خ> { نجح(ت) فشل(خ) }
    
    دالة foo() {
        متغير نتيجة = نتيجة.نجح(5);
        طابق نتيجة {
            نتيجة.نجح(ع) => {
            }
            نتيجة.فشل(_) => {
            }
        }
    }
    "#;

const STRESS: &str = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
            إذا صحيح {
                متغير ع = ص;
            } أو {
                متغير ف = ص;
            }
        } أو {
            متغير ك = س;
        }
    }
    "#;

// Corrected else keyword: وإلا (spec SPEC-003), not أو (which is logical Or).
const STRESS_FIXED_ELSE: &str = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
            إذا صحيح {
                متغير ع = ص;
            } وإلا {
                متغير ف = ص;
            }
        } وإلا {
            متغير ك = س;
        }
    }
    "#;

// Corrected enum keyword (نوع, spec FEATURE_REGISTRY) + non-reserved name.
// NOTE: match constructor patterns `نتيجة_ق::نجح(ع)` are NOT supported by
// parse_match_pattern (Number/Identifier/bool/wildcard only).
const T_RESULT_FIXED_KEYWORD: &str = r#"
    نوع نتيجة_ق<ت, خ> { نجح(ت) فشل(خ) }
    دالة foo() {
        متغير ن = نتيجة_ق::نجح(5);
        طابق ن {
            _ => { }
        }
    }
    "#;

// RFC §5 R4 control claim: "same structure as stress_complex_if_else_ownership
// but with عدد (Copy) fails with the same scope-2 error". Tested on CORRECTED
// syntax (وإلا) + Copy — if this passes, the RFC control was a parse artifact.
const STRESS_FIXED_ELSE_COPY: &str = r#"
    دالة foo() {
        متغير س = 5;
        إذا صحيح {
            متغير ص = س;
            إذا صحيح {
                متغير ع = ص;
            } وإلا {
                متغير ف = ص;
            }
        } وإلا {
            متغير ك = س;
        }
    }
    "#;

// RFC §5 R4 probe claim: "type_result_unwrap (طابق نتيجة …): scope-2 error;
// renaming the variable makes it valid". On CORRECTED syntax, ownership must
// be valid (no scope-2 / no UseAfterMove).
const T_RESULT_FIXED_VALID: &str = r#"
    نوع نتيجة_ق<ت, خ> { نجح(ت) فشل(خ) }
    دالة foo() {
        متغير ن = نتيجة_ق::نجح(5);
        طابق ن {
            _ => { }
        }
    }
    "#;

fn run_probe(label: &str, source: &str) {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    println!("{} PARSE ERRORS: {:?}", label, parser.errors());
    drop(program);
}

#[test]
fn probe_type_result_exact() {
    let pass = run_ownership_pass(T_RESULT);
    println!("T_RESULT_EXACT VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_type_result_nocomment() {
    let pass = run_ownership_pass(T_RESULT_NOCOMMENT);
    println!("T_RESULT_NOCOMMENT VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_stress() {
    let pass = run_ownership_pass(STRESS);
    println!("STRESS VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_stress_fixed_else() {
    let pass = run_ownership_pass(STRESS_FIXED_ELSE);
    println!("STRESS_FIXED_ELSE VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_stress_fixed_else_copy() {
    let pass = run_ownership_pass(STRESS_FIXED_ELSE_COPY);
    println!("STRESS_FIXED_ELSE_COPY VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_type_result_fixed_valid() {
    let pass = run_ownership_pass(T_RESULT_FIXED_VALID);
    println!("T_RESULT_FIXED_VALID VALID: {}", pass.valid());
    for d in pass.diagnostics() {
        println!("DIAG: {:?}", d.message);
    }
}

#[test]
fn probe_parse_errors() {
    run_probe("T_RESULT", T_RESULT);
    run_probe("STRESS", STRESS);
    run_probe("STRESS_FIXED_ELSE", STRESS_FIXED_ELSE);
    run_probe("T_RESULT_FIXED_KEYWORD", T_RESULT_FIXED_KEYWORD);
    run_probe(
        "STRESS_MATCH_PASSING",
        r#"
        تعداد خيار { ب(عدد) ج(نص) }
        دالة foo() {
            متغير س = خيار.ب(5);
            طابق س {
                خيار.ب(ع) => {
                    متغير ص = ع;
                }
                خيار.ج(ن) => {
                    متغير ع = ن;
                }
            }
        }
        "#,
    );
}
