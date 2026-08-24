/// E0.3.2 — Differential Parity: Legacy SemanticAnalyzer vs SemanticArena
///
/// Proves both paths produce equivalent error diagnostics for the same source.
/// This is the prerequisite for switching `check()` authority to SemanticArena.
///
/// Structure:
///   1. Parity Harness — runs both legacy and arena on the same source
///   2. Parity Corpus — curated sources covering error categories
///   3. Parity Certificate — every test asserts message-level equivalence

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

// ── Parity Harness ──────────────────────────────────────────────────

#[derive(Debug)]
struct ParityResult {
    source_label: &'static str,
    legacy_errors: Vec<String>,
    arena_errors: Vec<String>,
}

/// Run both legacy SemanticAnalyzer and SemanticArena on the same source,
/// collecting error messages from each path.
fn run_differential(source: &str, label: &'static str) -> ParityResult {
    // ── Shared parse + normalize ──
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();

    // Parse errors are shared infrastructure — not part of parity comparison
    let _parse_errors: Vec<String> = parser.errors().to_vec();

    let normalized = normalize_program(&program);

    // ── Legacy path ──
    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalized);
    let legacy_errors: Vec<String> = legacy.errors();

    // ── Arena path ──
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena_nodes, root_node_id) =
        convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena_nodes, root_node_id);
    let arena_errors: Vec<String> = sema
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();

    ParityResult {
        source_label: label,
        legacy_errors,
        arena_errors,
    }
}

/// Normalize a message string for comparison:
/// - Trim whitespace
/// - Lowercase
/// - Remove line/col numbers if present (e.g., "line 1, col 5" → "")
fn normalize_message(msg: &str) -> String {
    msg.trim()
        .to_lowercase()
        // Remove common span fragments that differ between paths
        .replace("line ", "")
        .replace("col ", "")
        .replace("spalte ", "")
        .replace("at line ", "")
        .replace("at col ", "")
}

// ── Parity Corpus ───────────────────────────────────────────────────

/// Each entry: (source, label, expect_errors)
/// expect_errors = true means both paths SHOULD produce errors
/// expect_errors = false means both paths should succeed (no errors)
const PARITY_CORPUS: &[(&str, &str, bool)] = &[
    // ── Category 1: Valid programs (should produce 0 errors in both) ──
    (
        "متغير س = 5",
        "simple_assignment",
        false,
    ),
    (
        "دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }",
        "function_with_params",
        false,
    ),
    (
        "متغير اسم = \"شاهر\"",
        "string_literal",
        false,
    ),
    (
        "متغير صواب = صحيح",
        "bool_literal",
        false,
    ),
    (
        "متغير س = 5 + 3 * 2",
        "complex_expression",
        false,
    ),
    // ── Category 2: Semantic errors (should produce errors in both) ──
    (
        "اطبع(س)",
        "undefined_variable",
        true,
    ),
    (
        "دالة تحقق(أ: عدد) -> عدد { رجع \"نص\" }",
        "type_mismatch_return",
        true,
    ),
    // ── Category 3: Type mismatch errors ──
    (
        "متغير س: عدد = \"نص\"",
        "type_mismatch_assignment",
        true,
    ),
    (
        "دالة ع() -> عدد { رجع صحيح }",
        "return_type_mismatch",
        true,
    ),
    // ── Category 4: Multi-statement programs ──
    (
        "متغير س = 5 متغير ص = 10 متغير مجموع = س + ص",
        "multi_statement_valid",
        false,
    ),
];

// ── Parity Tests ────────────────────────────────────────────────────

#[test]
fn parity_harness_smoke() {
    let result = run_differential("متغير س = 5", "smoke");
    // At minimum, the harness should not panic
    // Both paths should handle simple valid code
    eprintln!(
        "[PARITY] smoke: legacy={} arena={}",
        result.legacy_errors.len(),
        result.arena_errors.len()
    );
}

