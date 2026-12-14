// ═══════════════════════════════════════════════════════════════════════
// P0-A/P0-B — Assignment-target place invariant.
//
// A store's left operand must be a place whose storage identity the compiler
// can prove. Before P0-B, indexed targets and field paths that cross an index
// were lowered into a temporary read of the target, so the store was silently
// lost; the semantic phase rejected them with E30012.
//
// P0-B implements the runtime element lvalue: `م[i] = v` lowers to
// `shahin_array_set`, `م[i].حقل = v` materialises the element box
// (`shahin_array_element_box`) and stores into its field, and `م[i][j] = v`
// reads the nested descriptor through `shahin_array_element_handle`. Those
// shapes are accepted now. Shapes without an addressable form (an index rooted
// at a call result, an index on a non-array, a field of a call result) are
// still rejected with E30012.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::{error_codes, Diagnostic};
use shahin::diagnostic_collector::DiagnosticCollector;
use shahin::lexer::Lexer;
use shahin::mir::{
    Constant, Instruction, MirFunction, Mutability, Operand, Place, Projection, Rvalue, Terminator,
};
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn semantic_codes(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    analyzer.analyze(&program);

    let mut flushed = CompilerSession::default();
    analyzer.flush_to_session(&mut flushed);
    flushed
        .diagnostics
        .diagnostics()
        .iter()
        .map(|d| d.code.as_str())
        .collect()
}

