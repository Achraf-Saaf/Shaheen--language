// ═══════════════════════════════════════════════════════════════
// E0.3.3 — MIR Validator Pipeline Tests
//
// Full pipeline: Source → Arena → MIR → Validator → valid
//
// These tests exercise the REAL pipeline through the arena path:
//   Shahin source → Parser → Arena → SemanticArena → generate_mir()
//   → validate_all_mir() → pass/fail
//
// Unlike unit tests in mir_validator.rs (which test on hand-built MIR),
// these verify that the validator is ACTIVATED and that valid programs
// produce valid MIR through the full lowering path.
// ═══════════════════════════════════════════════════════════════

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_validator::validate_all_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

/// Full pipeline: Shahin source → Arena → MIR → validate.
/// Returns (functions, validation_results, mir_errors).
fn pipeline_validate(
    source: &str,
) -> (
    Vec<shahin::mir::MirFunction>,
    Vec<(Option<String>, shahin::mir_validator::MirValidationResult)>,
    Vec<String>,
) {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        let (functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);

        let validation_results = if mir_errors.is_empty() && !functions.is_empty() {
            validate_all_mir(&functions)
        } else {
            vec![]
        };

        (functions, validation_results, mir_errors)
    })
}

// ── Pipeline validation tests ──

#[test]
fn e033_pipeline_empty_function() {
    let (functions, results, errors) = pipeline_validate("دالة foo() { }");
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty(), "Should produce MIR");
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_arithmetic() {
    let source = r#"
        دالة حساب() {
            متغير س = 10
            متغير ص = 20
            متغير ن = س + ص
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_control_flow() {
    let source = r#"
        دالة فحص(س: عدد) {
            اذا س > 0 {
                اطبع("موجب")
            } والا {
                اطبع("سالب")
            }
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_loop() {
    let source = r#"
        دالة عد() {
            متغير س = 0
            طالما س < 10 {
                س = س + 1
            }
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_function_call() {
    let source = r#"
        دالة جمع(س: عدد, ص: عدد) -> عدد {
            ارجع س + ص
        }
        دالة الرئيسية() {
            متغير ن = جمع(3, 5)
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_switch() {
    let source = r#"
        دالة اختبار(س: عدد) {
            اختر (س) {
                حالة 1 {
                    اطبع("واحد")
                }
                حالة 2 {
                    اطبع("اثنان")
                }
                افتراضي {
                    اطبع("آخر")
                }
            }
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_multi_function() {
    let source = r#"
        دالة مضاعف(س: عدد) -> عدد {
            ارجع س * 2
        }
        دالة مربع(س: عدد) -> عدد {
            ارجع س * س
        }
        دالة الرئيسية() {
            متغير أ = مضاعف(5)
            متغير ب = مربع(3)
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(
        functions.len() >= 2,
        "Should produce multiple MIR functions"
    );
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_pipeline_nested_struct() {
    let source = r#"
        هيكل نقطة {
            عدد: عشري
            عدد2: عشري
        }
        دالة اختبار() {
            متغير ن = نقطة { عدد: 1.0, عدد2: 2.0 }
        }
    "#;
    let (functions, results, errors) = pipeline_validate(source);
    assert!(errors.is_empty(), "No MIR errors: {:?}", errors);
    assert!(!functions.is_empty());
    for (name, result) in &results {
        assert!(
            result.valid,
            "Validator rejected '{}': {:?}",
            name.as_deref().unwrap_or("<unnamed>"),
            result.errors
        );
    }
}

#[test]
fn e033_validator_rejects_invalid_arena_mir() {
    // Construct an invalid MirFunction directly and validate it.
    // This confirms the validator ACTUALLY rejects broken MIR.
    use shahin::mir::*;
    use shahin::semantic_arena::TypeId;
    let mut mir = MirFunction::new();
    mir.name = Some("broken".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    let entry = mir.add_block();
    mir.entry = entry;
    if let Some(b) = mir.blocks.get_mut(entry) {
        b.terminator = Terminator::Goto(999);
    }
    let results = validate_all_mir(&[mir]);
    assert_eq!(results.len(), 1);
    assert!(!results[0].1.valid, "Validator MUST reject broken MIR");
    assert!(!results[0].1.errors.is_empty(), "Must have error messages");
}
