//! Team 1 — E3-F02 (type-annotation enforcement) adversarial INVESTIGATION probe.
//!
//! Investigation ONLY: this file only REPORTS (PASS/REJECT + differential legacy
//! vs arena verdicts). It does NOT modify any source and does NOT assert on
//! uncertain cases. The arena is the sole decision authority in
//! `shahin::check`, so "check verdict" here = what the green suite would see.
//!
//! === ORACLE (declared contract) ===
//! An explicit declared type annotation MUST be enforced against the
//! initializer's inferred type (P0-B). Additional common-sense rules derived
//! for this hunt:
//!   * An unknown/typ o annotation name is a hole: it must not silently
//!     disable enforcement (annotation → Unknown disarms the check).
//!   * Numeric coercion is allowed inside the numeric family ONLY.
//!   * The alias set of annotation names must match the legacy engine
//!     (legacy knows `عشري`/`منطقي`/`رقم`/`عدد64`/`بوليان`/...).
//!   * Generic/composite annotations must be enforced structurally
//!     (خيار<عدد> vs Zahl mismatch, nested خيار<خيار<عدد>> identity).
//!   * Function-call initializers are checked against the callee return type.
//!   * Later assignments to a declared variable are checked against the
//!     DECLARED annotation type (not re-inferred).
//!   * `ثابت` with an explicit type must enforce it too.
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
    legacy: Option<Vec<String>>, // None = panic
    arena: Option<Vec<String>>,  // None = panic
}

fn run_diff(src: &str) -> DiffVerdict {
    let parse_err = {
        let closed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let lexer = Lexer::new(src);
            let mut session = CompilerSession::default();
            let file_id = FileId::new();
            let mut parser = Parser::new(lexer, &mut session, file_id);
            parser.parse_program();
            !parser.errors().is_empty()
        }));
        closed.unwrap_or(true)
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

/// Mechanism pin: after full analysis, dump the LetStatement's annotation node
/// type and initializer node type for a given source (uses only public API).
fn debug_let_types(src: &str) {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let raw = parser.parse_program();
    let prog = normalize_program(&raw);
    for (label, p) in [("normalized", prog), ("raw", raw)] {
        eprintln!("  [{label}] let:");
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena_nodes, root) = convert_program(&p, &mut pool, &mut spans);
        let mut ann_strings: Vec<(NodeId, String)> = Vec::new();
        let mut values: Vec<(NodeId, NodeId)> = Vec::new();
        let mut let_names: Vec<shahin::intern::SymbolId> = Vec::new();
        if let Node::Program { statements, .. } = arena_nodes.get(root) {
            eprintln!("      stmt_count={}", statements.len());
            for &s in statements {
                if let Node::LetStatement {
                    name,
                    value,
                    type_annotation,
                    ..
                } = arena_nodes.get(s)
                {
                    let_names.push(*name);
                    values.push((*value, *value));
                    if let Some(ta) = type_annotation {
                        if let Node::TypeAnnotation { name: tname, .. } = arena_nodes.get(*ta) {
                            ann_strings.push((*ta, pool.get(*tname).to_string()));
                        }
                    }
                }
            }
        }
        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena_nodes, root);
        for (li, ta_id) in let_names.iter().enumerate() {
            eprintln!("      let[{}]_name_symbol={:?}", li, ta_id);
        }
        for (ta_id, ta_str) in &ann_strings {
            eprintln!("      ann_string={:?}", ta_str);
            eprintln!("      ann_node={:?}", arena_nodes.get(*ta_id));
            eprintln!("      ann_type={:?}", sema.node_types.get(ta_id));
        }
        for (value_id, _) in &values {
            eprintln!("      value_node={:?}", arena_nodes.get(*value_id));
            eprintln!("      value_type={:?}", sema.node_types.get(value_id));
        }
    }
}

fn run_debug_pins() {
    for src in [
        "متغير م: خيار<عدد> = بعض(1)",
        "متغير م: خيار<خيار<عدد>> = بعض(1); متغير ص: عدد = 99",
        "متغير أ: مصفوفة<مصفوفة<عدد>> = [1]",
        "متغير م: عدد = 1; متغير ص: عدد = 99",
    ] {
        eprintln!("--- MECH-PIN src={}", src);
        debug_let_types(src);
    }
}

