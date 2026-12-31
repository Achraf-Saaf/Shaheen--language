//! ============================================================
//! FOUNDATION AUDIT SUITE — Shahin Compiler
//! تدقيق شامل لصلابة ونضج وقوة أساس لغة شاهين
//!
//! Pillars / الأعمدة:
//!   A — Lexer solidity (determinism / robustness / normalization)
//!   B — Parser robustness (grammar coverage / error recovery / deep nesting)
//!   C — Type system soundness (inference / rejection of ill-typed programs)
//!   D — Ownership & borrow checking (memory-safety core claim)
//!   E — MIR generation & multi-level verification
//!   F — Determinism (INV-DET: reproducible analysis)
//!   G — Robustness / No Internal Compiler Error on hostile input
//! ============================================================

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};

use shahin::ast::Program;
use shahin::ast_arena::Node;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::intern::{Arena, InternPool, NodeId, Span, SpanId, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_validator;
use shahin::nll;
use shahin::normalizer;
use shahin::ownership_context::OwnershipContext;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::token::Token;
use shahin::type_properties::TypeProperties;
use shahin::verifier::{self, VerifierLevel};

// ──────────────────────────────────────────────────────────────
// Shared harness
// ──────────────────────────────────────────────────────────────

fn lex_tokens(source: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(source);
    let mut out = Vec::new();
    for _ in 0..200_000 {
        let t = lexer.next_token();
        if matches!(t, Token::EOF) {
            break;
        }
        out.push(t);
    }
    out
}

fn does_not_panic<T>(f: impl FnOnce() -> T + std::panic::UnwindSafe) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(f)).ok()
}

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = Lexer::new(source);
    let mut _session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let parse_errors = parser.errors().clone();
    let normalized = normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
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
    if !parse_errors.is_empty() {
        pass.ctx.valid = false;
    }
    pass
}

fn convert_program(
    program: &Program,
    pool: &mut InternPool,
    spans: &mut SpanTable,
) -> (Arena<Node>, NodeId) {
    shahin::convert::convert_program(program, pool, spans)
}

fn run_mir(source: &str) -> Vec<MirFunction> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);
        let (mir, _diag) = generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut SemanticArena::new(),
        );
        mir
    })
}

fn mir_audit_summary(source: &str) -> (usize, usize, usize) {
    let mir = run_mir(source);
    let n = mir.len();
    let validated = mir_validator::validate_all_mir(&mir);
    let mut valid_count = 0;
    let mut err_count = 0;
    for (_, r) in &validated {
        if r.valid {
            valid_count += 1;
        }
        err_count += r.errors.len();
    }
    (n, valid_count, err_count)
}

// ──────────────────────────────────────────────────────────────
// Pillar A — Lexer solidity
// ──────────────────────────────────────────────────────────────

#[test]
fn A1_lexer_deterministic_on_varied_inputs() {
    let sources = [
        "",
        "متغير س = 5 + 3",
        "دالة جمع(س, ص) { ارجع س + ص }",
        "\"مرحبا بالعالم\"",
        "١٢٣ ٤٥٦",
        "متغير س = [1, 2, 3];",
        "اذا س > 0 { س = س - 1 } والا { س = 0 }",
        "// تعليق\nمتغير أ = 1 /* كتلي */ متغير ب = 2",
        "طالما صحيح { اطبع(\"حلقة\") }",
        "&س &متحرك ص |س ^ ص",
    ];
    for src in sources {
        let a = lex_tokens(src);
        let b = lex_tokens(src);
        assert_eq!(a, b, "lexer non-deterministic for input: {:?}", src);
    }
}

#[test]
fn A2_lexer_terminates_on_hostile_input() {
    let hostile = [
        "\"غير مغلق",
        "\"\\",
        "&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&&",
        "١٢٣٤٥٦٧٨٩٠١٢٣٤٥٦٧٨٩٠",
        "\u{10FFFF}\u{FFFE}@#$%",
        "متغير \"س\" = '",
    ];
    for src in hostile {
        let res = does_not_panic(|| lex_tokens(src));
        assert!(res.is_some(), "lexer panicked on hostile input: {:?}", src);
    }
}

#[test]
fn A3_lexer_basic_keyword_tokens() {
    let mut lexer = Lexer::new("متغير دالة ارجع اذا غير بينما لكل اكسر أكمل");
    let toks: Vec<String> = std::iter::repeat_with(|| lexer.next_token())
        .take_while(|t| !matches!(t, Token::EOF))
        .map(|t| format!("{:?}", t))
        .collect();
    assert_eq!(
        toks.len(),
        9,
        "expected 9 keyword tokens, got {}",
        toks.len()
    );
}