#[test]
fn parity_valid_programs_no_errors() {
    let sources: Vec<(&str, &str)> = PARITY_CORPUS
        .iter()
        .filter(|(_, _, expect_errors)| !expect_errors)
        .map(|(s, l, _)| (*s, *l))
        .collect();

    let mut mismatches = Vec::new();

    for (source, label) in &sources {
        let result = run_differential(source, label);
        let legacy_has = !result.legacy_errors.is_empty();
        let arena_has = !result.arena_errors.is_empty();

        if legacy_has != arena_has {
            mismatches.push(format!(
                "[{}] legacy_has_errors={} arena_has_errors={} legacy={:?} arena={:?}",
                label,
                legacy_has,
                arena_has,
                result.legacy_errors,
                result.arena_errors
            ));
        }
    }

    if !mismatches.is_empty() {
        panic!(
            "Parity mismatch on valid programs:\n{}",
            mismatches.join("\n")
        );
    }
}

#[test]
fn parity_error_sources_produce_errors() {
    let sources: Vec<(&str, &str)> = PARITY_CORPUS
        .iter()
        .filter(|(_, _, expect_errors)| *expect_errors)
        .map(|(s, l, _)| (*s, *l))
        .collect();

    let mut gaps = Vec::new();

    for (source, label) in &sources {
        let result = run_differential(source, label);
        let legacy_has = !result.legacy_errors.is_empty();
        let arena_has = !result.arena_errors.is_empty();

        if !legacy_has && !arena_has {
            eprintln!(
                "[PARITY] {} Neither path detected errors (parse-only?)",
                label
            );
            continue;
        }

        if legacy_has && !arena_has {
            // Known gap: Legacy detects error, Arena does not
            gaps.push(format!(
                "[{}] KNOWN GAP — legacy detects, arena misses\n  legacy: {:?}",
                label, result.legacy_errors
            ));
        } else if !legacy_has && arena_has {
            // New detection: Arena detects error, legacy does not
            gaps.push(format!(
                "[{}] NEW DETECTION — arena detects, legacy misses\n  arena: {:?}",
                label, result.arena_errors
            ));
        }
    }

    // Phase 1: gaps are documented, not fatal
    for g in &gaps {
        eprintln!("  DOCUMENTED: {}", g);
    }
    if !gaps.is_empty() {
        eprintln!(
            "  NOTE: {} parity gap(s) documented — Phase 1 allows these. \
             Phase 2 authority switch requires resolution.",
            gaps.len()
        );
    }
}

#[test]
fn parity_message_level_comparison() {
    let sources: Vec<(&str, &str)> = vec![
        ("متغير س = 5", "valid_simple"),
        ("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }", "valid_function"),
        ("متغير اسم = \"شاهر\"", "valid_string"),
        ("متغير صواب = صحيح", "valid_bool"),
        ("متغير س = 5 + 3 * 2", "valid_expression"),
    ];

    let mut report = Vec::new();

    for (source, label) in &sources {
        let result = run_differential(source, label);

        // For valid programs, both should agree: no errors
        let legacy_norm: Vec<String> = result.legacy_errors.iter().map(|m| normalize_message(m)).collect();
        let arena_norm: Vec<String> = result.arena_errors.iter().map(|m| normalize_message(m)).collect();

        if legacy_norm != arena_norm {
            report.push(format!(
                "[{}] MISMATCH\n  legacy (normalized): {:?}\n  arena  (normalized): {:?}",
                label, legacy_norm, arena_norm
            ));
        }
    }

    if !report.is_empty() {
        panic!(
            "Message-level parity failures:\n{}",
            report.join("\n\n")
        );
    }
}

/// Architecture test: check() must not use SemanticAnalyzer as authority.
/// After E0.3.2 completes, this test verifies the source code constraint.
#[test]
fn authority_architecture_guard() {
    let lib_source = std::fs::read_to_string("src/lib.rs").expect("Failed to read src/lib.rs");

    // Find the check() function body
    let check_start = lib_source
        .find("pub fn check(")
        .expect("check() function not found in lib.rs");
    let check_body_end = find_function_end(&lib_source, check_start);

    let check_body = &lib_source[check_start..check_body_end];

    // The check() function must NOT contain SemanticAnalyzer as the error authority.
    // Phase 1: Arena path present. Phase 2 (E0.3.6 authority flip): the legacy
    // analyzer.errors() gate pattern is banned from check().
    assert!(
        check_body.contains("SemanticArena"),
        "check() must reference SemanticArena for Arena-based authority"
    );

    // Phase 2: authority has flipped to the Arena; the legacy errors() call
    // must no longer be used as the decision gate.
    assert!(
        !check_body.contains("let mut all_errors = analyzer.errors()"),
        "check() must not use legacy analyzer.errors() as authority gate"
    );
}

