//! Team 2 — E3-G2 Result (`نتيجه<T,E>`) ADVERSARIAL CONTRACT + PRE-IMPLEMENTATION BASELINE.
//!
//! Investigation ONLY: this file only REPORTS (PASS/REJECT + differential legacy
//! vs arena verdicts + `shahin::check` verdict). It does NOT modify any source and
//! it does NOT assert on engine behavior (every expect is "?" — print-only). The
//! arena is the sole decision authority in `shahin::check`, so the check verdict
//! here = what the green suite would see.
//!
//! G1 (parser) is CLOSED: angle-bracket generic annotations parse in
//! var/fn-return/param/struct-field positions. G2 (this gate) is PRE-IMPLEMENTATION:
//! `نتيجه<T,E>` is NOT yet a first-class arena type and `نجاح`/`فشل` are
//! NOT yet recognized constructors. This suite records the BASELINE; the contract
//! report (`docs/compiler/e3-g2-team2-contract.md`) declares the director's matrix.
//!
//! === ORACLE (declared contract) ===
//! Model `نتيجه<T,E>` as a first-class generic type, at the same architectural
//! level as `خيار<T>`/`بعض`/`لا_شيء` (E1-INST-3 canonical identity):
//!   * نجاح(T) = Ok payload, T from payload / annotation; فشل(E) = Err payload.
//!   * `نتيجه<عدد، نص> = نجاح(42)` and `= فشل("x")` both ACCEPT.
//!   * Wrong payload REJECTED: نجاح("abc") into نتيجه<عدد، نص>; فشل(42) likewise.
//!   * Constructors are NOT interchangeable with each other, with Option
//!     (بعض/لا_شيء), or with bare numbers/strings: Result == Option identity is
//!     DISTINCT even for identical payloads.
//!   * `==` needs NO operator-logic edit; once نتاجه is a concrete type,
//!     same-type equality passes and cross-type equality fails automatically.
//!   * Return propagation: a نتيجه-returning fn may `ارجع نجاح(...)`/`فشل(...)`;
//!     a Result value (incl. a Result-returning call) is not a number.
//!   * Bare `متغير ر = نجاح(1)` must infer نتيجه<عدد, E> WITHOUT a lazy
//!     Unknown fallback.
//!
//! === TRIGGER (not the spec) ===
//! `e3_c15_result_eq_same_type_ok` (tests/e3_type_system_hardening.rs:626) is the
//! E3-F01 gate: it is REJECT pre-implementation because `نجاح` is an unresolvable
//! arena identifier (semantic_arena.rs:3860 `متغير غير معرّف: نجاح`). The gate is a
//! TRIGGER for this contract, NOT the contract itself; G2 must satisfy the matrix
//! above, of which the gate is one row (probe p9c replicates its exact source).
//!
//! Per-case differential verdict (legacy oracle) is printed so classification
//! (a) arena gap / (b) contract wrong / (c) legacy gap / (d) stricter-policy
//! can be done in the report. Error messages are printed as codepoint lists
//! (the Windows console mangles Arabic).

use shahin::ast_arena::Node;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, NodeId, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Probe {
    name: &'static str,
    src: &'static str,
    expect: &'static str, // "OK" | "REJECT" | "?" (print-only, not counted)
    note: &'static str,
}

struct DiffVerdict {
    parse_err: bool,
    parse_errors: Vec<String>,
    legacy: Option<Vec<String>>, // None = panic
    arena: Option<Vec<String>>,  // None = panic
}

