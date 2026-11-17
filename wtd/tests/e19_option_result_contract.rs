//! E1.9 — Option / Result gates.
//!
//! خيار<ت> and نتيجه<ت،هـ> as REAL builtin generic enums flowing through the
//! whole chain: generic type → inference → ownership → pattern/match → MIR →
//! LLVM → executable.
//!
//! Evaluation contract (user directive, E1.9+): real programs weigh more than
//! test counts. Every gate compiles a real program; the capstone RUNS an
//! executable built from source that uses both types.
//!
//! Naming note: the error variant is فشل — "خطأ" lexes as Token::False and can
//! never be a callee; نجاح/فشل are the historically established pair (G-046).

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

struct Output {
    mir_names: Vec<String>,
    errors: Vec<String>,
    cache_keys: Vec<String>,
    mir_dump: String,
    ir: Option<String>,
}

fn compile(source: &str, want_ir: bool) -> Output {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    // Production parity: main.rs always attaches the authoritative registry.
    let registry = build_std_trait_registry();
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&registry);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    let mut ir = None;
    let mut mir_dump = String::new();
    if want_ir && errors.is_empty() {
        for f in &fns {
            mir_dump.push_str(&format!("{:?}\n", f));
        }
        ir = Some(
            generate_ir_from_mir(
                &fns,
                "e19_module",
                &mut sema,
                &HashMap::new(),
                &HashMap::new(),
            )
            .expect("generate LLVM IR for Option/Result contract fixture"),
        );
    }
    Output {
        mir_names: fns.iter().filter_map(|f| f.name.clone()).collect(),
        errors,
        cache_keys: a2m.instantiation_cache_keys(),
        mir_dump,
        ir,
    }
}

// ---------------------------------------------------------------------------
// 1 — Option: بعض / لا_شيء / match with payload binding, end to MIR
// ---------------------------------------------------------------------------

const OPTION_PROGRAM: &str = r#"
دالة ابحث(رمز: عدد) -> خيار<عدد> {
    اذا (رمز == 1) {
        ارجع بعض(42)
    }
    ارجع لا_شيء
}