fn lower(source: &str) -> (Vec<MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    analyzer.analyze(&program);
    assert!(
        analyzer.errors().is_empty(),
        "semantic errors: {:?}",
        analyzer.errors()
    );

    let mut sema = SemanticArena::new();
    let (mir, collector) = generate_mir_from_program(
        &[&program],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    assert!(
        collector.diagnostics().is_empty(),
        "MIR errors: {:?}",
        collector
            .diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
    (mir, sema)
}

fn assert_rejected(name: &str, source: &str) {
    let codes = semantic_codes(source);
    assert!(
        codes
            .iter()
            .any(|c| c == &error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET.as_str()),
        "case {name}: expected E30012, got {codes:?}"
    );
}

// ── Indexed targets accepted by P0-B ────────────────────────────────────

#[test]
fn accepts_field_through_index() {
    assert_accepted(
        "r1",
        r#"
            هيكل شخصيه { اسم: نص }
            دالة الرئيسية() {
                متغير م = [شخصيه { اسم: "أ" }];
                م[0].اسم = "ب";
                اطبع(م[0].اسم);
            }
        "#,
    );
}

#[test]
fn accepts_nested_field_through_index() {
    assert_accepted(
        "r1-nested",
        r#"
            هيكل موقع { مدينه: نص }
            هيكل شخصيه { اسم: نص, موقع: موقع }
            دالة الرئيسية() {
                متغير م = [شخصيه { اسم: "أ", موقع: موقع { مدينه: "س" } }];
                م[0].موقع.مدينه = "ق";
                اطبع(م[0].موقع.مدينه);
            }
        "#,
    );
}

#[test]
fn accepts_index_rooted_at_index() {
    assert_accepted(
        "r2",
        r#"
            دالة الرئيسية() {
                متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ج"]];
                م[0][0] = "ب";
                اطبع(م[0][0]);
            }
        "#,
    );
}

#[test]
fn accepts_index_rooted_at_field() {
    assert_accepted(
        "r3-field",
        r#"
            هيكل حاويه { عناصر: مصفوفة<نص> }
            دالة الرئيسية() {
                متغير س = حاويه { عناصر: ["أ"] };
                س.عناصر[0] = "ب";
                اطبع(س.عناصر[0]);
            }
        "#,
    );
}

#[test]
fn rejects_index_rooted_at_call() {
    assert_rejected(
        "r3-call",
        r#"
            دالة صانع() -> مصفوفة<نص> {
                أرجع ["أ"];
            }
            دالة الرئيسية() {
                صانع()[0] = "ب";
                اطبع("تم");
            }
        "#,
    );
}

#[test]
fn rejects_index_on_non_array() {
    assert_rejected(
        "r4",
        r#"
            دالة الرئيسية() {
                متغير ن = "أب";
                ن[0] = "ب";
                اطبع(ن);
            }
        "#,
    );
}

#[test]
fn rejects_field_on_call_result() {
    assert_rejected(
        "r5",
        r#"
            هيكل شخصيه { اسم: نص }
            دالة صانع() -> شخصيه {
                أرجع شخصيه { اسم: "أ" };
            }
            دالة الرئيسية() {
                صانع().اسم = "ب";
                اطبع("تم");
            }
        "#,
    );
}

/// Accepting the target must not leave a spurious moved-value error behind:
/// the old pipeline analyzed the left side as a read after rejecting it and
/// reported E30003 on top. P0-B lowers the store, so neither code may appear.
#[test]
fn accepted_index_store_reports_no_moved_value_error() {
    let codes = semantic_codes(
        r#"
            هيكل شخصيه { اسم: نص }
            دالة عدل(م: مصفوفة<شخصيه>) {
                م[0].اسم = "ب";
            }
            دالة الرئيسية() {
                متغير م = [شخصيه { اسم: "أ" }];
                عدل(م);
            }
        "#,
    );
    assert!(
        !codes
            .iter()
            .any(|c| c == &error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET.as_str()),
        "the indexed field store is supported, got {codes:?}"
    );
    assert!(
        !codes
            .iter()
            .any(|c| c == &error_codes::OWN_USE_AFTER_MOVE.as_str()),
        "E30003 must not be reported for the store target, got {codes:?}"
    );
}

// ── Accepted shapes ─────────────────────────────────────────────────────

fn assert_accepted(name: &str, source: &str) {
    let codes = semantic_codes(source);
    assert!(
        !codes
            .iter()
            .any(|c| c == &error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET.as_str()),
        "case {name}: E30012 must not fire, got {codes:?}"
    );
}

#[test]
fn accepts_element_store_string_number_and_struct() {
    assert_accepted(
        "r0-string",
        r#"
            دالة الرئيسية() {
                متغير م = ["أ"];
                م[0] = "ب";
                اطبع(م[0]);
            }
        "#,
    );
    assert_accepted(
        "r0-number",
        r#"
            دالة الرئيسية() {
                متغير م = [1];
                م[0] = 9;
                اطبع(م[0]);
            }
        "#,
    );
    assert_accepted(
        "r0-struct",
        r#"
            هيكل شخصيه { اسم: نص }
            دالة الرئيسية() {
                متغير م = [شخصيه { اسم: "أ" }];
                م[0] = شخصيه { اسم: "ب" };
                متغير س = شخصيه { اسم: "ج" };
                م[0] = س;
                اطبع(م[0].اسم);
            }
        "#,
    );
}

#[test]
fn accepts_plain_local_and_field_path_stores() {
    assert_accepted(
        "whole-local",
        r#"
            دالة الرئيسية() {
                متغير س = "أ";
                س = "ب";
                اطبع(س);
            }
        "#,
    );
    assert_accepted(
        "field-path",
        r#"
            هيكل مدينه { اسم: نص }
            هيكل شخص { مدينه: مدينه }
            دالة الرئيسية() {
                متغير س = شخص { مدينه: مدينه { اسم: "أ" } };
                س.مدينه.اسم = "ب";
                اطبع(س.مدينه.اسم);
            }
        "#,
    );
}

#[test]
fn accepts_pointer_deref_store() {
    assert_accepted(
        "deref",
        r#"
            دالة الرئيسية() {
                متغير ع: مؤشر<عدد> = حجز(8)
                غير_آمن {
                    *ع = 5
                    اطبع_عدد(*ع)
                }
            }
        "#,
    );
}

/// The R0 carve-out must keep its runtime lowering: the element store becomes
/// a `shahin_array_set` call, not an assignment into a temporary.
#[test]
fn accepted_element_store_lowers_to_runtime_set() {
    shahin::with_compiler_stack(|| {
        let (mir, _sema) = lower(
            r#"
                دالة الرئيسية() {
                    متغير م = ["أ"];
                    م[0] = "ب";
                    اطبع(م[0]);
                }
            "#,
        );
        let mut saw_set = false;
        for function in &mir {
            for block in &function.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        if name == "shahin_array_set" {
                            saw_set = true;
                        }
                    }
                }
            }
        }
        assert!(saw_set, "R0 element store must lower to shahin_array_set");
    });
}

// ── P0-B lowering contracts ─────────────────────────────────────────────

fn call_destinations<'a>(mir: &'a [MirFunction], name: &'a str) -> Vec<usize> {
    let mut out = Vec::new();
    for function in mir {
        for block in &function.blocks {
            if let Terminator::Call {
                func: Operand::Constant(_, Constant::String(symbol)),
                destination: Some((place, _)),
                ..
            } = &block.terminator
            {
                if symbol == name && place.is_simple() {
                    out.push(place.local());
                }
            }
        }
    }
    out
}

fn assignments_with_index_projection(mir: &[MirFunction]) -> usize {
    mir.iter()
        .flat_map(|function| function.blocks.iter())
        .flat_map(|block| block.instructions.iter())
        .filter(|instruction| {
            matches!(
                instruction,
                Instruction::Assign(place, _)
                    if place.projection().iter().any(|p| matches!(p, Projection::Index(_)))
            )
        })
        .count()
}