fn run_audit() {
    let probes: &[Probe] = &[
        // ── Control anchors (known-green P0-B) ──────────────────────────
        Probe { name: "C1_num_annot_num_ok", src: "متغير س: عدد = 42", expect: "OK", note: "green p0b_num_annotated_num anchor" },
        Probe { name: "C2_num_annot_str_reject", src: "متغير س: عدد = \"مرحبا\"", expect: "REJECT", note: "green p0b_num_annotated_str anchor" },
        // ── CAT-A: unknown/typo annotation name ─────────────────────────
        Probe { name: "A1_typo_annotation_with_num", src: "متغير س: ورقة = 42", expect: "REJECT", note: "UNKNOWN annotation disarms check. Contract: typo must diagnose. Both legacy+arena likely ACCEPT via Unknown." },
        Probe { name: "A2_float_alias_str_val", src: "متغير س: عشري = \"مرحبا\"", expect: "REJECT", note: "KEY:عارية legacy knows عشري->Float (REJECT); arena type_name_to_kind lacks عشري -> Unknown -> ACCEPT." },
        Probe { name: "A3_float_alias_num_ok", src: "متغير س: عشري = 42", expect: "OK", note: "green p0b coercion test PASSES here — but arena accepts via Unknown fallback, NOT coercion. False-green flag." },
        Probe { name: "A4_bool_alias_num", src: "متغير س: منطقي = 42", expect: "REJECT", note: "legacy منطقي->Boolean REJECT; arena Unknown -> ACCEPT." },
        Probe { name: "A5_num_alias_str", src: "متغير س: رقم = \"نص\"", expect: "REJECT", note: "legacy رقم->Number REJECT; arena Unknown -> ACCEPT." },
        Probe { name: "A6_int64_alias_ok", src: "متغير س: عدد64 = 42", expect: "OK", note: "alias parity check: legacy Int64+Number coerce; arena Unknown -> ACCEPT (same verdict, wrong reason)." },
        // ── CAT-B: numeric-family coercion breadth ──────────────────────
        Probe { name: "B1_byte_annot_num", src: "متغير س: بايت = 42", expect: "OK", note: "legacy coerce Byte<->Number; arena types_compatible lacks Byte pair -> REJECT. REJECT_VALID candidate." },
        Probe { name: "B2_char_annot_num", src: "متغير س: حرف = 42", expect: "OK", note: "legacy coerce Char<->Number; arena lacks Char pair -> REJECT. REJECT_VALID candidate (soft)." },
        Probe { name: "B3_true_float_annot_num", src: "متغير س: عدد_عشري = 42", expect: "OK", note: "control: REAL float annotation (عدد_عشري) does enforce-Number coercion in arena (Number<->Float)." },
        Probe { name: "B4_true_float_annot_str", src: "متغير س: عدد_عشري = \"نص\"", expect: "REJECT", note: "control: real float annotation rejects Str in arena." },
        Probe { name: "B5_num_annot_byte", src: "متغير س: عدد = \"مرحبا\"", expect: "REJECT", note: "already-green control." },
        // ── CAT-C: generic/composite annotation enforcement ─────────────
        Probe { name: "C3_opt_num_annot_str", src: "متغير م: خيار<عدد> = \"نص\"", expect: "REJECT", note: "Optional<Number> vs Str. arena structural Optional(tid) != Str -> REJECT." },
        Probe { name: "C4_opt_num_annot_num", src: "متغير م: خيار<عدد> = 5", expect: "REJECT", note: "Optional<Number> vs Number -> REJECT." },
        Probe { name: "C5_opt_num_annot_some_ok", src: "متغير م: خيار<عدد> = بعض(1)", expect: "OK", note: "canonical Optional tid (E1-INST-3): annotation tid == some(1) tid -> ACCEPT. legacy may REJECT (bare خيار base unknown)." },
        Probe { name: "C6_opt_num_annot_none", src: "متغير م: خيار<عدد> = لا_شيء()", expect: "OK", note: "None valid for optional. arena accepts via Unknown wildcard (call unresolved) — weak reason. legacy unknown call -> Unknown too." },
        Probe { name: "C7_num_annot_some", src: "متغير س: عدد = بعض(1)", expect: "REJECT", note: "Number vs Optional<Number> -> REJECT." },
        Probe { name: "C8_nested_opt_identity", src: "متغير م: خيار<خيار<عدد>> = بعض(بعض(1))", expect: "OK", note: "nested Optional identity. arena resolve_element_kind recurses only for arrays -> inner Unknown -> Optional(Unknown) vs Optional(Optional(Number)) -> REJECT (REJECT_VALID candidate)." },
        Probe { name: "C9_opt_str_annot_some_str", src: "متغير م: خيار<نص> = بعض(\"مرحبا\")", expect: "OK", note: "Optional<Str> vs some(Str) -> ACCEPT." },
        Probe { name: "C10_nested_opt_swallows_stmt", src: "متغير م: خيار<خيار<عدد>> = بعض(1); متغير ص: عدد = 99", expect: "REJECT", note: "G1-FIXED: `>>` now closes two generic levels (annotation=`خيار<خيار<عدد>>`, initializer + following stmt PRESERVED, no code loss). Still REJECT semantically because Optional/Result unmodeled (G2)."},
        // ── CAT-D: function-call initializers ───────────────────────────
        Probe { name: "D1_fccall_str_into_num", src: "دالة نص_ف() -> نص { ارجع \"مرحبا\" } دالة main() -> عدد { متغير س: عدد = نص_ف(); ارجع 0 }", expect: "REJECT", note: "call return Str vs annot Number -> REJECT both." },
        Probe { name: "D2_fccall_str_into_str", src: "دالة نص_ف() -> نص { ارجع \"مرحبا\" } دالة main() -> نص { متغير س: نص = نص_ف(); ارجع س }", expect: "OK", note: "call return Str vs annot Str -> ACCEPT both." },
        Probe { name: "D3_fccall_num_into_opt", src: "دالة عدد_ف() -> عدد { ارجع 1 } دالة main() -> عدد { متغير س: خيار<عدد> = عدد_ف(); ارجع 0 }", expect: "REJECT", note: "Number call result vs Optional<Number> annot -> REJECT." },
        Probe { name: "D4_fc_unknown_ret_annotation", src: "دالة ملغ() -> ورقة { ارجع 42 } دالة main() -> عدد { متغير س: عدد = ملغ(); ارجع 0 }", expect: "REJECT", note: "fn return annotation unknown -> call type Unknown -> annotation check skipped -> ACCEPT (hole via Unknown)." },
        // ── CAT-E: reassignment against declared annotation ─────────────
        Probe { name: "E1_reassign_str_into_num", src: "متغير س: عدد = 1; س = \"نص\"", expect: "REJECT", note: "assignment vs declared Number. arena resolves ident->decl annot Number -> REJECT. legacy RETYPES var (accepts) -> documented (d)." },
        Probe { name: "E2_reassign_num_ok", src: "متغير س: عدد = 1; س = 2", expect: "OK", note: "control." },
        Probe { name: "E3_reassign_str_into_num_inferred", src: "متغير س = 1; س = \"نص\"", expect: "REJECT", note: "no annotation, inferred Number; arena still REJECTs (decl node type Number). stricter than legacy." },
        // ── CAT-F: bool/str exotic ──────────────────────────────────────
        Probe { name: "F1_bool_annot_cmp", src: "متغير س: منطق = 5 > 3", expect: "OK", note: "منطق -> Boolean (arena knows منطق); value cmp -> Boolean. ACCEPT both." },
        Probe { name: "F2_str_annot_cmp", src: "متغير س: نص = 1 < 2", expect: "REJECT", note: "Str vs Boolean -> REJECT both." },
        Probe { name: "F3_num_annot_true", src: "متغير س: عدد = صحيح", expect: "REJECT", note: "green p0b_num_annotated_bool control." },
        // ── CAT-G: shadowing re-annotation ──────────────────────────────
        Probe { name: "G1_shadow_redeclare_same_scope", src: "متغير س: عدد = 1; متغير س: نص = \"x\"", expect: "?", note: "same-scope redeclare. legacy define() -> 'معرّف مسبقاً' REJECT; arena has no dup-name check -> ACCEPT." },
        Probe { name: "G2_shadow_inner_scope", src: "متغير س: عدد = 1; اذا(صحيح) { متغير س: نص = \"x\" }", expect: "OK", note: "inner-scope shadowing should be ACCEPT (nested scope)." },
        // ── CAT-H: no-initializer declarations ──────────────────────────
        Probe { name: "H1_noinit_num", src: "متغير س: عدد", expect: "OK", note: "annotated no-init; convert fills value with TypeAnnotation node -> compatible." },
        Probe { name: "H2_noinit_opt", src: "متغير س: خيار<عدد>", expect: "OK", note: "annotated no-init with generic." },
        // ── CAT-I: const annotation enforcement ─────────────────────────
        Probe { name: "I1_const_annot_str_into_num", src: "ثابت س: عدد = \"نص\"", expect: "REJECT", note: "const annotation parsed but DROPPED in convert (Node::ConstStatement has no annotation) -> ACCEPT. Contract: must enforce." },
        // ── CAT-J: array annotation enforcement ─────────────────────────
        Probe { name: "J1_array_annot_num_ok", src: "متغير أ: مصفوفة<عدد> = [1, 2]", expect: "OK", note: "Array<Number> vs [1,2] -> ACCEPT (parse-permitting)." },
        Probe { name: "J2_array_annot_str_num", src: "متغير أ: مصفوفة<نص> = [1, 2]", expect: "REJECT", note: "Array<Str> vs Array<Number> -> REJECT." },
    ];

    let mut total = 0;
    let mut matched = 0;
    let mut print_only = 0;
    let mut acc_invalid: Vec<&Probe> = Vec::new();
    let mut rej_valid: Vec<&Probe> = Vec::new();
    let mut info_rows: Vec<String> = Vec::new();

    for p in probes {
        total += 1;
        let dv = run_diff(p.src);
        let check = check_verdict(p.src);
        let exp = p.expect == "OK";
        let act = check == "OK";
        let kind = if p.expect == "?" {
            "PRINT".to_string()
        } else if exp == act {
            "MATCH".to_string()
        } else if act {
            "ACCEPT_INVALID".to_string()
        } else {
            "REJECT_VALID".to_string()
        };

        let parse_repr = if dv.parse_err {
            "PARSE_ERR"
        } else {
            "parse-ok"
        };
        let leg = msg_repr(&dv.legacy);
        let are = msg_repr(&dv.arena);

        info_rows.push(format!(
            "[{}] check={} legacy={} arena={} expect={} {}\n      src={}\n      note={}",
            p.name,
            if p.expect == "?" {
                check.to_string()
            } else {
                format!("{} ({})", check, kind)
            },
            leg,
            are,
            p.expect,
            parse_repr,
            p.src,
            p.note
        ));

        if p.expect == "?" {
            print_only += 1;
        } else {
            if exp == act {
                matched += 1;
            } else if act {
                acc_invalid.push(p);
            } else {
                rej_valid.push(p);
            }
        }
    }

    eprintln!(
        "===== SH-AUDIT-E3-F02 (TEAM 1): {}/{} matched (print-only excluded) =====",
        matched,
        total - print_only
    );
    eprintln!("--- PER-PROBE ---");
    for row in &info_rows {
        eprintln!("{}", row);
    }
    eprintln!("--- ACCEPT_INVALID (arena accepted, oracle expected REJECT) ---");
    for p in &acc_invalid {
        eprintln!("  [{}] expect={} note={}", p.name, p.expect, p.note);
    }
    eprintln!("--- REJECT_VALID (arena rejected, oracle expected OK) ---");
    for p in &rej_valid {
        eprintln!("  [{}] expect={} note={}", p.name, p.expect, p.note);
    }
}

#[test]
fn sh_audit_e3_f02_team1() {
    run_debug_pins();
    run_audit();
}
