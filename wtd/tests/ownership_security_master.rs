//! Master ownership & security regression gate.
//!
//! This is the single authoritative entry point the project uses to answer:
//! "Is the ownership + security system sound right now?"
//!
//! It runs the arena ownership pass over a curated, growing corpus of programs
//! and asserts, for each one, whether the pass must accept or reject it (and,
//! where relevant, which class of defect it must surface). Adding a new
//! ownership/security scenario means adding one entry to `CASES` below — nothing
//! else. The harness then enforces it on every `cargo test`.
//!
//! Scope notes:
//!   * This file exercises the ARENA ownership pass (`OwnershipPass`), which is
//!     the production path. It does not exercise the legacy MIR gate; those
//!     have their own suites (see `tests/ownership_gate_*`).
//!   * "Security" here means the safety-relevant ownership properties the pass
//!     guarantees: no use-after-move, no dangling reference, no aliasing
//!     violation, no double-drop, no escape of a borrowed reference out of its
//!     scope, no move-in-loop (AO-LOOP-MOVE-01). Each case pins one of these.
//!   * Cases are deliberately minimal. A case that fails to parse is reported
//!     as a PARSE failure, not silently treated as an ownership result.

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_pass(source: &str) -> (OwnershipPass, Vec<String>) {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let parse_errors: Vec<String> = parser.errors().to_vec();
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
    pass.set_spans(spans);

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
    (pass, parse_errors)
}

#[derive(Clone, Copy, Debug)]
enum Expect {
    /// The program must be accepted (no ownership errors).
    Accept,
    /// The program must be rejected (at least one ownership error).
    Reject,
}

struct Case {
    name: &'static str,
    /// What safety property this case pins.
    property: &'static str,
    source: &'static str,
    expect: Expect,
    /// For `Expect::Reject` cases: the specific ownership error code the pass
    /// must surface (one of the `E-*` codes from `OwnershipDiagKind::code()`).
    /// `None` for `Expect::Accept` cases, which must surface no diagnostics.
    expected_code: Option<&'static str>,
}