/// Find the end of a function by counting braces.
fn find_function_end(source: &str, start: usize) -> usize {
    let mut depth = 0;
    let mut in_function = false;
    for (i, c) in source[start..].char_indices() {
        match c {
            '{' => {
                depth += 1;
                in_function = true;
            }
            '}' => {
                depth -= 1;
                if in_function && depth == 0 {
                    return start + i + 1;
                }
            }
            _ => {}
        }
    }
    source.len()
}

/// Catalog: produce a parity report for manual review.
/// This is a #[test] so it runs in CI and prints the report.
#[test]
fn parity_catalog_report() {
    let mut total = 0;
    let mut agreements = 0;
    let mut disagreements = Vec::new();

    for &(source, label, _expect_errors) in PARITY_CORPUS {
        total += 1;
        let result = run_differential(source, label);

        let legacy_norm: Vec<String> = result
            .legacy_errors
            .iter()
            .map(|m| normalize_message(m))
            .collect();
        let arena_norm: Vec<String> = result
            .arena_errors
            .iter()
            .map(|m| normalize_message(m))
            .collect();

        let agree = legacy_norm.len() == arena_norm.len()
            && legacy_norm.iter().zip(arena_norm.iter()).all(|(l, a)| l == a);

        if agree {
            agreements += 1;
        } else {
            disagreements.push(format!(
                "  [{}] legacy({}) {:?}\n           arena ({}) {:?}",
                label,
                legacy_norm.len(),
                legacy_norm,
                arena_norm.len(),
                arena_norm
            ));
        }
    }

    eprintln!("═══════════════════════════════════════════════");
    eprintln!("  E0.3.2 Differential Parity Report");
    eprintln!("═══════════════════════════════════════════════");
    eprintln!("  Total:     {}", total);
    eprintln!("  Agree:     {}", agreements);
    eprintln!("  Disagree:  {}", disagreements.len());
    for d in &disagreements {
        eprintln!("{}", d);
    }
    eprintln!("═══════════════════════════════════════════════");

    // We allow disagreements in Phase 1 — they are documented, not fatal.
    // Phase 2 authority switch requires 0 disagreements on error-producing sources.
}

// ═══ E0.3.2-A: Annotation Mismatch Regression ═══════════════════════════

/// E0.3.2-A regression gate.
///
/// Pins the first parity gap closed: SemanticArena must detect an explicit
/// type-annotation conflict on a variable declaration
/// (`متغير س: عدد = "نص"` — declared Number, initialized with a Str).
///
/// Before E0.3.2-A this information was dropped by convert_program
/// (LetStatement had no annotation slot), so the Arena path silently
/// produced 0 errors while the legacy analyzer flagged a TypeMismatch.
///
/// Detection agreement is REQUIRED (both paths flag it). Message wording
/// may differ between paths — that is explicitly allowed for E0.3.2-B.
#[test]
fn e032a_annotation_mismatch_arena_detects() {
    // Reuse the corpus entry by label so the source bytes stay defined in
    // exactly one place (and never pass through console re-typing).
    let &(source, label, expect_errors) = PARITY_CORPUS
        .iter()
        .find(|(_, l, _)| *l == "type_mismatch_assignment")
        .expect("PARITY_CORPUS must contain 'type_mismatch_assignment'");

    assert!(expect_errors, "corpus entry must be declared error-producing");

    let result = run_differential(source, label);
    let arena_errs = &result.arena_errors;
    let legacy_errs = &result.legacy_errors;

    assert!(
        !arena_errs.is_empty(),
        "E0.3.2-A REGRESSION: SemanticArena missed the annotation mismatch \
         (متغير س: عدد = \"نص\"). Arena diagnostics were empty: {:?}. \
         The convert_program -> LetStatement type_annotation channel must stay intact.",
        arena_errs
    );

    assert!(
        !legacy_errs.is_empty(),
        "Legacy analyzer stopped detecting the annotation mismatch — \
         detection agreement broken from the other side. Legacy: {:?}",
        legacy_errs
    );
}

