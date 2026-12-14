use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

struct LowerResult {
    semantic_errors: Vec<String>,
    mir_errors: Vec<String>,
}

fn lower_source(source: &str) -> LowerResult {
    let lexer = Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();

    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);

    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();

    let mut test_arena = shahin::semantic_arena::SemanticArena::new();
    let (_mir_functions, mir_collector) = if semantic_errors.is_empty() {
        let programs = [&program];
        generate_mir_from_program(
            &programs[..],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut test_arena,
        )
    } else {
        (
            Vec::new(),
            shahin::diagnostic_collector::DiagnosticCollector::new(),
        )
    };
    let mir_errors: Vec<String> = mir_collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();

    LowerResult {
        semantic_errors,
        mir_errors,
    }
}

#[test]
fn valid_struct_move_and_field_string_move_pass_mir_nll() {
    let source = include_str!("fixtures/ownership_valid_struct_move.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "unexpected errors: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
fn valid_field_move_passes_mir_nll() {
    let source = include_str!("fixtures/ownership_valid_field_move.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "unexpected errors: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
fn use_after_move_is_rejected() {
    let source = include_str!("fixtures/ownership_invalid_use_after_move.wtd");
    let result = lower_source(source);
    let all_errors: Vec<&str> = result
        .semantic_errors
        .iter()
        .chain(result.mir_errors.iter())
        .map(String::as_str)
        .collect();

    assert!(
        all_errors
            .iter()
            .any(|error| error.contains("Use of moved value")
                || error.contains("منقول")
                || error.contains("تم نقله")),
        "expected move error, got: {:?}",
        all_errors
    );
}

#[test]
fn field_access_after_struct_move_is_rejected() {
    let source = include_str!("fixtures/ownership_invalid_field_after_move.wtd");
    let result = lower_source(source);
    let all_errors: Vec<&str> = result
        .semantic_errors
        .iter()
        .chain(result.mir_errors.iter())
        .map(String::as_str)
        .collect();

    assert!(
        all_errors
            .iter()
            .any(|error| error.contains("Use of moved value")
                || error.contains("منقول")
                || error.contains("تم نقله")),
        "expected moved struct field-access error, got: {:?}",
        all_errors
    );
}

#[test]
fn split_borrow_different_fields_passes() {
    let source = include_str!("fixtures/ownership_valid_split_borrow.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for split borrow (different fields), got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
fn split_borrow_same_field_passes() {
    let source = include_str!("fixtures/ownership_invalid_same_field_borrow.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for same-field shared borrow (valid Rust), got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
#[ignore = "parser does not yet support reference patterns (و&)"]
fn partial_field_move_with_drop_elaboration() {
    let source = include_str!("fixtures/ownership_valid_field_reinit.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for partial field move with drop elaboration, got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

// === Generic + ownership tests ===

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_split_borrow_different_fields_passes() {
    let source = include_str!("fixtures/ownership_generic_valid_split_borrow.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for generic split borrow (different fields), got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_split_borrow_same_field_passes() {
    let source = include_str!("fixtures/ownership_generic_invalid_same_field_borrow.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for generic same-field shared borrow (valid Rust), got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_valid_field_move_passes() {
    let source = include_str!("fixtures/ownership_generic_valid_field_move.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for generic valid field move, got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_valid_struct_move_passes() {
    let source = include_str!("fixtures/ownership_generic_valid_struct_move.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for generic valid struct move, got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_field_access_after_struct_move_rejected() {
    let source = include_str!("fixtures/ownership_generic_invalid_field_after_move.wtd");
    let result = lower_source(source);
    let all_errors: Vec<&str> = result
        .semantic_errors
        .iter()
        .chain(result.mir_errors.iter())
        .map(String::as_str)
        .collect();
    assert!(
        all_errors
            .iter()
            .any(|error| error.contains("Use of moved value")
                || error.contains("منقول")
                || error.contains("تم نقله")),
        "expected moved struct field-access error for generic, got: {:?}",
        all_errors
    );
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn generic_partial_field_move_with_drop_elaboration() {
    let source = include_str!("fixtures/ownership_generic_valid_field_reinit.wtd");
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "expected no errors for generic partial field move with drop elaboration, got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

// === ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C) ===
//
// Copy = structural eligibility (all fields Copy, spec §3.8) AND explicit opt-in
// via `نسخ_مباشر` (spec §4.1). Absence of the marker is Move, never Copy.

#[test]
fn copy_marker_on_all_copy_struct_makes_assignment_copy() {
    let source = r#"
هيكل نسخي {
    قيمة: عدد
}

تطبيق نسخ_مباشر لـ نسخي {
}

دالة المعالجه() {
    متغير أ = نسخي { قيمة: 10 }
    متغير ب = أ
    اطبع_عدد(أ.قيمة)
    اطبع_عدد(ب.قيمة)
}
"#;
    let result = lower_source(source);
    assert!(
        result.semantic_errors.is_empty() && result.mir_errors.is_empty(),
        "a marked all-Copy struct must be Copy (assignment does not move), got: semantic={:?}, mir={:?}",
        result.semantic_errors,
        result.mir_errors
    );
}

#[test]
fn all_copy_struct_without_marker_is_move() {
    let source = r#"
هيكل بلا_علامة {
    قيمة: عدد
}

دالة المعالجه() {
    متغير أ = بلا_علامة { قيمة: 10 }
    متغير ب = أ
    اطبع_عدد(أ.قيمة)
    اطبع_عدد(ب.قيمة)
}
"#;
    let result = lower_source(source);
    let all_errors: Vec<&str> = result
        .semantic_errors
        .iter()
        .chain(result.mir_errors.iter())
        .map(String::as_str)
        .collect();
    assert!(
        all_errors.iter().any(|error| error.contains("منقول")
            || error.contains("تم نقله")
            || error.contains("Use of moved value")),
        "an all-Copy struct WITHOUT `نسخ_مباشر` must be Move (no silent Copy), got: {:?}",
        all_errors
    );
}

#[test]
fn copy_marker_cannot_override_a_move_field() {
    let source = r#"
هيكل غير_مؤهل {
    اسم: نص
}

تطبيق نسخ_مباشر لـ غير_مؤهل {
}

دالة المعالجه() {
    متغير أ = غير_مؤهل { اسم: "س" }
    متغير ب = أ
    اطبع_نص(أ.اسم)
    اطبع_نص(ب.اسم)
}
"#;
    let result = lower_source(source);
    let all_errors: Vec<&str> = result
        .semantic_errors
        .iter()
        .chain(result.mir_errors.iter())
        .map(String::as_str)
        .collect();
    assert!(
        all_errors.iter().any(|error| error.contains("منقول")
            || error.contains("تم نقله")
            || error.contains("Use of moved value")),
        "a struct with a non-Copy field stays Move even with the marker, got: {:?}",
        all_errors
    );
}