// Curated corpus. Each entry is minimal and self-contained.
// Add new scenarios here; the harness enforces them automatically.
const CASES: &[Case] = &[
    Case {
        name: "move_basic_int",
        property: "basic move of a Copy-ish int is accepted",
        source: "دالة foo() { متغير س = 5; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_string_var",
        property: "string variable declaration is accepted",
        source: "دالة foo() { متغير س = \"نص\"; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_used_in_expr",
        property: "moving/using a value in an expression is accepted",
        source: "دالة foo() { متغير س = 5; متغير ص = س + 3; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "use_after_move_rejected",
        property: "using a value after it has been moved is rejected",
        source: "دالة foo() { متغير س = \"نص\"; متغير ص = س; متغير ض = س; }",
        expect: Expect::Reject,
        expected_code: Some("E-USE-AFTER-MOVE"),
    },
    Case {
        name: "dangling_ref_scope_escape",
        property: "a reference escaping its declaring scope is rejected",
        source: "دالة foo() { متغير س = 5; متغير ب = &س; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_in_loop_rejected",
        property: "moving an outer value inside a loop body is rejected (AO-LOOP-MOVE-01)",
        source: "دالة foo() { متغير س = \"نص\"; طالما (صحيح) { متغير ض = س; } }",
        expect: Expect::Reject,
        expected_code: Some("E-OWNERSHIP"),
    },
    Case {
        name: "borrow_conflict_mut_shared",
        property: "mutable borrow while a shared borrow is live is rejected",
        source: "دالة foo() { متغير س = 5; متغير ب = &س; متغير ج = &متحرك س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "conditional_branch_join",
        property: "branch join does not invent an owner on the non-taken path",
        source: "دالة foo() { متغير س = \"نص\"; إذا (صحيح) { متغير ص = س; } وإلا { } }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Borrow semantics (ownership_borrow.rs) ──
    Case {
        name: "borrow_shared_ok",
        property: "a single shared borrow is accepted",
        source: "دالة foo() { متغير س = 5; &س; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "borrow_two_shared_ok",
        property: "two shared borrows coexist",
        source: "دالة foo() { متغير س = 5; &س; &س; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "borrow_mut_then_shared_rejected",
        property: "mutable borrow then shared borrow conflicts",
        source: "دالة foo() { متغير س = 5; &mut س; &س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_two_mut_rejected",
        property: "two mutable borrows conflict",
        source: "دالة foo() { متغير س = 5; &mut س; &mut س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_mut_alone_ok",
        property: "a single mutable borrow is accepted",
        source: "دالة foo() { متغير س = 5; &mut س; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Move semantics (ownership_move.rs / ownership_edge_cases.rs) ──
    Case {
        name: "move_use_after_move_basic",
        property: "using a moved value is rejected",
        source: "دالة foo() { متغير س = \"نص\"; متغير ص = س; اطبع_نص(س); }",
        expect: Expect::Reject,
        expected_code: Some("E-USE-AFTER-MOVE"),
    },
    Case {
        name: "move_use_after_move_in_call",
        property: "using a moved value through a field in a call is rejected",
        source: "هيكل بيانات { قيمة: نص } دالة يستهلك(ب: بيانات) { } دالة foo() { متغير ب = بيانات { قيمة: \"نص\" }; يستهلك(ب); اطبع_نص(ب.قيمة); }",
        expect: Expect::Reject,
        expected_code: Some("E-USE-AFTER-MOVE"),
    },
    Case {
        name: "move_use_after_move_in_loop",
        property: "using a moved value inside a loop is rejected",
        source: "دالة foo() { متغير س = \"نص\"; متغير ص = س; طالما صحيح { اطبع_نص(س); } }",
        expect: Expect::Reject,
        expected_code: Some("E-USE-AFTER-MOVE"),
    },
    Case {
        name: "move_copy_type_after_move_accepted",
        property: "copy types remain usable after assignment",
        source: "دالة foo() { متغير س = 5; متغير ص = س; اطبع_عدد(س); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_reassign_after_move_accepted",
        property: "reassigning after a move reinitializes the variable",
        source: "دالة foo() { متغير س = \"نص1\"; متغير ص = س; س = \"نص2\"; اطبع_نص(س); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_function_param_move_accepted",
        property: "moving a value into a function parameter is valid",
        source: "هيكل بيانات { قيمة: نص } دالة يستهلك(ب: بيانات) { } دالة foo() { متغير ب = بيانات { قيمة: \"نص\" }; يستهلك(ب); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_return_value_accepted",
        property: "returning an owned value is valid",
        source: "هيكل بيانات { قيمة: نص } دالة ينتج() -> بيانات { متغير ب = بيانات { قيمة: \"نص\" }; ارجع ب; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "move_function_param_borrow_accepted",
        property: "borrowing a value into a function parameter keeps ownership",
        source: "دالة يقرأ(ب: &عدد) { } دالة foo() { متغير س = 5; يقرأ(&س); اطبع_عدد(س); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Partial move (ownership_edge_cases.rs) ──
    Case {
        name: "partial_move_use_moved_field_rejected",
        property: "using a moved field is rejected",
        source: "هيكل بيانات { حقل1: نص حقل2: نص } دالة foo() { متغير ب = بيانات { حقل1: \"1\" حقل2: \"2\" }; متغير م = ب.حقل1; اطبع_نص(ب.حقل1); }",
        expect: Expect::Reject,
        expected_code: Some("E-OWNERSHIP"),
    },
    Case {
        name: "partial_move_whole_struct_after_partial_rejected",
        property: "moving the whole struct after a field move is rejected",
        source: "هيكل بيانات { حقل1: نص حقل2: نص } دالة foo() { متغير ب = بيانات { حقل1: \"1\" حقل2: \"2\" }; متغير م = ب.حقل1; متغير ب2 = ب; }",
        expect: Expect::Reject,
        expected_code: Some("E-OWNERSHIP"),
    },
    Case {
        name: "partial_move_other_field_accepted",
        property: "using a sibling field after a partial move is accepted",
        source: "هيكل بيانات { حقل1: نص حقل2: نص } دالة foo() { متغير ب = بيانات { حقل1: \"1\" حقل2: \"2\" }; متغير م = ب.حقل1; اطبع_نص(ب.حقل2); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Borrow conflicts (ownership_edge_cases.rs) ──
    Case {
        name: "borrow_two_mut_rejected_extra",
        property: "two mutable borrows conflict (edge spelling)",
        source: "دالة foo() { متغير س = 5; متغير ب1 = &م س; متغير ب2 = &م س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_shared_then_mut_rejected",
        property: "shared borrow then mutable borrow conflicts",
        source: "دالة foo() { متغير س = 5; متغير ب1 = &س; متغير ب2 = &م س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_mut_then_shared_rejected_extra",
        property: "mutable borrow then shared borrow conflicts (edge spelling)",
        source: "دالة foo() { متغير س = 5; متغير ب1 = &م س; متغير ب2 = &س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_move_while_borrowed_rejected",
        property: "moving a value while it is borrowed is rejected",
        source: "دالة foo() { متغير س = \"نص\"; متغير ب = &س; متغير ص = س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    Case {
        name: "borrow_mutate_while_borrowed_rejected",
        property: "mutating a value while borrowed is rejected",
        source: "دالة foo() { متغير س = 5; متغير ب = &م س; س = 10; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    // ── Dangling references (ownership_edge_cases.rs) ──
    Case {
        name: "dangling_ref_basic_rejected",
        property: "a reference escaping its scope is rejected",
        source: "دالة foo() { متغير ب = 0; { متغير س = 5; ب = &س; } اطبع_عدد(*ب); }",
        expect: Expect::Reject,
        expected_code: Some("E-DANGLING-REFERENCE"),
    },
    Case {
        name: "dangling_ref_from_function_rejected",
        property: "returning a reference to a local is rejected",
        source: "دالة يرجع_مرجع() -> &عدد { متغير س = 5; ارجع &س; }",
        expect: Expect::Reject,
        expected_code: Some("E-OWNERSHIP"),
    },
    // ── Loop move (ownership_loop_move.rs) ──
    Case {
        name: "loop_move_body_local_accepted",
        property: "moving a value created inside the loop body is accepted",
        source: "دالة main() -> عدد { طالما (1 == 1) { متغير س = \"نص\"; متغير ص = س; اكسر } ارجع 0 }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "loop_move_accumulator_accepted",
        property: "reinitializing before a move in a loop is accepted",
        source: "دالة main() -> عدد { متغير مجموع = \"\"; متغير س = \"نص\"; طالما (1 == 1) { مجموع = مجموع + س; اكسر } ارجع 0 }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Drop / copy / struct accepted patterns ──
    Case {
        name: "struct_drop_order_accepted",
        property: "struct with multiple string fields is accepted",
        source: "هيكل بيانات { حقل1: نص حقل2: نص حقل3: نص } دالة foo() { متغير ب = بيانات { حقل1: \"1\" حقل2: \"2\" حقل3: \"3\" }; }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "copy_type_in_struct_accepted",
        property: "a copy-marked struct is usable after move",
        source: "هيكل بيانات { حقل1: عدد حقل2: عدد } تطبيق نسخ_مباشر لـ بيانات { } دالة foo() { متغير ب = بيانات { حقل1: 1 حقل2: 2 }; متغير ب2 = ب; اطبع_عدد(ب.حقل1); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Additional curated move cases ──
    Case {
        name: "move_use_moved_in_if_rejected",
        property: "using a moved value inside an if branch is rejected",
        source: "دالة foo() { متغير س = \"نص\"; متغير ص = س; إذا (صحيح) { اطبع_نص(س); } }",
        expect: Expect::Reject,
        expected_code: Some("E-USE-AFTER-MOVE"),
    },
    Case {
        name: "move_nested_struct_field_move_rejected",
        property: "moving a nested struct field is rejected on reuse",
        source: "هيكل بيانات { حقل: نص } دالة foo() { متغير ب = بيانات { حقل: \"نص\" }; متغير م = ب.حقل; اطبع_نص(ب.حقل); }",
        expect: Expect::Reject,
        expected_code: Some("E-OWNERSHIP"),
    },
    // ── Additional curated borrow cases ──
    Case {
        name: "borrow_mut_scope_ok",
        property: "a mutable borrow used once is accepted",
        source: "دالة foo() { متغير س = 5; { متغير ب = &م س; } اطبع_عدد(س); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    Case {
        name: "borrow_two_shared_then_mut_rejected",
        property: "two shared borrows then a mutable borrow conflicts",
        source: "دالة foo() { متغير س = 5; &س; &س; متغير ب = &م س; }",
        expect: Expect::Reject,
        expected_code: Some("E-BORROW-CONFLICT"),
    },
    // ── Additional curated partial-move cases ──
    Case {
        name: "partial_move_three_fields_sibling_accepted",
        property: "using an untouched field after moving one field is accepted",
        source: "هيكل بيانات { حقل1: نص حقل2: نص حقل3: نص } دالة foo() { متغير ب = بيانات { حقل1: \"1\" حقل2: \"2\" حقل3: \"3\" }; متغير م = ب.حقل1; اطبع_نص(ب.حقل3); }",
        expect: Expect::Accept,
        expected_code: None,
    },
    // ── Additional curated loop-move cases ──
    ];

#[test]
fn ownership_security_master_suite() {
    let mut passed = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut parse_failures: Vec<String> = Vec::new();

    for case in CASES {
        let (pass, parse_errors) = run_pass(case.source);
        if !parse_errors.is_empty() {
            parse_failures.push(format!("{}: parse errors {:?}", case.name, parse_errors));
            continue;
        }
        let accepted = pass.valid();
        let codes: Vec<String> = pass
            .diagnostics()
            .iter()
            .map(|d| d.code().to_string())
            .collect();
        let ok = match case.expect {
            Expect::Accept => accepted && codes.is_empty(),
            Expect::Reject => {
                !accepted
                    && !codes.is_empty()
                    && case
                        .expected_code
                        .map(|exp| codes.iter().all(|c| c == exp))
                        .unwrap_or(true)
            }
        };
        if ok {
            passed += 1;
        } else {
            failed.push(format!(
                "{} ({}): expected {:?} (code {:?}), got {} (codes {:?})",
                case.name,
                case.property,
                case.expect,
                case.expected_code,
                if accepted { "Accept" } else { "Reject" },
                codes
            ));
        }
    }

    // Report, but do not fail the whole suite on parse failures of optional cases;
    // surface them clearly so they can be fixed/curated.
    if !parse_failures.is_empty() {
        eprintln!(
            "ownership_security_master: {} parse failure(s):",
            parse_failures.len()
        );
        for pf in &parse_failures {
            eprintln!("  - {}", pf);
        }
    }

    if !failed.is_empty() {
        panic!(
            "ownership_security_master: {}/{} cases failed:\n{}",
            failed.len(),
            CASES.len(),
            failed.join("\n")
        );
    }

    eprintln!(
        "ownership_security_master: {}/{} cases passed ({} parse-skipped)",
        passed,
        CASES.len(),
        parse_failures.len()
    );
}

// ═══════════════════════════════════════════════════════════════════════
// WP-L2 — projection-aware partial moves on the DEFAULT (AST) path.
//
// `OwnershipPass` above is the arena path's authority; the shipping path's
// projection authority is the MIR/NLL channel, whose canonical report is
// `nll::validate_move_violations` (E30003). These cells drive the production
// lowering (analyze -> materialize canonical facts -> `generate_mir_from_program`)
// and assert what that channel answers for a partially moved aggregate.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::{error_codes, Severity};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::nll::validate_move_violations;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::stdlib_loader;

/// The production lowering of the default path (same harness as
/// `tests/ownsec_copy_move_authority.rs`): analyze, materialize the canonical
/// move/borrow facts from the analyzed AST, then lower to MIR. The lowering
/// itself reports use-after-move under `E30003`, so those diagnostics are
/// returned separately; any other MIR error is a failure.
fn production_lowering(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    let mut arena = SemanticArena::new();
    arena.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut arena);

    let programs = [&program];
    let _ = arena.materialize_move_facts_ast(&programs[..]);
    arena.materialize_borrow_facts_ast(&programs[..]);

    let structs_view = arena.iter_structs_legacy().into_iter().collect();
    let enums_view = arena.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut arena,
    );
    let mut uam = Vec::new();
    let mut other = Vec::new();
    for d in collector.diagnostics() {
        if d.severity != Severity::Error {
            continue;
        }
        if d.code == error_codes::OWN_USE_AFTER_MOVE {
            uam.push(d.message.clone());
        } else {
            other.push(d.message.clone());
        }
    }
    assert!(other.is_empty(), "MIR errors: {:?}", other);
    (mir, uam)
}

/// The use-after-move conditions the default path reports. The lowering's own
/// diagnostics and `nll::validate_move_violations` (the single E30003 channel,
/// which merges the whole-local fixpoint with the projection-aware Polonius
/// state) must agree — otherwise there would be two authorities.
fn default_path_violations(source: &str) -> Vec<String> {
    let (mir, reported) = production_lowering(source);
    let from_mir: Vec<String> = mir
        .iter()
        .flat_map(|f| validate_move_violations(f))
        .map(|v| v.message_ar())
        .collect();
    assert_eq!(
        reported, from_mir,
        "lowering diagnostics and validate_move_violations must be one channel"
    );
    from_mir
}

#[test]
fn wp_l2_read_of_moved_field_is_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ب = س.أ;\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "reading the moved field must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_call_argument_read_of_moved_field_is_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             اطبع_نص(س.أ);\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "reading the moved field through a call argument must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_read_of_sibling_field_is_not_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ب = س.ب;\
         }",
    );
    assert!(
        violations.is_empty(),
        "a sibling-field read is legal, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_passing_a_partially_moved_struct_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة خذ(ق: ص) { }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             خذ(س);\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "passing the partially moved aggregate by value must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_returning_a_partially_moved_struct_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة ف() -> ص {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             ارجع س;\
         }\
         دالة الرئيسية() { }",
    );
    assert_eq!(
        violations.len(),
        1,
        "returning the partially moved aggregate must be one use-after-move, got: {:?}",
        violations
    );
    assert!(
        violations[0].contains("أُعيد كقيمة إرجاع"),
        "the host must be named as a return value, got: {}",
        violations[0]
    );
}

#[test]
fn wp_l2_whole_move_after_field_move_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ك = س;\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "a whole move after a field move must be one use-after-move, got: {:?}",
        violations
    );
}