fn run_diff(src: &str) -> DiffVerdict {
    let closed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let lexer = Lexer::new(src);
        let mut session = CompilerSession::default();
        let file_id = FileId::new();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        parser.parse_program();
        let es = parser.errors();
        let seen: Vec<String> = es.iter().map(|e| format!("{:?}", e)).collect();
        seen
    }));
    let (parse_err, parse_errors) = match closed {
        Ok(errs) => (!errs.is_empty(), errs),
        Err(_) => (true, vec!["<panic during parse>".to_string()]),
    };
    let legacy = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let lexer = Lexer::new(src);
        let mut session = CompilerSession::default();
        let file_id = FileId::new();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let program = parser.parse_program();
        let mut legacy = SemanticAnalyzer::new();
        legacy.analyze(&normalize_program(&program));
        legacy.errors()
    }))
    .ok();
    let arena = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let lexer = Lexer::new(src);
        let mut session = CompilerSession::default();
        let file_id = FileId::new();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let program = parser.parse_program();
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena_nodes, root_node_id) =
            convert_program(&normalize_program(&program), &mut pool, &mut spans);
        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena_nodes, root_node_id);
        sema.diagnostics.iter().map(|d| d.message.clone()).collect()
    }))
    .ok();
    DiffVerdict {
        parse_err,
        parse_errors,
        legacy,
        arena,
    }
}

fn check_verdict(src: &str) -> &'static str {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shahin::check(src)));
    match r {
        Ok(Ok(_)) => "OK",
        Ok(Err(_)) => "REJECT",
        Err(_) => "PANIC",
    }
}

fn cp(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i >= max {
            out.push_str("...");
            break;
        }
        out.push_str(&format!("{:x},", c as u32));
    }
    out
}

fn msg_repr(v: &Option<Vec<String>>) -> String {
    match v {
        None => "PANIC".to_string(),
        Some(ms) if ms.is_empty() => "ACCEPT".to_string(),
        Some(ms) => {
            let joined: Vec<String> = ms.iter().map(|m| cp(m, 40)).collect();
            format!("REJECT[{}]", joined.join(" ; "))
        }
    }
}

fn verdict_letter(v: &Option<Vec<String>>) -> &'static str {
    match v {
        None => "PANIC",
        Some(ms) if ms.is_empty() => "ACCEPT",
        Some(_) => "REJECT",
    }
}

/// Mechanism pin: annotation-string + arena node kind for the annotation and the
/// value node of a var-bound probe (uses only public API). This evidences the
/// baseline resolution (نتيجه<..> -> Unknown; نجاح call -> Unknown + error).
fn pin_annotation_and_value(src: &str) {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let prog = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena_nodes, root) = convert_program(&prog, &mut pool, &mut spans);
    let mut ann_rows: Vec<(NodeId, String, String)> = Vec::new(); // (ta_id, ann_str, node_dbg)
    let mut val_rows: Vec<(NodeId, String)> = Vec::new(); // (value_id, node_dbg)
    if let Node::Program { statements, .. } = arena_nodes.get(root) {
        for &s in statements {
            if let Node::LetStatement {
                value,
                type_annotation,
                ..
            } = arena_nodes.get(s)
            {
                if let Some(ta) = type_annotation {
                    if let Node::TypeAnnotation { name: tname, .. } = arena_nodes.get(*ta) {
                        ann_rows.push((
                            *ta,
                            format!("{:?}", pool.get(*tname)),
                            format!("{:?}", arena_nodes.get(*ta)),
                        ));
                    }
                }
                val_rows.push((*value, format!("{:?}", arena_nodes.get(*value))));
            }
        }
    }
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena_nodes, root);
    eprintln!("  MECH-PIN src={}", src);
    for (ta_id, ann_str, node_dbg) in &ann_rows {
        eprintln!(
            "      ann_str={} node={} ann_arena_type={:?}",
            ann_str,
            node_dbg,
            sema.node_types.get(ta_id)
        );
    }
    for (value_id, node_dbg) in &val_rows {
        eprintln!(
            "      value_node={} value_arena_type={:?}",
            node_dbg,
            sema.node_types.get(value_id)
        );
    }
}