دالة main() -> عدد {
    متغير أول = ابحث(1)
    طابق أول {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(-1) }
    }
    متغير ثانٍ = ابحث(5)
    طابق ثانٍ {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_01_option_some_none_match_to_mir() {
    let out = compile(OPTION_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "option program must compile clean, got {:?}",
        out.errors
    );
    // Constructors specialized into StructConstruct over the instance type.
    assert!(
        out.mir_dump.contains("enum_خيار<عدد>"),
        "instance enum type must appear in MIR"
    );
    // LLVM IR must carry the two-variant tagged layout through.
    let ir = out.ir.expect("IR requested");
    assert!(
        ir.contains("@e19_module") || ir.contains("define"),
        "IR text produced"
    );
}

#[test]
fn e19_01b_option_executable_prints_matched_values() {
    let out = compile(OPTION_PROGRAM, true);
    let ir = out.ir.expect("capstone needs IR");
    let dir = std::env::temp_dir().join("shahin_e19");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join("e19_option.exe");
    let exe_str = exe.to_string_lossy().to_string();
    shahin::qamar::compile::compile_to_exe(&ir, &exe_str, false)
        .expect("capstone: IR must link into an executable");
    let stdout = shahin::qamar::compile::run_exe(&exe_str).expect("capstone: executable runs");
    assert!(
        stdout.contains("42"),
        "بعض(42) arm must print its payload, got {:?}",
        stdout
    );
    assert!(
        stdout.contains("0"),
        "لا_شيء arm must take its branch, got {:?}",
        stdout
    );
    assert!(
        !stdout.contains("-1"),
        "the some-scrutinee must NOT fall into لا_شيء, got {:?}",
        stdout
    );
}

// ---------------------------------------------------------------------------
// 2 — Result: نجاح / فشل with DISTINCT T and E, propagation by match
// ---------------------------------------------------------------------------

const RESULT_PROGRAM: &str = r#"
دالة قسمة(أ: عدد, ب: عدد) -> نتيجه<عدد, نص> {
    اذا (ب == 0) {
        ارجع فشل("قسمة على صفر")
    }
    ارجع نجاح(أ / ب)
}

دالة main() -> عدد {
    طابق قسمة(10, 2) {
        نجاح(خ) => { اطبع(خ) }
        فشل(رسالة) => { اطبع(-9) }
    }
    طابق قسمة(3, 0) {
        نجاح(خ) => { اطبع(خ) }
        فشل(_) => { اطبع(-7) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_02_result_distinct_t_e_match_to_mir() {
    let out = compile(RESULT_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "result program must compile clean, got {:?}",
        out.errors
    );
    assert!(
        out.mir_dump.contains("enum_نتيجه<عدد, نص>"),
        "result instance type (T=عدد, E=نص) must appear in MIR"
    );
}

#[test]
fn e19_02b_result_executable_selects_both_sides() {
    let out = compile(RESULT_PROGRAM, true);
    let ir = out.ir.expect("capstone needs IR");
    let dir = std::env::temp_dir().join("shahin_e19");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join("e19_result.exe");
    let exe_str = exe.to_string_lossy().to_string();
    shahin::qamar::compile::compile_to_exe(&ir, &exe_str, false)
        .expect("capstone: IR must link into an executable");
    let stdout = shahin::qamar::compile::run_exe(&exe_str).expect("capstone: executable runs");
    assert!(
        stdout.contains("5"),
        "نجاح arm prints 10/2, got {:?}",
        stdout
    );
    assert!(
        stdout.contains("-7"),
        "فشل arm must be selected for division by zero, got {:?}",
        stdout
    );
    assert!(
        !stdout.contains("-9"),
        "نجاح arm must not fire on the failing call, got {:?}",
        stdout
    );
}

// ---------------------------------------------------------------------------
// 3 — Generic constructor function: بعض_الشيء<ت>(س: ت) -> خيار<ت>
// ---------------------------------------------------------------------------

const GENERIC_PROGRAM: &str = r#"
دالة بعض_الشيء<ت>(س: ت) -> خيار<ت> {
    ارجع بعض(س)
}

دالة main() -> عدد {
    طابق بعض_الشيء(42) {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_03_generic_ctor_function_specializes() {
    let out = compile(GENERIC_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "generic ctor program must compile clean, got {:?}",
        out.errors
    );
    // The declared-generic function monomorphizes like any E1.7 template…
    assert!(
        out.mir_names.iter().any(|n| n.starts_with("بعض_الشيء")),
        "بعض_الشيء must specialize, got {:?}",
        out.mir_names
    );
    // …and its body constructs the OPTION instance.
    assert!(
        out.mir_dump.contains("enum_خيار"),
        "generic body must construct a خيار instance, got {}",
        out.mir_dump.len()
    );
    // The instance must be CONCRETE: a template `enum_خيار<ت>` reaching MIR
    // means the TypeVar was never interned as a real instance.
    assert!(
        !out.mir_dump.contains("enum_خيار<ت>"),
        "a template Option instance leaked into MIR"
    );
}

// ---------------------------------------------------------------------------
// 4 — Ownership: خيار<نص> under match; bindings visible; no false moves
// ---------------------------------------------------------------------------

const OWNERSHIP_PROGRAM: &str = r#"
دالة غلاف(إدخال: نص) -> خيار<نص> {
    اذا (إدخال == "ح") {
        ارجع بعض(إدخال)
    }
    ارجع لا_شيء
}

دالة main() -> عدد {
    متغير ص = غلاف("ح")
    طابق ص {
        بعض(ق) => { اطبع(1) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_04_string_option_does_not_break_ownership() {
    let out = compile(OWNERSHIP_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "string-option program must compile clean (ownership included), got {:?}",
        out.errors
    );
    assert!(out.mir_dump.contains("enum_خيار<نص>"));
}

// ---------------------------------------------------------------------------
// 5 — Negatives: diagnosed, never silently defaulted, never ICE
// ---------------------------------------------------------------------------

#[test]
fn e19_05_bare_none_without_context_is_diagnosed() {
    let src = r#"
دالة main() -> عدد {
    متغير ش = لا_شيء
    ارجع 0
}
"#;
    let out = compile(src, false);
    assert!(
        out.errors.iter().any(|e| e.contains("تعذر استنتاج نوع")),
        "context-free لا_شيء must produce the Arabic inference diagnostic, got {:?}",
        out.errors
    );
}

#[test]
fn e19_05b_wrong_payload_kind_is_rejected_by_return_check() {
    let src = r#"
دالة واعد(وعد: عدد) -> خيار<عدد> {
    اذا (وعد == 1) {
        ارجع بعض(2)
    }
    ارجع بعض("نص_بدل_عدد")
}

دالة main() -> عدد {
    ارجع 0
}
"#;
    let out = compile(src, false);
    assert!(
        !out.errors.is_empty(),
        "payload type violation must be diagnosed"
    );
}

// ---------------------------------------------------------------------------
// 7 — One template, TWO concrete instances (عدد and نص) in the same program.
//     Regression pin for AO-ARENA-GENERIC-INSTANCE-NOT-INTERNED-01,
//     AO-ARENA-GENERIC-CALL-RETURN-01 and
//     AO-ARENA-PATTERN-PAYLOAD-TYPEVAR-01: the callee's signature, the call
//     destination, the constructor aggregate and the pattern projection must
//     all name the SAME concrete instance, and a text payload must be printed
//     as text rather than as the address of its buffer.
// ---------------------------------------------------------------------------

const GENERIC_TWO_INSTANCES_PROGRAM: &str = r#"
دالة غلاف<ت>(س: ت) -> خيار<ت> {
    ارجع بعض(س)
}

دالة main() -> عدد {
    طابق غلاف(42) {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    طابق غلاف("مرحبا") {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_07_one_template_two_concrete_instances() {
    let out = compile(GENERIC_TWO_INSTANCES_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "two-instantiation program must compile clean, got {:?}",
        out.errors
    );
    assert!(
        out.mir_dump.contains("enum_خيار<عدد>"),
        "the numeric call must construct enum_خيار<عدد>"
    );
    assert!(
        out.mir_dump.contains("enum_خيار<نص>"),
        "the text call must construct enum_خيار<نص>"
    );
    let ir = out.ir.expect("IR requested");
    assert!(
        ir.contains("@print_str"),
        "the text payload arm must dispatch to the string printer"
    );
}

#[test]
fn e19_07b_text_payload_prints_as_text() {
    let out = compile(GENERIC_TWO_INSTANCES_PROGRAM, true);
    let ir = out.ir.expect("capstone needs IR");
    let dir = std::env::temp_dir().join("shahin_e19");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join("e19_two_instances.exe");
    let exe_str = exe.to_string_lossy().to_string();
    shahin::qamar::compile::compile_to_exe(&ir, &exe_str, false)
        .expect("capstone: IR must link into an executable");
    let stdout = shahin::qamar::compile::run_exe(&exe_str).expect("capstone: executable runs");
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(
        lines.first().copied(),
        Some("42"),
        "the عدد instance must print its number, got {:?}",
        stdout
    );
    assert_eq!(
        lines.get(1).copied(),
        Some("مرحبا"),
        "the نص instance must print its text (an integer here means the \
         payload was typed as a template and printed as an address), got {:?}",
        stdout
    );
}


// ---------------------------------------------------------------------------
// 6 — CAPSTONE: one real program using BOTH Option and Result, compiled all
// the way to a runnable executable.
// ---------------------------------------------------------------------------

const CAPSTONE_PROGRAM: &str = r#"
دالة ابحث_عمر(اسم: عدد) -> خيار<عدد> {
    اذا (اسم == 1) {
        ارجع بعض(30)
    }
    ارجع لا_شيء
}

دالة اقسم(أ: عدد, ب: عدد) -> نتيجه<عدد, نص> {
    اذا (ب == 0) {
        ارجع فشل("صفر")
    }
    ارجع نجاح(أ / ب)
}

دالة main() -> عدد {
    طابق ابحث_عمر(1) {
        بعض(عمر) => { اطبع(عمر) }
        لا_شيء => { اطبع(-1) }
    }
    طابق ابحث_عمر(9) {
        بعض(عمر) => { اطبع(عمر) }
        لا_شيء => { اطبع(-2) }
    }
    طابق اقسم(100, 4) {
        نجاح(ناتج) => { اطبع(ناتج) }
        فشل(_) => { اطبع(-3) }
    }
    طابق اقسم(1, 0) {
        نجاح(ناتج) => { اطبع(ناتج) }
        فشل(_) => { اطبع(-4) }
    }
    ارجع 0
}
"#;

#[test]
fn e19_06_capstone_real_program_runs_end_to_end() {
    let out = compile(CAPSTONE_PROGRAM, true);
    assert!(
        out.errors.is_empty(),
        "capstone must compile clean through the full chain, got {:?}",
        out.errors
    );
    let ir = out.ir.expect("capstone needs LLVM IR");
    assert!(ir.contains("define"), "capstone must reach real LLVM IR");
    let dir = std::env::temp_dir().join("shahin_e19");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join("e19_capstone.exe");
    let exe_str = exe.to_string_lossy().to_string();
    shahin::qamar::compile::compile_to_exe(&ir, &exe_str, false)
        .expect("capstone: LLVM IR must link into an executable");
    let stdout = shahin::qamar::compile::run_exe(&exe_str).expect("capstone: executable runs");
    for expected in ["30", "25", "-2", "-4"] {
        assert!(
            stdout.contains(expected),
            "capstone output must contain {}, got {:?}",
            expected,
            stdout
        );
    }
    for forbidden in ["-1", "-3"] {
        assert!(
            !stdout.contains(forbidden),
            "capstone: wrong arm taken (found {})",
            forbidden
        );
    }
}