#[test]
fn A4_lexer_arabic_indic_numerals() {
    let toks = lex_tokens("١٢٣ ٠ ٤٥");
    assert_eq!(
        toks.len(),
        3,
        "arabic-indic numerals not tokenized correctly"
    );
}

#[test]
fn A5_lexer_arabic_normalization() {
    let with_hamza = lex_tokens("أهلا");
    let without = lex_tokens("اهلا");
    assert_eq!(
        with_hamza, without,
        "hamza normalization not applied consistently"
    );
    let t = &with_hamza[0];
    if let Token::Identifier(s) = t {
        assert_eq!(s, "اهلا", "expected normalized identifier 'اهلا'");
    } else {
        panic!("expected identifier token, got {:?}", t);
    }
}

#[test]
fn A6_lexer_unterminated_string_is_recoverable() {
    let toks = lex_tokens("متغير س = \"نص غير مغلق");
    assert!(
        !toks.is_empty(),
        "lexer produced no tokens for unterminated string"
    );
}

// ──────────────────────────────────────────────────────────────
// Pillar B — Parser robustness
// ──────────────────────────────────────────────────────────────

#[test]
fn B1_parser_accepts_valid_programs() {
    let valid = [
        "متغير س = 10",
        "دالة ف() { متغير س = 1; }",
        "متغير س = 5; طالما س > 0 { س = س - 1 }",
        "هيكل ن { قيم: عدد } متغير س = ن { قيم: 5 }",
        "نوع ل { احمر, اخضر }",
    ];
    for src in valid {
        let res = does_not_panic(|| shahin::check(src));
        assert!(res.is_some(), "check() panicked on valid input: {:?}", src);
        let ok = res.unwrap().is_ok();
        assert!(ok, "valid program rejected by parser/semantic: {:?}", src);
    }
}

#[test]
fn B2_parser_reports_errors_on_malformed_input() {
    let malformed = [
        "متغير س =",
        "دالة ف( {",
        "})}",
        "متغير س = 5 +",
        "اذا { س = 1",
    ];
    for src in malformed {
        let res = does_not_panic(|| shahin::check(src));
        assert!(
            res.is_some(),
            "check() panicked on malformed input: {:?}",
            src
        );
        let r = res.unwrap();
        assert!(
            r.is_err(),
            "malformed input should produce errors, not be accepted: {:?}",
            src
        );
    }
}

#[test]
fn B3_parser_handles_deeply_nested_blocks() {
    let mut src = String::from("دالة ف() {");
    for _ in 0..400 {
        src.push_str("{ ");
    }
    src.push_str("متغير س = 1;");
    for _ in 0..400 {
        src.push_str(" }");
    }
    src.push_str(" }");
    let res = does_not_panic(|| shahin::check(&src));
    assert!(
        res.is_some(),
        "deeply nested blocks caused a crash (likely stack overflow)"
    );
}

#[test]
fn B4_parser_handles_unbalanced_brackets() {
    let src = "دالة ف() {{{{{{{{{{{{{{{((((((((((((((((((((((((((((((((((((()))))))))))))))))))))))))))))))))}}}}}}}}}}}}}";
    let res = does_not_panic(|| shahin::check(src));
    assert!(res.is_some(), "unbalanced brackets caused a crash");
    assert!(res.unwrap().is_err(), "unbalanced brackets should error");
}

// ──────────────────────────────────────────────────────────────
// Pillar C — Type system soundness
// ──────────────────────────────────────────────────────────────

#[test]
fn C1_type_inference_accepts_well_typed() {
    let cases = [
        "متغير س = 42",
        "متغير ن = \"مرحبا\"",
        "متغير ص = صحيح",
        "متغير ع = 5 + 3 * 4",
        "دالة جمع(س, ص) { ارجع س + ص } متغير ن = جمع(1, 2)",
    ];
    for src in cases {
        let r = shahin::check(src);
        assert!(
            r.is_ok(),
            "well-typed program rejected: {:?} -> {:?}",
            src,
            r
        );
    }
}

#[test]
fn C2_rejects_undeclared_variable() {
    let r = shahin::check("متغير ص = س + 1");
    assert!(r.is_err(), "use of undeclared variable must be rejected");
}

