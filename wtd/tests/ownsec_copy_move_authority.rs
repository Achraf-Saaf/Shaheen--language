// ═══════════════════════════════════════════════════════════════════════
// WP-L1 (2026-11-02) — ONE Copy/Move authority.
//
// The shipping front end used to answer "is this type Copy?" from four places
// at once: `is_copy_for_move_inner` (hand-rolled Struct/Optional/Enum arms),
// `OwnershipSystem::copy_types` (a hardcoded name table), the
// `is_primitive()` guard on declaration init, and the `is_primitive()` guard on
// parameter registration. `is_primitive()` counts `نص` as primitive, so a heap
// string was marked no-drop by two of them and Move by the spec (§3.3): the
// bookkeeping and the verdict disagreed.
//
// They are now one predicate: `is_copy_for_move` delegates to
// `is_copy_field_inner`, which implements spec §3.1–§3.10 exactly as
// `SemanticArena::type_properties_for_kind` does (ADR-OWNERSHIP-COPY-AUTHORITY-01,
// Option C): Copy = primitives + `مرجع`/`مؤشر` (§3.6/§3.7) + a struct carrying the
// `نسخ_مباشر` marker whose fields are ALL Copy; everything else — `نص`, arrays,
// unmarked structs, structs with a move field, optionals/results over move
// payloads — is Move.
//
// The last cells pin the WP-L1a.2 half: the front end and the canonical move
// carrier (`materialize_move_facts_ast`, three hosts: assignment, struct field,
// return) must agree. A by-value call argument is a READ, so it produces no
// move fact and no `Operand::Move` — while a legal move still lowers to one.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::{error_codes, Diagnostic, Severity};
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction, Operand, Rvalue, Terminator};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn moved_value_diags(source: &str) -> Vec<Diagnostic> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    // AO-SEMANTIC-FABRICATED-SPAN-01 (§3.5): inject the SourceManager over the
    // SAME source + FileId the parser was built with (CliSpanResolver pattern),
    // so reported positions are real node spans — never the removed fabricated
    // `(current_line, 1)` root.
    let mut sm = shahin::source_manager::SourceManager::new();
    sm.add_file_with_id(
        file_id,
        std::path::PathBuf::from("ownsec.sha"),
        source.to_string(),
    );
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None))
        .with_span_source(std::rc::Rc::new(sm));
    analyzer.analyze(&program);

    let mut flushed = CompilerSession::default();
    analyzer.flush_to_session(&mut flushed);
    flushed
        .diagnostics
        .diagnostics()
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| d.code == error_codes::OWN_USE_AFTER_MOVE)
        .cloned()
        .collect()
}

/// The production lowering of Path B: analyze, materialize the canonical move
/// and borrow facts from the analyzed AST, then lower to MIR. Tolerates
/// semantic errors (several cells below expect them) but not parse errors.
fn production_mir(source: &str) -> Vec<MirFunction> {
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
    let fatal: Vec<String> = collector
        .diagnostics()
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect();
    assert!(fatal.is_empty(), "MIR errors: {:?}", fatal);
    mir
}

