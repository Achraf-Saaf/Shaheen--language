//! # E1.5 — Generic Function Semantics / Call-Site Instantiation
//!
//! Certification corpus. The gate is NOT "semantic layer knows the type":
//!
//!   Generic call → concrete substitution → ACTUAL specialized MIR
//!
//! Each case runs the full pipeline (parse → semantic → monomorphization →
//! MIR) and asserts on the emitted MIR function set and/or LLVM IR.
//!
//! Corpus (per E1.5-E mandate):
//!  1. identity + explicit argument      (turbofish)
//!  2. identity + inferred argument
//!  3. two generic parameters
//!  4. generic return type
//!  5. nested generic call
//!  6. wrong arity        → diagnostic, NO ICE
//!  7. incompatible arg   → diagnostic, NO ICE
//!  8. two calls, same T  → ONE specialization
//!  9. two calls, diff T  → TWO specializations
//! 10. recursion guard    → terminates

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::collections::HashMap;

/// Full pipeline result: LLVM IR + MIR function names + semantic diagnostics.
struct Pipeline {
    ir: String,
    mir_names: Vec<String>,
    diags: Vec<String>,
}

fn run_pipeline(source: &str) -> Result<Pipeline, Vec<String>> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }
    let normalized = normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let diags: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

    // E1.5-D: instantiation requests must reach the queue for valid calls.
    // (checked per-test where applicable via mir_names)

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, _mir_errors) = a2m.generate_mir(&arena, &sema, root);

    let mir_names: Vec<String> = mir_functions
        .iter()
        .filter_map(|f| f.name.clone())
        .collect();

    let ir = generate_ir_from_mir(
        &mir_functions,
        "e15",
        &mut sema,
        &HashMap::new(),
        &HashMap::new(),
    )
    .map_err(|error| vec![format!("LLVM generation failed: {error}")])?;

    Ok(Pipeline {
        ir,
        mir_names,
        diags,
    })
}

/// Mirror of the lexer's identifier normalization (hamza stripping, ة→ه, ى→ي).
fn normalize_name(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{0623}' | '\u{0625}' | '\u{0622}' => '\u{0627}', // أ إ آ → ا
            '\u{0629}' => '\u{0647}',                           // ة → ه
            '\u{0649}' => '\u{064A}',                           // ى → ي
            other => other,
        })
        .collect()
}

/// Count specializations of a base function name (mangled as `base__xx`).
/// The base name is normalized the same way the compiler normalizes
/// identifiers before matching MIR function names.
fn count_specializations(names: &[String], base: &str) -> usize {
    let base_norm = normalize_name(base);
    names
        .iter()
        .filter(|n| {
            let n_norm = normalize_name(n);
            n_norm.starts_with(&base_norm) && n.contains("__")
        })
        .count()
}

// ═══════════════════════════════════════════════════════════════════════
// 1. Identity + explicit argument (turbofish)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_identity_explicit_argument() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<عدد>(42)
        }
    "#,
    )
    .expect("valid program");

    // GATE: specialized instance EXISTS in MIR — not just call-site mangling
    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        1,
        "exactly one specialization expected. MIR fns: {:?}",
        p.mir_names
    );
    // No diagnostics on valid turbofish
    assert!(
        p.diags.is_empty(),
        "valid turbofish must have no diagnostics: {:?}",
        p.diags
    );
}

#[test]
fn e15_identity_explicit_specialized_signature_is_i64() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<عدد>(42)
        }
    "#,
    )
    .expect("valid program");

    // GATE: the specialized body is lowered with CONCRETE type (i64 for عدد)
    assert!(
        p.ir.contains("define i64 @"),
        "specialized identity must have concrete i64 signature. IR:\n{}",
        p.ir
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 2. Identity + inferred argument
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_identity_inferred_argument() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية(42)
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        1,
        "inference must produce one specialization. MIR fns: {:?}",
        p.mir_names
    );
    assert!(p.diags.is_empty(), "no diagnostics expected: {:?}", p.diags);
}

// ═══════════════════════════════════════════════════════════════════════
// 3. Two generic parameters
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_two_generic_parameters_explicit() {
    let p = run_pipeline(
        r#"
        دالة أول<أ, ب>(س: أ، ص: ب) -> عدد { ارجع 1 }
        دالة main() {
            متغير ن = أول::<عدد, نص>(42، "مرحبا")
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "أول"),
        1,
        "one specialization for two-param call. MIR fns: {:?}",
        p.mir_names
    );
}

