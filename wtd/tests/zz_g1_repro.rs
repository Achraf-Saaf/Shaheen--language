//! G1/F02-1 REPRO: `>>` inside nested generic annotation swallows code.
//! Confirms parse-level state BEFORE the parser fix (investigation evidence).

use shahin::ast::{Statement, VarStatement};
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

struct Info {
    stmts: usize,
    var_types: Vec<String>,
    normalized: usize,
}

fn inspect(src: &str) -> Info {
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(Lexer::new(src), &mut session, file_id);
    let program = parser.parse_program();

    let mut var_types = Vec::new();
    for s in &program.statements {
        if let Some(v) = s.as_any().downcast_ref::<VarStatement>() {
            var_types.push(
                v.var_type
                    .as_ref()
                    .map(|t| t.value.clone())
                    .unwrap_or_default(),
            );
        }
    }
    let normalized = normalize_program(&program);
    Info {
        stmts: program.statements.len(),
        var_types,
        normalized: normalized.statements.len(),
    }
}

#[test]
fn zz_g1_repro() {
    let cases: &[(&str, &str)] = &[
        (
            "C10_nested_opt",
            "متغير م: خيار<خيار<عدد>> = بعض(1); متغير ص: عدد = 99",
        ),
        ("C10b_nested_array", "متغير أ: مصفوفة<مصفوفة<عدد>> = [1]"),
        (
            "ctrl_single_generic",
            "متغير م: خيار<عدد> = بعض(1); متغير ص: عدد = 99",
        ),
        ("ctrl_no_generic", "متغير ص: عدد = 99"),
    ];
    for (name, src) in cases {
        let info = inspect(src);
        println!(
            "[{name}] stmts={} var_types={:?} normalized={}",
            info.stmts, info.var_types, info.normalized
        );
    }
}