#[test]
fn C3_rejects_undefined_function_call() {
    let r = shahin::check("متغير ص = دالة_غير_موجودة(1, 2)");
    assert!(r.is_err(), "call to undefined function must be rejected");
}

#[test]
fn C4_rejects_type_mismatch_in_arithmetic() {
    let r = shahin::check("متغير س = 5 + \"نص\"");
    assert!(
        r.is_err(),
        "adding number and string must be a type error (soundness)"
    );
}

#[test]
fn C5_rejects_string_used_as_number() {
    let r = shahin::check("متغير ن = \"abc\"; متغير س = ن * 2");
    assert!(
        r.is_err(),
        "using string as numeric operand must be rejected"
    );
}

// ──────────────────────────────────────────────────────────────
// Pillar D — Ownership & borrow checking (memory-safety core)
// ──────────────────────────────────────────────────────────────

#[test]
fn D1_ownership_valid_simple_program() {
    let pass = run_ownership_pass("دالة ف() { متغير س = 1 + 2; اطبع(س); }");
    assert!(pass.valid(), "valid program flagged as ownership-invalid");
}

#[test]
fn D2_ownership_rejects_use_after_move() {
    let pass = run_ownership_pass("دالة ف() { متغير س = \"مرحبا\"; متغير ص = س; اطبع(س); }");
    assert!(
        !pass.valid(),
        "USE-AFTER-MOVE not detected — memory-safety claim violated (INV-MEM-05)"
    );
}

#[test]
fn D3_ownership_rejects_double_move() {
    let pass =
        run_ownership_pass("دالة ف() { متغير س = \"مرحبا\"; متغير ص = س; متغير ع = س; اطبع(ص); }");
    assert!(
        !pass.valid(),
        "DOUBLE-MOVE not detected — memory-safety claim violated"
    );
}

#[test]
fn D4_ownership_rejects_conflicting_borrows() {
    let pass = run_ownership_pass(
        "دالة ف() { متغير س = \"مرحبا\"; متغير ر1 = &س; متغير ر2 = &متحرك س; اطبع(ر1); }",
    );
    assert!(
        !pass.valid(),
        "shared + mutable borrow conflict not detected (INV-MEM-07)"
    );
}

#[test]
fn D5_ownership_allows_multiple_shared_borrows() {
    let pass = run_ownership_pass(
        "دالة ف() { متغير س = \"مرحبا\"; متغير ر1 = &س; متغير ر2 = &س; اطبع(ر1); اطبع(ر2); }",
    );
    assert!(pass.valid(), "multiple shared borrows should be allowed");
}

#[test]
fn D6_ownership_nll_borrow_ends_before_reuse() {
    let pass =
        run_ownership_pass("دالة ف() { متغير س = \"مرحبا\"; { متغير ر = &س; اطبع(ر); } اطبع(س); }");
    assert!(
        pass.valid(),
        "NLL: borrow ending before reuse should be valid"
    );
}

#[test]
fn D7_ownership_rejects_partial_move_then_whole_use() {
    let pass = run_ownership_pass(
        "دالة ف() { هيكل ن { قيم: نص } متغير س = ن { قيم: \"ا\" }; متغير ج = س.قيم; اطبع(س); }",
    );
    assert!(
        !pass.valid(),
        "partial move of struct field followed by whole-use not detected (diagnostics: {:?})",
        pass.diagnostics()
    );
}

#[test]
fn D9_ownership_context_conflicting_borrow() {
    let mut ctx = OwnershipContext::new();
    let pool = &mut InternPool::new();
    let mut spans = SpanTable::new();
    let mut arena = Arena::new();
    let span: SpanId = spans.alloc(Span::dummy());
    let node = arena.alloc(Node::NumberLiteral { value: 1, span });
    let name = pool.intern("س");
    let var_id = ctx.declare_variable(
        name,
        node,
        0,
        0,
        span,
        false,
        "س",
        TypeProperties::move_type(),
    );
    assert!(ctx.borrow_shared(var_id, node, shahin::ownership::Location::dummy()));
    let mutable_ok = ctx.borrow_mutable(var_id, node, shahin::ownership::Location::dummy());
    assert!(
        !mutable_ok,
        "mutable borrow under active shared borrow must be rejected"
    );
}