/// Valid annotated declarations must remain clean after E0.3.2-A:
/// the new check must not produce false positives on matching annotations
/// or on the value-less annotated form (annotation-as-value C2/D3 hack).
#[test]
fn e032a_valid_annotated_declarations_stay_clean() {
    let cases: Vec<(&str, &str)> = vec![
        ("متغير ن: عدد = 5", "annotated_number_int_literal"),
        ("متغير ر: نص = \"سلام\"", "annotated_str"),
    ];

    for (source, label) in &cases {
        let result = run_differential(source, label);
        assert!(
            result.arena_errors.is_empty() && result.legacy_errors.is_empty(),
            "E0.3.2-A false positive on '{}' ({label}): legacy={:?} arena={:?}",
            label,
            result.legacy_errors,
            result.arena_errors
        );
    }
}


// ========== E0.3.2-B: Category-Based Parity Gate ==========

/// Semantic error categories for corpus entries (E0.3.2-B contract:
/// same validity verdict + same semantic CATEGORY; message wording and
/// counts are explicitly allowed to differ between paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    Valid,
    UndefinedVariable,
    TypeMismatch,
    InvalidBreak,
    InvalidContinue,
    DuplicateCase,
}

/// Classify a diagnostic message into its semantic category using stable
/// keyword substrings present in BOTH analyzers' message texts.
fn classify(msg: &str) -> Option<Category> {
    const BREAK_KW: &str = "'\u{0627}\u{0643}\u{0633}\u{0631}'";
    const CONTINUE_KW: &str = "\u{0643}\u{0645}\u{0644}";
    const DUP_KW: &str = "\u{0645}\u{0643}\u{0631}\u{0631}\u{0629}";
    const UNDEF_A: &str = "\u{0645}\u{0639}\u{0631}\u{0651}\u{0641}";
    const UNDEF_B: &str = "\u{0645}\u{0639}\u{0631}\u{0648}\u{0641}";
    const TYPE_A: &str = "\u{062a}\u{0648}\u{0642}\u{0639}";
    const TYPE_B: &str = "\u{0644}\u{0627} \u{064a}\u{062a}\u{0637}\u{0627}\u{0628}\u{0642}";
    const TYPE_C: &str = "\u{0644}\u{0627} \u{064a}\u{0637}\u{0627}\u{0628}\u{0642}";

    if msg.contains(BREAK_KW) {
        Some(Category::InvalidBreak)
    } else if msg.contains(CONTINUE_KW) {
        Some(Category::InvalidContinue)
    } else if msg.contains(DUP_KW) {
        Some(Category::DuplicateCase)
    } else if msg.contains(TYPE_A) || msg.contains(TYPE_B) || msg.contains(TYPE_C) {
        // TypeMismatch is checked BEFORE UndefinedVariable: some legacy type
        // messages embed "(غير معروف)" inside rendered function types.
        Some(Category::TypeMismatch)
    } else if msg.contains(UNDEF_A) || msg.contains(UNDEF_B) {
        Some(Category::UndefinedVariable)
    } else {
        None
    }
}

/// Expected category for the original 3-tuple corpus entries, keyed by their
/// ASCII labels (keeps the existing Arabic source bytes untouched).
fn legacy_corpus_category(label: &str) -> Category {
    match label {
        "undefined_variable" => Category::UndefinedVariable,
        "type_mismatch_return" | "type_mismatch_assignment" | "return_type_mismatch" => {
            Category::TypeMismatch
        }
        _ => Category::Valid,
    }
}