fn main_function(mir: &[MirFunction]) -> &MirFunction {
    mir.iter()
        .find(|f| f.name.as_deref() == Some("shahin_main") || f.name.as_deref() == Some("الرئيسية"))
        .unwrap_or_else(|| {
            panic!(
                "main not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

fn operand_is_move(op: &Operand) -> bool {
    matches!(op, Operand::Move(..))
}

fn rvalue_move_count(rv: &Rvalue) -> usize {
    match rv {
        Rvalue::Use(_, op) => usize::from(operand_is_move(op)),
        Rvalue::BinaryOp(_, _, a, b) => {
            usize::from(operand_is_move(a)) + usize::from(operand_is_move(b))
        }
        Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => usize::from(operand_is_move(op)),
        Rvalue::FieldAccess { object, .. } => usize::from(operand_is_move(object)),
        Rvalue::StructConstruct { fields, .. } => {
            fields.iter().filter(|(_, op)| operand_is_move(op)).count()
        }
        Rvalue::VirtualCall { args, .. } => args.iter().filter(|op| operand_is_move(op)).count(),
        _ => 0,
    }
}

/// Every `Operand::Move` the canonical carrier produced for one function — the
/// MIR-level fact the front end must agree with.
fn move_operand_count(f: &MirFunction) -> usize {
    let mut n = 0;
    for block in &f.blocks {
        for instr in &block.instructions {
            if let Instruction::Assign(_, rv) = instr {
                n += rvalue_move_count(rv);
            }
        }
        match &block.terminator {
            Terminator::Call { func, args, .. } => {
                // A call ARGUMENT is never a transfer (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01);
                // `func` is a callable operand and is counted separately.
                n += args.iter().filter(|op| operand_is_move(op)).count()
                    + usize::from(operand_is_move(func));
            }
            Terminator::Return { value: Some(op) } => n += usize::from(operand_is_move(op)),
            Terminator::SwitchInt { discr, .. } => n += usize::from(operand_is_move(discr)),
            Terminator::Throw { value, .. } => n += usize::from(operand_is_move(value)),
            _ => {}
        }
    }
    n
}

fn drop_site_count(f: &MirFunction) -> usize {
    f.blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .filter(|i| matches!(i, Instruction::Drop(..)))
        .count()
}

// ── The verdict of the single predicate, per type shape ─────────────────

#[test]
fn string_assignment_is_a_move_and_is_reported_at_a_real_span() {
    let src = r#"
            دالة الرئيسية() -> عدد {
                متغير أ = "س"
                متغير ب = أ
                اطبع_نص(أ)
                رجع 0
            }
        "#;
    let diags = moved_value_diags(src);
    assert_eq!(
        diags.len(),
        1,
        "spec §3.3/§4.1: `نص` is Move, so the reuse after the assignment must be rejected, got {:?}",
        diags.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    let d = &diags[0];
    assert!(
        d.message.contains('أ'),
        "the diagnostic must name the moved variable, got: {}",
        d.message
    );
    let span = d
        .primary_span
        .as_ref()
        .unwrap_or_else(|| panic!("use-after-move must carry a source span, got: {:?}", d));
    // AO-SEMANTIC-FABRICATED-SPAN-01 §3.5 restatement: the cell previously
    // accepted ANY line>0 — which the fabricated `(current_line, 1)` root
    // satisfied by construction. It now pins the REAL node position of the
    // `أ` inside `اطبع_نص(أ)` on its own line, derived from the source text
    // (byte-based column, the SourceManager convention).
    let needle = "اطبع_نص(أ";
    let byte = src.find(needle).expect("re-use site present") + needle.len() - "أ".len();
    let line = src[..byte].matches('\n').count() + 1;
    let line_start = src[..byte].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let column = byte - line_start + 1;
    assert_eq!(
        (span.start.line, span.start.column),
        (line, column),
        "the span must be the moved identifier's real position (line {line}, byte column {column}), \
         not the removed fabricated column-1 root"
    );
}

#[test]
fn scalar_assignment_is_a_copy() {
    for ty_src in [
        r#"متغير أ = 5 اطبع_عدد(أ)"#,
        r#"متغير أ = صحيح إذا (أ) { اطبع_عدد(1) }"#,
        r#"متغير أ = 5.5 اطبع_عدد(أ)"#,
    ] {
        let source = format!("دالة الرئيسية() -> عدد {{ {ty_src} رجع 0 }}");
        assert!(
            moved_value_diags(&source).is_empty(),
            "a Copy scalar must not move: {:?}",
            moved_value_diags(&source)
        );
    }
}

#[test]
fn pointer_assignment_is_a_copy() {
    // spec §3.6: a raw pointer is an address — Copy, no drop.
    let diags = moved_value_diags(
        r#"
            خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
            دالة الرئيسية() -> عدد {
                متغير ع: مؤشر
                متغير ب = ع
                اطبع_عدد(0)
                رجع 0
            }
        "#,
    );
    assert!(
        diags.is_empty(),
        "مؤشر is Copy (spec §3.6), got {:?}",
        diags.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

#[test]
fn array_assignment_is_a_move() {
    let diags = moved_value_diags(
        r#"
            دالة الرئيسية() -> عدد {
                متغير أ = [1, 2]
                متغير ب = أ
                اطبع_عدد(أ[0])
                رجع 0
            }
        "#,
    );
    assert_eq!(
        diags.len(),
        1,
        "spec §4.2: moving an array moves its elements, so the later read must be rejected, got {:?}",
        diags.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

#[test]
fn unmarked_struct_is_a_move_even_when_all_fields_copy() {
    let diags = moved_value_diags(
        r#"
            هيكل بلا_علامة { قيمة: عدد }
            دالة الرئيسية() -> عدد {
                متغير أ = بلا_علامة { قيمة: 10 }
                متغير ب = أ
                اطبع_عدد(أ.قيمة)
                رجع 0
            }
        "#,
    );
    assert_eq!(
        diags.len(),
        1,
        "Option C: absence of `نسخ_مباشر` means Move, never a silent Copy"
    );
}

#[test]
fn marked_all_copy_struct_is_a_copy() {
    let diags = moved_value_diags(
        r#"
            هيكل نسخي { قيمة: عدد }
            تطبيق نسخ_مباشر لـ نسخي { }
            دالة الرئيسية() -> عدد {
                متغير أ = نسخي { قيمة: 10 }
                متغير ب = أ
                اطبع_عدد(أ.قيمة)
                اطبع_عدد(ب.قيمة)
                رجع 0
            }
        "#,
    );
    assert!(
        diags.is_empty(),
        "marker + all-Copy fields is Copy (spec §3.8), got {:?}",
        diags.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

#[test]
fn marker_cannot_override_a_move_field() {
    let diags = moved_value_diags(
        r#"
            هيكل غير_مؤهل { اسم: نص }
            تطبيق نسخ_مباشر لـ غير_مؤهل { }
            دالة الرئيسية() -> عدد {
                متغير أ = غير_مؤهل { اسم: "س" }
                متغير ب = أ
                اطبع_نص(أ.اسم)
                رجع 0
            }
        "#,
    );
    assert_eq!(
        diags.len(),
        1,
        "one Move field disqualifies the whole struct, marker or not"
    );
}

// ── Front end and canonical carrier must agree ──────────────────────────

#[test]
fn a_string_move_lowers_to_a_move_operand() {
    let mir = production_mir(
        r#"
            دالة الرئيسية() -> عدد {
                متغير أ = "س"
                متغير ب = أ
                رجع 0
            }
        "#,
    );
    assert!(
        move_operand_count(main_function(&mir)) >= 1,
        "the carrier must record the assignment transfer (host: `=`)"
    );
    assert!(
        moved_value_diags(
            r#"
                دالة الرئيسية() -> عدد {
                    متغير أ = "س"
                    متغير ب = أ
                    اطبع_نص(أ)
                    رجع 0
                }
            "#
        )
        .len()
            == 1,
        "and the front end must reject the reuse of the same value"
    );
}

#[test]
fn a_by_value_call_argument_lowers_to_no_move_operand() {
    let source = r#"
        دالة استقبل(س: نص) -> عدد { اطبع_نص(س); رجع 0 }
        دالة رئيسيه() -> عدد {
            متغير أ = "س"
            استقبل(أ);
            استقبل(أ);
            اطبع_نص(أ)
            رجع 0
        }
    "#;
    let mir = production_mir(source);
    assert_eq!(
        move_operand_count(main_function(&mir)),
        0,
        "a call argument is a read: the carrier has no Call host, so no operand may move"
    );
    assert!(
        moved_value_diags(source).is_empty(),
        "and the front end must not invalidate the caller's local"
    );
}

#[test]
fn a_legal_move_still_lowers_to_a_move_operand() {
    // Suppressing argument moves must not suppress real ones: this program is
    // legal only because the moved value is never read again.
    let source = r#"
        دالة استقبل(س: نص) -> عدد { اطبع_نص(س); رجع 0 }
        دالة رئيسيه() -> عدد {
            متغير أ = "س"
            متغير ب = أ
            استقبل(ب)
            رجع 0
        }
    "#;
    let mir = production_mir(source);
    assert!(
        move_operand_count(main_function(&mir)) >= 1,
        "the assignment transfer must survive even though the call is a read"
    );
    assert!(
        moved_value_diags(source).is_empty(),
        "yet nothing here is a use-after-move"
    );
}

// ── Drop registration follows the same predicate ────────────────────────

#[test]
fn a_string_local_is_registered_for_drop_and_a_number_local_is_not() {
    let string_mir = production_mir(
        r#"
            دالة الرئيسية() -> عدد {
                متغير أ = "س"
                رجع 0
            }
        "#,
    );
    let number_mir = production_mir(
        r#"
            دالة الرئيسية() -> عدد {
                متغير أ = 5
                رجع 0
            }
        "#,
    );
    assert!(
        drop_site_count(main_function(&string_mir)) >= 1,
        "`نص` owns a heap allocation: it must be dropped (spec §3.3) — marking it \
         no-drop through `is_primitive()` was the WP-L1 defect"
    );
    assert_eq!(
        drop_site_count(main_function(&number_mir)),
        0,
        "a stack scalar has nothing to release"
    );
}

#[test]
fn a_by_value_parameter_is_never_dropped_by_the_callee() {
    // Continuation 20's ratified contract, re-pinned against the unified
    // predicate: `نص` is Move, so the parameter is no longer marked no-drop as
    // if it were primitive — yet the callee still must not release caller memory.
    let mir = production_mir(
        r#"
            دالة استقبل(س: نص) -> عدد { اطبع_نص(س); رجع 0 }
            دالة رئيسيه() -> عدد {
                متغير أ = "س"
                متغير ب = أ
                استقبل(ب)
                رجع 0
            }
        "#,
    );
    // MIR function names are mangled (`استقبل` -> `w_x627x633x62ax642x628x644`),
    // so the callee is whatever function is not the entry block's owner.
    let callee = mir
        .iter()
        .find(|f| {
            let n = f.name.as_deref().unwrap_or("");
            !n.is_empty() && n != "shahin_main" && n != "الرئيسية" && n != "رئيسيه"
        })
        .unwrap_or_else(|| {
            panic!(
                "callee present; functions = {:?}",
                mir.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
            )
        });
    assert_eq!(
        drop_site_count(callee),
        0,
        "the callee must schedule no drop for a by-value parameter"
    );
}

// ── Parameter-rooted sources are reads (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01 §4) ──

/// Rule 2 + rule 6: a parameter fed into a local, and the parameter read again
/// afterwards, are both legal — the destination owns a duplicate. Rule 4 stays
/// intact: once a *local* is moved, reading that local is still `E30003`.
#[test]
fn a_parameter_read_twice_stays_live_while_its_copies_are_independent() {
    let legal = r#"
        هيكل ص { ح: نص }
        دالة استقبل(ع: ص) -> عدد {
            متغير ص = ع
            متغير ق = ع
            اطبع_نص(ع.ح)
            اطبع_نص(ص.ح)
            رجع 0
        }
        دالة رئيسيه() -> عدد { رجع 0 }
    "#;
    assert!(
        moved_value_diags(legal).is_empty(),
        "a by-value parameter is caller memory: binding it to locals and reading \
         it again must not be a use-after-move"
    );

    let moved_local = r#"
        هيكل ص { ح: نص }
        دالة استقبل(ع: ص) -> عدد {
            متغير ص = ع
            متغير ر = ص
            اطبع_نص(ص.ح)
            رجع 0
        }
        دالة رئيسيه() -> عدد { رجع 0 }
    "#;
    let diags = moved_value_diags(moved_local);
    assert_eq!(
        diags.len(),
        1,
        "the copy was really moved, so its later read is the one error: {:?}",
        diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
    );
    assert!(
        diags[0].message.contains('ص'),
        "the error must name the moved local, not the parameter: {}",
        diags[0].message
    );
}

// ── WP-L1c (re-adjudicated) — one authority for move-while-borrowed ──
//
// WP-L1c originally made the declaration door surface `move_variable`'s
// rejection so that `متغير ت = س` and `ت = س` "answered with the same code".
// Measurement contradicted that premise twice:
//   * the legal golden `ownership/mut_borrow_move` was rejected at the
//     declaration door (`E30001` on a fabricated `current_line` position),
//     because the legacy front-end NLL has no real source positions and only
//     sees uses that precede the transfer — it cannot prove a borrow ended;
//   * the genuinely illegal shape was already rejected by the MIR/NLL channel.
//
// A second, unsound oracle for the same question is exactly the conflicting
// authority the program forbids. The front-end doors now leave borrow
// liveness to the canonical MIR channel (`E40001`), and these cells pin both
// directions of that single authority through the production binary.

fn run_production(source: &str, args: &[&str]) -> (String, Option<i32>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, source).expect("write");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in args {
        cmd.arg(a);
    }
    cmd.arg(&path);
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run");
    (
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        out.status.code(),
    )
}

#[test]
fn declaration_move_during_live_borrow_is_rejected_by_the_mir_channel() {
    let (out, code) = run_production(
        r#"
            دالة الرئيسية() {
                متغير س = "ن";
                متغير ع = &س;
                متغير ت = س;
                اطبع(ع);
            }
        "#,
        &["--stop-after", "mir"],
    );
    assert_ne!(code, Some(0), "a live-borrow move must not compile:\n{out}");
    assert!(
        out.contains("E40001"),
        "the canonical MIR channel must reject the transfer:\n{out}"
    );
    assert!(
        out.contains("'س'"),
        "the diagnostic must name the moved local, not a compiler temporary:\n{out}"
    );
}

#[test]
fn declaration_move_after_borrow_end_is_accepted() {
    // `ownership/mut_borrow_move`: the mutable borrow's holder is last used by
    // `م.قيمة = 100`, so the move of `أ` is legal NLL.
    let (out, code) = run_production(
        r#"
            هيكل بيانات { قيمة: عدد }
            دالة رئيسيه() -> عدد {
                متغير أ = بيانات { قيمة: 90 }
                متغير م = &mut أ
                م.قيمة = 100
                متغير ب = أ
                رجع ب.قيمة
            }
        "#,
        &["--stop-after", "mir"],
    );
    assert_eq!(
        code,
        Some(0),
        "legal move after borrow end must compile:\n{out}"
    );
    assert!(
        !out.contains("E40001") && !out.contains("E30001"),
        "no borrow-transfer error may be reported:\n{out}"
    );
}