#[test]
fn e15_two_generic_parameters_inferred() {
    let p = run_pipeline(
        r#"
        دالة أول<أ, ب>(س: أ، ص: ب) -> عدد { ارجع 1 }
        دالة main() {
            متغير ن = أول(42، "مرحبا")
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "أول"),
        1,
        "inference across two params must specialize. MIR fns: {:?}",
        p.mir_names
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 4. Generic return type
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_generic_return_type_reaches_caller() {
    let p = run_pipeline(
        r#"
        دالة صانع<ت>(س: ت) -> ت { ارجع س }
        دالة main() -> عدد {
            ارجع صانع::<عدد>(7)
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(count_specializations(&p.mir_names, "صانع"), 1);
    // The specialized instance's concrete type flows to the caller context:
    // main returns i64 and calls the i64-specialized صانع
    assert!(
        p.ir.contains("define i64 @"),
        "main returning generic-result must be i64-typed. IR:\n{}",
        p.ir
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 5. Nested generic call
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_nested_generic_call() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية(الهوية(42))
        }
    "#,
    )
    .expect("valid program");

    // Both nested calls are T=عدد → dedup to exactly ONE specialization
    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        1,
        "nested same-T calls dedup to one specialization. MIR fns: {:?}",
        p.mir_names
    );
}

#[test]
fn e15_nested_generic_call_mixed_types() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية(الهوية::<نص>("مرحبا"))
        }
    "#,
    )
    .expect("valid program");

    // Inner: نص; outer: ت = نص (result of inner) → both are نص
    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        1,
        "inner نص flows into outer ت. MIR fns: {:?}",
        p.mir_names
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 6. Wrong arity → diagnostic, NO ICE
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_wrong_arity_is_diagnostic_not_ice() {
    let result = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<عدد, نص>(42)
        }
    "#,
    );

    // Must NOT crash (ICE = Err from run_pipeline)
    let p = result.expect("wrong arity must never ICE the compiler");
    assert!(!p.diags.is_empty(), "wrong arity must produce a diagnostic");
    assert!(
        p.diags.iter().any(|d| d.contains("لا يطابق عدد المعاملات")),
        "arity diagnostic expected, got: {:?}",
        p.diags
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 7. Incompatible explicit argument → diagnostic, NO ICE
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_incompatible_explicit_argument_is_diagnostic() {
    let result = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<نص>(42)
        }
    "#,
    );

    let p = result.expect("type mismatch must never ICE the compiler");
    assert!(
        p.diags.iter().any(|d| d.contains("لا يطابق النوع الصريح")),
        "mismatch between arg type and explicit type arg must be diagnosed: {:?}",
        p.diags
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 8. Two calls, same T → ONE specialization (dedup/cache)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_same_type_twice_single_specialization() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير أ = الهوية::<عدد>(42)
            متغير ب = الهوية::<عدد>(43)
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        1,
        "dedup cache must emit ONE instance. MIR fns: {:?}",
        p.mir_names
    );
    assert!(p.diags.is_empty());
}

// ═══════════════════════════════════════════════════════════════════════
// 9. Two calls, different T → TWO specializations
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_different_types_two_specializations() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير أ = الهوية::<عدد>(42)
            متغير ب = الهوية::<نص>("مرحبا")
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "الهويه"),
        2,
        "each distinct T gets its own instance. MIR fns: {:?}",
        p.mir_names
    );
}

#[test]
fn e15_two_specs_have_distinct_concrete_signatures() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير أ = الهوية::<عدد>(42)
            متغير ب = الهوية::<منطقي>(صحيح)
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(count_specializations(&p.mir_names, "الهويه"), 2);
    // عدد → i64 signature present in IR
    assert!(
        p.ir.contains("define i64 @"),
        "عدد specialization must be i64. IR:\n{}",
        p.ir
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 10. Recursive / dependent instantiation guard → terminates
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_recursion_guard_terminates() {
    // A generic function calling itself through another generic function —
    // the work queue + dedup cache must terminate.
    let p = run_pipeline(
        r#"
        دالة داخلية<ت>(س: ت) -> ت { ارجع س }
        دالة خارجية<ت>(س: ت) -> ت { ارجع داخلية(س) }
        دالة main() {
            متغير ن = خارجية::<عدد>(5)
        }
    "#,
    );

    // Terminates without hanging/ICE
    let p = p.expect("dependent instantiation must terminate");
    assert_eq!(
        count_specializations(&p.mir_names, "خارجية"),
        1,
        "outer specialized once. MIR fns: {:?}",
        p.mir_names
    );
    assert_eq!(
        count_specializations(&p.mir_names, "داخلية"),
        1,
        "inner specialized once via dependency. MIR fns: {:?}",
        p.mir_names
    );
}

// ═══════════════════════════════════════════════════════════════════════
// Contract guards — GenericParam stays GenericParam until instantiation
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e15_generic_template_not_lowered_when_uncalled() {
    // A declared-but-uncalled generic function produces no specialized MIR
    let p = run_pipeline(
        r#"
        دالة غير_مستدعاة<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = 1
        }
    "#,
    )
    .expect("valid program");

    assert_eq!(
        count_specializations(&p.mir_names, "غير_مستدعاة"),
        0,
        "uncalled generic must not be instantiated. MIR fns: {:?}",
        p.mir_names
    );
}

// GEN-SOUND-01: a rejected explicit substitution must never be monomorphized.
// The pipeline intentionally still captures the MIR/IR products here: the
// assertion proves the semantic rejection is a pre-codegen barrier, not merely
// a diagnostic printed alongside an emitted specialization.
#[test]
fn gen_sound_01_explicit_mismatch_emits_no_specialization() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<نص>(42)
        }
    "#,
    )
    .expect("a generic type mismatch must be diagnosed, not ICE");

    assert!(
        !p.diags.is_empty(),
        "explicit نص with عدد argument must be rejected: {:?}",
        p.diags
    );
    assert_eq!(
        count_specializations(&p.mir_names, "الهوية"),
        0,
        "invalid explicit substitution must not emit a specialized MIR function: {:?}",
        p.mir_names
    );
}

#[test]
fn gen_sound_01_explicit_arity_mismatch_emits_no_specialization() {
    let p = run_pipeline(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<عدد, نص>(42)
        }
    "#,
    )
    .expect("a generic arity mismatch must be diagnosed, not ICE");

    assert!(
        !p.diags.is_empty(),
        "wrong explicit generic arity must be rejected: {:?}",
        p.diags
    );
    assert_eq!(
        count_specializations(&p.mir_names, "الهوية"),
        0,
        "invalid explicit generic arity must not emit MIR: {:?}",
        p.mir_names
    );
}