#[test]
fn D10_ownership_partial_move_detected() {
    let pass = run_ownership_pass(
        "دالة ف() { هيكل ن { قيم: نص } متغير س = ن { قيم: \"ا\" }; متغير ج = س.قيم; اطبع(س.قيم); }",
    );
    assert!(
        !pass.valid(),
        "reading a moved non-Copy field should be rejected (diagnostics: {:?})",
        pass.diagnostics()
    );
}

#[test]
fn D11_ownership_partial_move_untouched_field_ok() {
    let pass = run_ownership_pass(
        "دالة ف() { هيكل ن { أ: نص, ب: نص } متغير س = ن { أ: \"ا\", ب: \"ب\" }; متغير ج = س.أ; متغير ص = س.ب; }",
    );
    assert!(
        pass.valid(),
        "using untouched fields after partial move should be valid (diagnostics: {:?})",
        pass.diagnostics()
    );
}

// ──────────────────────────────────────────────────────────────
// Pillar E — MIR generation & multi-level verification
// ──────────────────────────────────────────────────────────────

fn assert_mir_pipeline_clean(source: &str, label: &str) {
    let mir = run_mir(source);
    assert!(
        !mir.is_empty(),
        "[{}] MIR generation produced no functions",
        label
    );

    for f in &mir {
        let name = f.name.clone().unwrap_or_else(|| "<anon>".to_string());
        let validated = mir_validator::validate_mir_function(f);
        assert!(
            validated.valid,
            "[{}] structural MIR validation failed for '{}': {:?}",
            label, name, validated.errors
        );
        let results = verifier::validate_mir_at_levels(
            f,
            &[VerifierLevel::Structural, VerifierLevel::Ownership],
        );
        for r in &results {
            assert!(
                r.valid,
                "[{}] verifier({:?}) failed for '{}': {:?}",
                label, r.level, name, r.errors
            );
        }
        let own_errs = nll::validate_ownership(f);
        assert!(
            own_errs.is_empty(),
            "[{}] NLL ownership errors in '{}': {:?}",
            label,
            name,
            own_errs
        );
    }
}

#[test]
fn E1_mir_arithmetic_pipeline_clean() {
    assert_mir_pipeline_clean("دالة ف() { متغير س = 5 + 3 * 2; ارجع س; }", "E1");
}

#[test]
fn E2_mir_control_flow_pipeline_clean() {
    assert_mir_pipeline_clean(
        "دالة ف() { متغير س = 10; اذا س > 5 { س = س + 1 } والا { س = 0 } ارجع س; }",
        "E2",
    );
}

#[test]
fn E3_mir_loop_pipeline_clean() {
    assert_mir_pipeline_clean(
        "دالة ف() { متغير س = 0; طالما س < 10 { س = س + 1 } ارجع س; }",
        "E3",
    );
}

#[test]
fn E4_mir_struct_pipeline_clean() {
    assert_mir_pipeline_clean(
        "هيكل ن { قيم: عدد } دالة ف() { متغير س = ن { قيم: 5 }; ارجع س.قيم; }",
        "E4",
    );
}

#[test]
fn E5_mir_function_call_pipeline_clean() {
    assert_mir_pipeline_clean(
        "دالة جمع(س, ص) { ارجع س + ص } دالة ف() { متغير ن = جمع(2, 3); ارجع ن; }",
        "E5",
    );
}

#[test]
fn E6_mir_summary_deterministic() {
    let src = "دالة ف() { متغير س = 1; طالما س < 5 { س = س + 1 } ارجع س; }";
    let a = mir_audit_summary(src);
    let b = mir_audit_summary(src);
    assert_eq!(a, b, "MIR audit summary non-deterministic");
}

#[test]
fn E7_mir_nested_function_calls() {
    assert_mir_pipeline_clean(
        "دالة مضاعف(س) { ارجع س * 2 } دالة ف() { متغير ن = مضاعف(5); متغير ص = مضاعف(ن); ارجع ص; }",
        "E7",
    );
}

#[test]
fn E8_mir_function_with_struct_param() {
    assert_mir_pipeline_clean(
        "هيكل ن { قيم: عدد } دالة ضاعف_قيمة(م) { ارجع م.قيم * 2 } دالة ف() { متغير س = ن { قيم: 10 }; متغير ص = ضاعف_قيمة(س); ارجع ص; }",
        "E8",
    );
}

#[test]
fn E9_mir_function_returning_struct() {
    assert_mir_pipeline_clean(
        "هيكل ن { قيم: عدد } دالة صنع(ق) { ارجع ن { قيم: ق } } دالة ف() { متغير س = صنع(42); ارجع س.قيم; }",
        "E9",
    );
}