fn run_pins() {
    for src in [
        "متغير ن: نتيجه<عدد، نص> = 1",
        "متغير ن: نتيجه<عدد، نص> = نجاح(42)",
        "متغير ر = نجاح(1)",
        "متغير ن: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1))",
    ] {
        pin_annotation_and_value(src);
    }
}

fn run_audit() {
    let probes: &[Probe] = &[
        // ── CTL: control anchors (Option / primitives; known behavior) ──
        Probe { name: "ctl1_opt_annot_some_ok",
            src: "متغير أ: خيار<عدد> = بعض(1)",
            expect: "?", note: "(a) contract OK — Option canonical identity (E1-INST-3). (b) observed: arena ACCEPT today; legacy observe." },
        Probe { name: "ctl2_option_eq_literals",
            src: "متغير س = بعض(1) == بعض(1)",
            expect: "?", note: "(a) contract OK — F01 D2 Option some==some acceptance is the model for Result. (b) observed: arena ACCEPT; legacy observe." },
        Probe { name: "ctl3_none_into_opt",
            src: "متغير أ: خيار<عدد> = لا_شيء()",
            expect: "?", note: "(a) contract OK — لا_شيء is the Option None. (b) observed: arena ACCEPT (Unknown wildcard path, weak)." },
        Probe { name: "ctl4_num_eq_control",
            src: "متغير أ: عدد = 1; متغير س = أ == أ",
            expect: "?", note: "(a) contract OK — concrete same-type == baseline. (b) observed: both ACCEPT." },

        // ── CAT-P: Result generic parsing (all annotation positions, G1) ──
        Probe { name: "p1a_var_annot_num_init",
            src: "متغير ن: نتيجه<عدد، نص> = 1",
            expect: "?", note: "(a) CONTRACT REJECT — annotation enforced once نتيجه is modeled (Result vs Number). (b) observed: legacy REJECT (Generic(نتيجة,[Num,Str]) vs Number, semantic/mod.rs:4137); arena ACCEPT via Unknown-annotation wildcard (semantic_arena.rs:2886) — FALSE-GREEN." },
        Probe { name: "p1b_fn_return_annot",
            src: "دالة ر() -> نتيجه<عدد، نص> { ارجع نجاح(1) }",
            expect: "?", note: "(a) CONTRACT OK — constructor satisfies declared Result return (F01 O1/v1). (b) observed: parse OK (G1); legacy+arena REJECT `نجاح` undefined (semantic/mod.rs:5342 / semantic_arena.rs:3860) — FALSE-RED." },
        Probe { name: "p1c_fn_param_annot",
            src: "دالة ر(ن: نتيجه<عدد، نص>) -> عدد { ارجع 0 }",
            expect: "?", note: "(a) contract parse+OK — param annotation parses and binds. (b) observed: parse OK; param ann -> Unknown (arena) / Generic (legacy); no constructor in body — observe verdicts." },
        Probe { name: "p1d_nested_2level",
            src: "متغير ن: نتيجه<نتيجه<عدد، نص>، منطق> = 1",
            expect: "?", note: "(a) CONTRACT REJECT — Result(Result(Num,Str),Bool) vs Number. (b) observed: parse OK post-G1 (`>>` folded); arena ACCEPT (Unknown ann); legacy REJECT." },
        Probe { name: "p1e_nested_3level",
            src: "متغير ن: نتيجه<نتيجه<نتيجه<عدد، نص>، نص>، منطق> = 1",
            expect: "?", note: "(a) CONTRACT REJECT — depth-3 nesting parses and is enforced. (b) observed: parse OK (depth-3 `>>>`), arena ACCEPT via Unknown." },
        Probe { name: "p1f_struct_field",
            src: "هيكل ح { القيمة: نتيجه<عدد، نص> } متغير ن: ح = ح { القيمة: نجاح(1) }",
            expect: "?", note: "(a) CONTRACT OK — struct-field annotation parses; نجاح(1) fills the نتيجه<T,E> field. (b) observed: parse OK; نجاح undefined -> REJECT both — FALSE-RED." },
        Probe { name: "p1g_opt_payload_type_param",
            src: "متغير ن: نتيجه<خيار<عدد>، نص> = نجاح(1)",
            expect: "?", note: "(a) CONTRACT REJECT — payload Number != T=خيار<عدد> (Option-shaped type parameter bound by payload). Mixed-nesting annotation نتيجه<خيار<..>> parses. (b) observed: parse OK (ann->Unknown in arena); legacy+arena REJECT for the WRONG reason (نجاح undefined)." },

        // ── CAT-C: positive constructors ────────────────────────────────
        Probe { name: "p2a_ok_const_num",
            src: "متغير ن: نتيجه<عدد، نص> = نجاح(42)",
            expect: "?", note: "(a) CONTRACT OK — نجاح(42) is Result Ok payload 42. (b) observed: REJECT both (`نجاح` undefined)." },
        Probe { name: "p2b_err_const_str",
            src: "متغير ن: نتيجه<عدد، نص> = فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT OK — فشل(\"x\") is Result Err payload. (b) observed: REJECT both (`فشل` undefined)." },
        Probe { name: "p2c_ok_in_fn_body_return",
            src: "دالة ر() -> نتيجه<عدد، نص> { ارجع نجاح(42) }",
            expect: "?", note: "(a) CONTRACT OK — explicit ارجع with نجاح. (b) observed: REJECT both (`نجاح` undefined)." },
        Probe { name: "p2d_err_in_fn_body_return",
            src: "دالة ر() -> نتيجه<عدد، نص> { ارجع فشل(\"خطأ\") }",
            expect: "?", note: "(a) CONTRACT OK — explicit ارجع with فشل. (b) observed: REJECT both (`فشل` undefined)." },

        // ── CAT-I: context inference (director-priority) ────────────────
        Probe { name: "p3a_infer_t_from_payload",
            src: "دالة ر() -> نتيجه<عدد، نص> { ارجع نجاح(42) } دالة م() -> عدد { متغير ح = ر(); ارجع 0 }",
            expect: "?", note: "(a) CONTRACT OK — T=عدد from payload 42, E=نص from annotation; call-site var ح binds Result. (b) observed: REJECT (`نجاح` undefined)." },
        Probe { name: "p3b_infer_e_from_payload",
            src: "دالة ر() -> نتيجه<عدد، نص> { ارجع فشل(\"خطأ\") } دالة م() -> عدد { متغير ح = ر(); ارجع 0 }",
            expect: "?", note: "(a) CONTRACT OK — E=نص from payload, T=عدد from annotation. (b) observed: REJECT (`فشل` undefined)." },
        Probe { name: "p3c_bare_ok_infer",
            src: "متغير ر = نجاح(1)",
            expect: "?", note: "(a) CONTRACT OK — bare نجاح(1) must infer نتيجه<عدد, E> WITHOUT lazy Unknown. (b) observed: REJECT both (`نجاح` undefined)." },
        Probe { name: "p3d_bare_err_infer",
            src: "متغير ر = فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT OK — bare فشل(\"x\") infers نتيجه<T, نص>. (b) observed: REJECT both (`فشل` undefined)." },
        Probe { name: "p3e_bare_ok_used_as_num",
            src: "متغير ر = نجاح(1); متغير س: عدد = ر",
            expect: "?", note: "(a) CONTRACT REJECT — Result value is not Number. (b) observed: REJECT both — currently for the WRONG reason (constructor undefined); must stay REJECT via type identity after G2." },

        // ── CAT-W: wrong payload rejection ──────────────────────────────
        Probe { name: "p4a_num_result_str_payload",
            src: "متغير ن: نتيجه<عدد، نص> = نجاح(\"abc\")",
            expect: "?", note: "(a) CONTRACT REJECT — payload Str != T=عدد. (b) observed: REJECT both — wrong reason (constructor)." },
        Probe { name: "p4b_err_payload_number",
            src: "متغير ن: نتيجه<عدد، نص> = فشل(42)",
            expect: "?", note: "(a) CONTRACT REJECT — payload Number != E=نص. (b) observed: REJECT both — wrong reason (constructor)." },

        // ── CAT-A: constructor/type compatibility ───────────────────────
        Probe { name: "p5a_ok_into_num",
            src: "متغير س: عدد = نجاح(1)",
            expect: "?", note: "(a) CONTRACT REJECT — نتيجه value into عدد ann. (b) observed: REJECT both — wrong reason." },
        Probe { name: "p5b_ok_into_option",
            src: "متغير م: خيار<عدد> = نجاح(1)",
            expect: "?", note: "(a) CONTRACT REJECT — Result not Optional. (b) observed: REJECT both — wrong reason." },
        Probe { name: "p5c_err_into_option",
            src: "متغير م: خيار<نص> = فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT REJECT — Result not Optional. (b) observed: REJECT both — wrong reason." },
        Probe { name: "p5d_err_into_num",
            src: "متغير س: عدد = فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT REJECT. (b) observed: REJECT both — wrong reason." },
        Probe { name: "p5e_some_into_result",
            src: "متغير ب: نتيجه<عدد، نص> = بعض(1)",
            expect: "?", note: "(a) CONTRACT REJECT — Option ارزش is not Result value. (b) observed: arena ACCEPT today (ann->Unknown wildcard) — FALSE-GREEN; legacy REJECT (Generic vs Optional). Watch DISAGREE." },
        Probe { name: "p5f_none_into_result",
            src: "متغير ب: نتيجه<عدد، نص> = لا_شيء()",
            expect: "?", note: "(a) CONTRACT REJECT — لا_شيء is Option None, not Result فشل. (b) observed: arena ACCEPT today (Unknown) — FALSE-GREEN; legacy REJECT. Watch DISAGREE." },

        // ── CAT-Q: Result equality (NO == logic edits allowed) ──────────
        Probe { name: "p6a_self_eq_var",
            src: "متغير أ = نجاح(1); متغير س = أ == أ",
            expect: "?", note: "(a) CONTRACT OK — same concrete Result type == (e3_c15 semantics). (b) observed: REJECT both (`نجاح` undefined) — FALSE-RED." },
        Probe { name: "p6b_eq_ok_ok",
            src: "متغير س = نجاح(1) == نجاح(1)",
            expect: "?", note: "(a) CONTRACT OK (F01 B1's positive twin). (b) observed: REJECT both — FALSE-RED." },
        Probe { name: "p6c_eq_err_err",
            src: "متغير س = فشل(\"x\") == فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT OK (F01 B2 positive). (b) observed: REJECT both — FALSE-RED." },
        Probe { name: "p6d_eq_ok_err_diff",
            src: "متغير س = نجاح(1) == فشل(1)",
            expect: "?", note: "(a) CONTRACT REJECT — Ok vs Err constructor kinds differ (F01 B3). (b) observed: REJECT — wrong reason (undefined)." },
        Probe { name: "p6e_eq_ok_payload_diff",
            src: "متغير س = نجاح(1) == نجاح(\"a\")",
            expect: "?", note: "(a) CONTRACT REJECT — T payloads differ (Number vs Str) (F01 B6). (b) observed: REJECT — wrong reason." },
        Probe { name: "p6f_eq_annot_diff_type",
            src: "متغير أ: نتيجه<عدد، نص> = نجاح(1); متغير ب: نتيجه<عدد، منطق> = نجاح(2); متغير س = أ == ب",
            expect: "?", note: "(a) CONTRACT REJECT — annotated E differs (نص vs منطق). (b) observed: REJECT — wrong reason." },

        // ── CAT-R: return propagation ───────────────────────────────────
        Probe { name: "p7a_if_branch_ok",
            src: "دالة ر(ب: منطق) -> نتيجه<عدد، نص> { اذا(ب) { ارجع نجاح(1) } ارجع فشل(\"x\") }",
            expect: "?", note: "(a) CONTRACT OK — if-branch returns نجاح, post-if returns فشل; every path a Result. (b) observed: REJECT both (constructors)." },
        Probe { name: "p7b_if_else_ok_err",
            src: "دالة ر(ب: منطق) -> نتيجه<عدد، نص> { اذا(ب) { ارجع نجاح(1) } غير { ارجع فشل(\"x\") } }",
            expect: "?", note: "(a) CONTRACT OK — if/else نجاح+فشل arms. (b) observed: REJECT both (constructors)." },
        Probe { name: "p7c_result_in_num_fn",
            src: "دالة ر() -> عدد { ارجع نجاح(42) }",
            expect: "?", note: "(a) CONTRACT REJECT — Result value in عدد-returning fn (F01 v5 shape). (b) observed: REJECT both — wrong reason." },
        Probe { name: "p7d_lossless_call_propagation",
            src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { ارجع نجاح(x) } دالة خارجية() -> نتيجه<عدد، نص> { ارجع قدِّر(1) }",
            expect: "?", note: "(a) CONTRACT OK — Result-returning call re-returned losslessly. (b) observed: REJECT both — wrong reason." },

        // ── CAT-D: Option/Result DISTINCTION (identity must differ) ─────
        Probe { name: "p8a_ok_vs_option_same_payload",
            src: "متغير أ: خيار<عدد> = بعض(1); متغير ب: نتيجه<عدد، نص> = نجاح(1)",
            expect: "?", note: "(a) CONTRACT OK — both valid; خيار<عدد> and نتيجه<عدد، نص> are DISTINCT types even for identical payload. (b) observed: REJECT (نجاح) — FALSE-RED." },
        Probe { name: "p8b_cross_cmp",
            src: "متغير أ: خيار<عدد> = بعض(1); متغير ب: نتيجه<عدد، نص> = نجاح(1); متغير س = أ == ب",
            expect: "?", note: "(a) CONTRACT REJECT — Option vs Result == (identity differs). (b) observed: REJECT — wrong reason." },
        Probe { name: "p8c_fail_payload_none",
            src: "متغير ب: نتيجه<عدد، نص> = فشل(لا_شيء())",
            expect: "?", note: "(a) CONTRACT REJECT — فشل payload must be E=نص; لا_شيء() is Option None. (b) observed: REJECT — wrong reason." },
        Probe { name: "p8d_fail_vs_none_interchange",
            src: "متغير س = لا_شيء() == فشل(\"x\")",
            expect: "?", note: "(a) CONTRACT REJECT — None and فشل are not interchangeable. (b) observed: REJECT — wrong reason." },

        // ── CAT-N: nested Result into generic containers ────────────────
        Probe { name: "p9a_option_of_result",
            src: "متغير م: خيار<نتيجه<عدد، نص>> = بعض(نجاح(1))",
            expect: "?", note: "(a) CONTRACT OK — Option containing Result. (b) observed: parse OK; REJECT both (نجاح)." },
        Probe { name: "p9b_result_of_option",
            src: "متغير م: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1))",
            expect: "?", note: "(a) CONTRACT OK — Result with Option payload (T=خيار<عدد>), E=نص. (b) observed: PARSE_ERR on this mixed-nesting annotation (نتيجه<خيار<..>>); REJECT both (نجاح). Watch: p1g/p9b share a parse gap." },
        Probe { name: "p9c_gate_call_shape",
            src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { ارجع نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
            expect: "?", note: "(a) CONTRACT OK — EXACT e3_c15 trigger shape (e3_type_system_hardening.rs:626-631); == on same concrete Result var. (b) observed: REJECT — `متغير غير معرّف: نجاح` — the gate is a TRIGGER, not the spec." },
        Probe { name: "p9d_call_mismatch_annot",
            src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { ارجع نجاح(x) } دالة main() -> عدد { متغير س: عدد = قدِّر(1); ارجع 0 }",
            expect: "?", note: "(a) CONTRACT REJECT — Result-returning call assigned to Number ann. (b) observed: REJECT — wrong reason." },
    ];

    let mut total = 0;
    let mut parse_fail = 0;
    let mut legacy_acc = 0;
    let mut legacy_rej = 0;
    let mut legacy_panic = 0;
    let mut arena_acc = 0;
    let mut arena_rej = 0;
    let mut arena_panic = 0;
    let mut check_ok = 0;
    let mut check_rej = 0;
    let mut check_panic = 0;
    let mut disagree: Vec<&Probe> = Vec::new();
    let mut check_panics: Vec<&Probe> = Vec::new();

    eprintln!("===== SH-AUDIT-E3-G2 (TEAM 2) RESULT BASELINE =====");
    for p in probes {
        total += 1;
        let dv = run_diff(p.src);
        let check = check_verdict(p.src);
        if dv.parse_err {
            parse_fail += 1;
        }
        match verdict_letter(&dv.legacy) {
            "ACCEPT" => legacy_acc += 1,
            "REJECT" => legacy_rej += 1,
            _ => legacy_panic += 1,
        }
        match verdict_letter(&dv.arena) {
            "ACCEPT" => arena_acc += 1,
            "REJECT" => arena_rej += 1,
            _ => arena_panic += 1,
        }
        match check {
            "OK" => check_ok += 1,
            "REJECT" => check_rej += 1,
            _ => check_panic += 1,
        }
        // legacy vs arena disagreement (only when both ran)
        if let (Some(l), Some(a)) = (&dv.legacy, &dv.arena) {
            if l.is_empty() != a.is_empty() {
                disagree.push(p);
            }
        }
        if check == "PANIC" {
            check_panics.push(p);
        }

        let parse_repr = if dv.parse_err {
            "PARSE_ERR"
        } else {
            "parse-ok"
        };
        eprintln!(
            "[{}] check={} legacy={} arena={} expect={} {}\n      src={}\n      note={}",
            p.name,
            check,
            msg_repr(&dv.legacy),
            msg_repr(&dv.arena),
            p.expect,
            parse_repr,
            p.src,
            p.note
        );
        if dv.parse_err {
            for pe in &dv.parse_errors {
                eprintln!("      parse_err_msg={}", cp(pe, 80));
            }
        }
    }

    eprintln!(
        "===== TOTALS: probes={} parse-err={} | legacy ACCEPT={} REJECT={} PANIC={} | arena ACCEPT={} REJECT={} PANIC={} | check OK={} REJECT={} PANIC={} =====",
        total,
        parse_fail,
        legacy_acc,
        legacy_rej,
        legacy_panic,
        arena_acc,
        arena_rej,
        arena_panic,
        check_ok,
        check_rej,
        check_panic
    );
    eprintln!(
        "--- LEGACY vs ARENA DISAGREEMENTS ({}): ---",
        disagree.len()
    );
    for p in &disagree {
        eprintln!(
            "  [{}] src={} | expect={} | note={}",
            p.name, p.src, p.expect, p.note
        );
    }
    if !check_panics.is_empty() {
        eprintln!("--- CHECK PANICS ({}): ---", check_panics.len());
        for p in &check_panics {
            eprintln!("  [{}] src={}", p.name, p.src);
        }
    }

    // Structural sanity ONLY — the matrix is print-only; the report declares the contract.
    assert!(
        probes.len() > 30,
        "probe suite must exceed 30 probes (got {})",
        probes.len()
    );
}

#[test]
fn sh_audit_e3_g2_team2_result() {
    run_pins();
    run_audit();
}