/// `م[0].اسم = …` must materialise the element box and store into the field of
/// the pointer-backed temporary — never into a plain temporary read.
#[test]
fn field_through_index_lowers_to_element_box_then_field_store() {
    shahin::with_compiler_stack(|| {
        let (mir, _sema) = lower(
            r#"
                هيكل شخصيه { اسم: نص }
                دالة الرئيسية() {
                    متغير م = [شخصيه { اسم: "أ" }];
                    م[0].اسم = "ب";
                }
            "#,
        );
        let box_destinations = call_destinations(&mir, "shahin_array_element_box");
        assert_eq!(
            box_destinations.len(),
            1,
            "the element lvalue must come from shahin_array_element_box"
        );
        let box_local = box_destinations[0];
        let stores_into_box_field = mir.iter().any(|function| {
            function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        Instruction::Assign(place, _)
                            if place.local() == box_local
                                && matches!(place.projection(), [Projection::Field(_)])
                    )
                })
            })
        });
        assert!(
            stores_into_box_field,
            "the store must target the boxed element's field"
        );
        assert_eq!(
            assignments_with_index_projection(&mir),
            0,
            "no store may be lowered into an Index-projected place"
        );
    });
}

/// `م[0][0] = …` must read the inner descriptor through
/// `shahin_array_element_handle` and then store with `shahin_array_set`.
#[test]
fn nested_index_lowers_through_element_handle_to_array_set() {
    shahin::with_compiler_stack(|| {
        let (mir, _sema) = lower(
            r#"
                دالة الرئيسية() {
                    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ج"]];
                    م[0][0] = "ب";
                }
            "#,
        );
        let handle_destinations = call_destinations(&mir, "shahin_array_element_handle");
        assert_eq!(
            handle_destinations.len(),
            1,
            "the nested element store must read the inner descriptor through a handle"
        );
        let handle_local = handle_destinations[0];
        let stores_through_handle = mir.iter().any(|function| {
            function.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    Terminator::Call {
                        func: Operand::Constant(_, Constant::String(symbol)),
                        args,
                        ..
                    } if symbol == "shahin_array_set"
                        && matches!(
                            args.first(),
                            Some(Operand::Copy(_, place) | Operand::Move(_, place))
                                if place.local() == handle_local
                        )
                )
            })
        });
        assert!(
            stores_through_handle,
            "the store must receive the element handle as its container"
        );
        assert_eq!(
            assignments_with_index_projection(&mir),
            0,
            "no store may be lowered into an Index-projected place"
        );
    });
}

// ── Defense in depth ────────────────────────────────────────────────────

/// The backend must never render an unaddressable projection through
/// `place_to_string`; it must fail with a backend error instead. The front end
/// no longer produces this place, so the test constructs it directly.
#[test]
fn backend_rejects_unsupported_assignment_projection() {
    shahin::with_compiler_stack(|| {
        let mut sema = SemanticArena::new();
        let ty = sema.intern_shahin_type(&ShahinType::Number);
        let mut function = MirFunction::new();
        function.name = Some("shahin_main".to_string());
        function.is_entry = true;
        function.return_type = Some(sema.intern_shahin_type(&ShahinType::Void));
        let local = function.add_local(ty, Mutability::Mutable, Some("م".to_string()));
        let block = function.add_block();
        {
            let entry = function.block_mut(block);
            entry.push_instruction(Instruction::Assign(
                Place::local_only(local),
                Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))),
            ));
            entry.push_instruction(Instruction::Assign(
                Place::Local {
                    local,
                    projection: vec![Projection::Index(local)],
                },
                Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(1))),
            ));
            entry.set_terminator(Terminator::Return { value: None });
        }

        let error = generate_ir_from_mir(
            &[function],
            "p0a_backend_guard",
            &mut sema,
            &HashMap::new(),
            &HashMap::new(),
        )
        .expect_err("an Index-projected store must not reach LLVM");
        assert!(
            error.contains("unsupported assignment place"),
            "unexpected backend error: {error}"
        );
    });
}

#[test]
fn fatal_diagnostics_survive_collector_merge_and_clear() {
    let mut collector = DiagnosticCollector::new();
    assert!(!collector.has_fatal());

    let mut source = DiagnosticCollector::new();
    source.emit_fatal(Diagnostic::new(
        error_codes::MIR_UNSUPPORTED_ASSIGNMENT_TARGET,
        "fatal",
    ));
    collector.extend(&mut source);
    assert!(
        collector.has_fatal(),
        "merge must preserve the fatal marker so --force cannot bypass it"
    );

    collector.clear();
    assert!(!collector.has_fatal(), "clear resets the fatal marker");
}