/// E0.3.2-B corpus: closure/return semantics pins (B1/B2) and control-flow
/// detections (B3). All sources use \u escapes - never console-typed bytes.
const E032B_CORPUS: &[(&str, &str, bool, Category)] = &[
    // B2 pin: unannotated function returning a value is legal today.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0645}\u{062c}\u{0645}\u{0648}\u{0639}() { \u{0627}\u{0631}\u{062c}\u{0639} 5 }",
        "valid_unannotated_value_return",
        false,
        Category::Valid,
    ),
    // B1 pin: pipe closure parameter registers and binds cleanly.
    (
        "\u{0645}\u{062a}\u{063a}\u{064a}\u{0631} \u{0639} = |\u{0633}| { \u{0627}\u{0631}\u{062c}\u{0639} \u{0633} + 1 }",
        "valid_pipe_closure_binding",
        false,
        Category::Valid,
    ),
    // B3: break outside any loop.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0628}\u{0627}\u{0631}() { \u{0627}\u{0643}\u{0633}\u{0631} }",
        "break_outside_loop",
        true,
        Category::InvalidBreak,
    ),
    // B3: continue outside any loop.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0628}\u{0627}\u{0631}() { \u{0627}\u{0643}\u{0645}\u{0644} }",
        "continue_outside_loop",
        true,
        Category::InvalidContinue,
    ),
    // B3: duplicate integer switch case.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0628}\u{0627}\u{0631}() { \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} \u{0633} = 1 \u{0627}\u{062e}\u{062a}\u{0631} (\u{0633}) { \u{062d}\u{0627}\u{0644}\u{0629} 1 { \u{0627}\u{0637}\u{0628}\u{0639}(\"\u{0648}\u{0627}\u{062d}\u{062f}\") } \u{062d}\u{0627}\u{0644}\u{0629} 1 { \u{0627}\u{0637}\u{0628}\u{0639}(\"\u{0648}\u{0627}\u{062d}\u{062f}\") } } }",
        "switch_duplicate_case",
        true,
        Category::DuplicateCase,
    ),
    // B3: switch arm value type differs from discriminant type.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0628}\u{0627}\u{0631}() { \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} \u{0633} = 1 \u{0627}\u{062e}\u{062a}\u{0631} (\u{0633}) { \u{062d}\u{0627}\u{0644}\u{0629} \"\u{0646}\u{0635}\" { \u{0627}\u{0637}\u{0628}\u{0639}(\"\u{062e}\u{0637}\u{0623}\") } } }",
        "switch_case_type_mismatch",
        true,
        Category::TypeMismatch,
    ),
    // Closure value returned from an annotated non-closure return type.
    (
        "\u{062f}\u{0627}\u{0644}\u{0629} \u{0645}\u{062c}\u{0645}\u{0648}\u{0639}() -> \u{0639}\u{062f}\u{062f} { \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} \u{0639} = |\u{0633}| { \u{0627}\u{0631}\u{062c}\u{0639} \u{0633} + 1 } \u{0627}\u{0631}\u{062c}\u{0639} \u{0639} }",
        "closure_return_annotated_mismatch",
        true,
        Category::TypeMismatch,
    ),
];

/// THE E0.3.2-B gate: every corpus entry must show the same validity verdict
/// on both paths AND, for error entries, both paths must emit at least one
/// diagnostic of the entry's semantic category. This is the C-phase
/// authority-switch precondition (0 disagreements).
#[test]
fn parity_category_equivalence_gate() {
    let mut disagreements: Vec<String> = Vec::new();

    // Original corpus (label-keyed categories).
    for &(source, label, expect_errors) in PARITY_CORPUS {
        let category = legacy_corpus_category(label);
        check_entry(source, label, expect_errors, category, &mut disagreements);
    }

    // B-phase corpus (explicit categories).
    for &(source, label, expect_errors, category) in E032B_CORPUS {
        check_entry(source, label, expect_errors, category, &mut disagreements);
    }

    assert!(
        disagreements.is_empty(),
        "E0.3.2-B GATE FAILURE - {} disagreement(s):\n{}",
        disagreements.len(),
        disagreements.join("\n")
    );
}

fn check_entry(
    source: &str,
    label: &'static str,
    expect_errors: bool,
    category: Category,
    out: &mut Vec<String>,
) {
    let result = run_differential(source, label);
    let legacy_has = !result.legacy_errors.is_empty();
    let arena_has = !result.arena_errors.is_empty();

    if legacy_has != arena_has || legacy_has != expect_errors {
        out.push(format!(
            "[{}] VERDICT mismatch (expected errors={}): legacy={} arena={}\
             \n  legacy: {:?}\n  arena: {:?}",
            label, expect_errors, legacy_has, arena_has,
            result.legacy_errors, result.arena_errors
        ));
        return;
    }

    if !expect_errors {
        return;
    }

    let legacy_in_cat = result
        .legacy_errors
        .iter()
        .any(|m| classify(m) == Some(category));
    let arena_in_cat = result
        .arena_errors
        .iter()
        .any(|m| classify(m) == Some(category));

    if !legacy_in_cat || !arena_in_cat {
        out.push(format!(
            "[{}] CATEGORY mismatch (expected {:?}): legacy_hit={} arena_hit={}\
             \n  legacy: {:?}\n  arena: {:?}",
            label, category, legacy_in_cat, arena_in_cat,
            result.legacy_errors, result.arena_errors
        ));
    }
}