#[test]
fn E10_mir_chained_calls() {
    assert_mir_pipeline_clean(
        "دالة أ(س) { ارجع س + 1 } دالة ب(س) { ارجع أ(أ(س)) } دالة ف() { متغير ن = ب(10); ارجع ن; }",
        "E10",
    );
}

// ──────────────────────────────────────────────────────────────
// Pillar F — Determinism (INV-DET)
// ──────────────────────────────────────────────────────────────

#[test]
fn F1_check_deterministic() {
    let sources = [
        "متغير س = 5 + 3",
        "دالة ف() { متغير س = \"مرحبا\"; متغير ص = س; اطبع(س); }",
        "متغير ص = دالة_غير_موجودة()",
    ];
    for src in sources {
        let a = shahin::check(src);
        let b = shahin::check(src);
        assert_eq!(
            a.is_ok(),
            b.is_ok(),
            "check() non-deterministic for: {:?}",
            src
        );
    }
}

#[test]
fn F2_lexer_deterministic_across_runs() {
    let src = "متغير س = [1, 2, 3]; اذا س > 0 { س = س - 1 }";
    let a = lex_tokens(src);
    let b = lex_tokens(src);
    assert_eq!(a, b);
}

// ──────────────────────────────────────────────────────────────
// Pillar G — Robustness / No ICE on hostile input
// ──────────────────────────────────────────────────────────────

fn seeded_rng(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn fuzz_corpus(seed: u64) -> Vec<String> {
    let frags = [
        "متغير ",
        "س",
        "ص",
        " = ",
        "5",
        "1",
        " \"نص\"",
        " + ",
        " - ",
        " * ",
        "(",
        ")",
        "{",
        "}",
        ";",
        "دالة ف(",
        ")",
        "{ متغير س = 1; }",
        " ارجع س",
        " اذا س > 0 {",
        " } والا {",
        " طالما س > 0 {",
        " اطبع(س)",
        " س = س + 1",
        "عدد",
        "نص",
        "صحيح",
        "\n",
        "&س",
        "&متحرك س",
        "، ",
    ];
    let mut out = Vec::new();
    let mut s = seed;
    for _ in 0..250 {
        let mut prog = String::new();
        let n = 5 + (seeded_rng(&mut s) % 20) as usize;
        for _ in 0..n {
            let idx = (seeded_rng(&mut s) % frags.len() as u64) as usize;
            prog.push_str(frags[idx]);
        }
        out.push(prog);
    }
    out
}

#[test]
fn G1_fuzz_no_compiler_panic() {
    let corpus = fuzz_corpus(0x9E3779B9);
    let mut panics = 0;
    let mut ok = 0;
    let mut err = 0;
    for src in &corpus {
        match does_not_panic(|| shahin::check(src)) {
            Some(r) => match r {
                Ok(_) => ok += 1,
                Err(_) => err += 1,
            },
            None => panics += 1,
        }
    }
    assert_eq!(
        panics,
        0,
        "compiler panicked on {} / {} fuzz inputs",
        panics,
        corpus.len()
    );
    assert!(
        ok + err == corpus.len(),
        "every input must resolve to Ok or Err, not a panic"
    );
}

#[test]
fn G2_empty_and_trivial_inputs_no_panic() {
    let trivial = ["", "   ", "// تعليق فقط", "/* كتلة */", "\n\n\n", "   \t  "];
    for src in trivial {
        let res = does_not_panic(|| shahin::check(src));
        assert!(
            res.is_some(),
            "check() panicked on trivial input: {:?}",
            src
        );
    }
}

#[test]
fn G3_lexer_no_panic_on_garbage_corpus() {
    let corpus = fuzz_corpus(0x1234ABCD);
    let mut panics = 0;
    for src in &corpus {
        if does_not_panic(|| lex_tokens(src)).is_none() {
            panics += 1;
        }
    }
    assert_eq!(
        panics,
        0,
        "lexer panicked on {} / {} garbage inputs",
        panics,
        corpus.len()
    );
}

#[test]
fn G4_very_long_single_line_no_panic() {
    let mut src = String::from("متغير س = 0;");
    for _ in 0..50_000 {
        src.push_str(" س = س + 1;");
    }
    let res = does_not_panic(|| shahin::check(&src));
    assert!(res.is_some(), "very long input caused a crash");
}
