// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-05 — D1: production infix result-local type propagation
//
// Contract: spec/contract.md §14.x, spec/03_operators.md §3.12
// Authority: AO-POST-AUDIT-05 (D1 ONLY)
//
// Defect under test (production / legacy `ast_to_mir` path):
//   `lower_infix_expression` hardcoded every infix result local to
//   `number_type()`. A comparison therefore produced an i64 result that had
//   to be widened back to i1 at a Boolean sink, emitting ill-formed IR
//   (`zext i1 -> i64` followed by `ret i1`) that `llc` rejects.
//
// Fix: the result local (and the `Rvalue::BinaryOp` result type) now carries
//   the operator's own semantic result type:
//     comparisons `== != < <= > >=`  -> منطقي / Boolean (i1)
//     arithmetic/bitwise/shift       -> عدد   / Number  (i64)
//
// Evidence levels exercised here, kept separate:
//   STATIC/MIR  — `lower_production` result-local `ty`
//   IR          — `prod_ir` text
//   COMPILATION — `compile_to_exe`
//   EXEC        — `run_exe` stdout
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction, Place, Rvalue};
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

#[path = "common/timeouts.rs"]
mod timeouts;

// ---------------------------------------------------------------------------
// Production harness: legacy `ast_to_mir` path (`generate_mir_from_program`),
// i.e. the default (non-`--arena`) pipeline authority. Diagnostics are
// asserted clean so a silently-dropped construct cannot pass.
// ---------------------------------------------------------------------------
fn lower_production(source: &str) -> (Vec<MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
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
    let mir_errors: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(mir_errors.is_empty(), "MIR errors: {:?}", mir_errors);
    (mir, sema)
}

/// STATIC/MIR: every infix `Rvalue::BinaryOp` observed, as
/// `(op, result_type_kind, destination_local_type_kind)`.
fn prod_infix_types(source: &str) -> Vec<(String, String, String)> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let (mir, sema) = lower_production(&source);
        let bool_id = sema.boolean_type();
        let num_id = sema.number_type();
        let mut out = Vec::new();
        for f in &mir {
            for b in &f.blocks {
                for ins in &b.instructions {
                    if let Instruction::Assign(place, Rvalue::BinaryOp(ty, op, _, _)) = ins {
                        let r_kind = kind_name(*ty, bool_id, num_id);
                        let Place::Local { local, .. } = place;
                        let l_kind = f
                            .locals
                            .get(*local)
                            .map(|l| kind_name(l.ty, bool_id, num_id))
                            .unwrap_or_else(|| "other".to_string());
                        out.push((format!("{:?}", op), r_kind, l_kind));
                    }
                }
            }
        }
        out
    })
}

fn kind_name(
    id: shahin::semantic_arena::TypeId,
    bool_id: shahin::semantic_arena::TypeId,
    num_id: shahin::semantic_arena::TypeId,
) -> String {
    if id == bool_id {
        "boolean".to_string()
    } else if id == num_id {
        "number".to_string()
    } else {
        "other".to_string()
    }
}

/// IR: production MIR -> LLVM IR text.
fn prod_ir(source: &str) -> String {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let (mir, mut sema) = lower_production(&source);
        generate_ir_from_mir(&mir, "ao05_d1", &mut sema, &HashMap::new())
            .expect("generate LLVM IR for type-propagation fixture")
    })
}

/// MIR: production MIR serialized as JSON (for constant-fold evidence).
fn prod_mir_json(source: &str) -> String {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let (mir, _sema) = lower_production(&source);
        mir.iter()
            .map(|f| f.to_json())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// EXEC: compile the production IR and run it, returning captured stdout.
fn prod_compile_and_run(source: &str, exe_name: &str) -> Result<String, String> {
    let text = prod_ir(source);
    let exe_name = exe_name.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join(&exe_name);
        let exe_str = exe.to_string_lossy().to_string();
        let res = shahin::qamar::compile::compile_to_exe(&text, &exe_str, false)
            .map_err(|e| format!("compile_to_exe failed: {}\n--- IR ---\n{}", e, text))
            .and_then(|_| shahin::qamar::compile::run_exe(&exe_str));
        let _ = tx.send(res);
    });
    match rx.recv_timeout(timeouts::compile_timeout()) {
        Ok(res) => res,
        Err(_) => Err("compile/run timed out".to_string()),
    }
}

// ---------------------------------------------------------------------------
// Program used for the STATIC/MIR operator-class sweep. Operands are function
// parameters so nothing constant-folds away the `BinaryOp`, and every result
// is consumed (comparisons via `اذا`, number results via the returned sum) so
// MIR dead-code elimination cannot remove them.
// ---------------------------------------------------------------------------
const OPS_PROGRAM: &str = r#"
دالة تجربه(ك: عدد, ل: عدد) -> عدد {
    متغير ا = ك == ل
    متغير ب = ك != ل
    متغير ت = ك < ل
    متغير ث = ك <= ل
    متغير ج = ك > ل
    متغير ح = ك >= ل
    متغير خ = ك + ل
    متغير د = ك - ل
    متغير ذ = ك * ل
    متغير ر = ك / ل
    متغير ز = ك % ل
    متغير ش = ك & ل
    متغير ص = ك | ل
    متغير ض = ك ^ ل
    متغير ط = ك << ل
    متغير ظ = ك >> ل
    اذا ا { اطبع_عدد(0) }
    اذا ب { اطبع_عدد(0) }
    اذا ت { اطبع_عدد(0) }
    اذا ث { اطبع_عدد(0) }
    اذا ج { اطبع_عدد(0) }
    اذا ح { اطبع_عدد(0) }
    ارجع خ + د + ذ + ر + ز + ش + ص + ض + ط + ظ
}
"#;

fn expected_kind(op: &str) -> &'static str {
    match op {
        "Eq" | "Ne" | "Lt" | "Le" | "Gt" | "Ge" => "boolean",
        _ => "number",
    }
}

#[test]
fn d1_static_comparisons_are_boolean_others_number() {
    let results = prod_infix_types(OPS_PROGRAM);
    assert!(
        !results.is_empty(),
        "no infix BinaryOp observed (were the result locals eliminated?): {:?}",
        results
    );

    let mut seen: HashMap<String, String> = HashMap::new();
    for (op, result_kind, local_kind) in &results {
        let expected = expected_kind(op);
        assert_eq!(
            result_kind, expected,
            "operator {} must produce a {} result; got {:?}",
            op, expected, results
        );
        assert_eq!(
            local_kind, expected,
            "operator {} destination local must be {}; got {:?}",
            op, expected, results
        );
        seen.insert(op.clone(), result_kind.clone());
    }

    for op in [
        "Eq", "Ne", "Lt", "Le", "Gt", "Ge", "Add", "Sub", "Mul", "Div", "Mod", "And", "Or", "Xor",
        "Shl", "Shr",
    ] {
        assert!(seen.contains_key(op), "operator {} was never observed", op);
    }
    assert_eq!(
        seen.len(),
        16,
        "exactly the 16 infix operators must be classified; got {:?}",
        seen
    );
}

#[test]
fn d1_ir_boolean_return_is_direct_i1() {
    // The exact documented function: `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }`.
    let ir = prod_ir("دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }\n");
    assert!(
        ir.contains("icmp eq i64"),
        "comparison must be an i64 icmp:\n{}",
        ir
    );
    assert!(
        ir.contains("ret i1"),
        "boolean return must be `ret i1`:\n{}",
        ir
    );
    assert!(
        !ir.contains("zext i1"),
        "the Boolean comparison result must NOT be widened back to i64:\n{}",
        ir
    );
}

#[test]
fn d1_ir_comparison_in_if_uses_i1_discriminant() {
    let ir = prod_ir("دالة ف(أ: عدد) -> عدد { اذا أ == 1 { ارجع 5 }\n ارجع 9 }\n");
    assert!(
        ir.contains("icmp eq i64"),
        "comparison must be an i64 icmp:\n{}",
        ir
    );
    assert!(
        ir.contains("switch i1"),
        "an `اذا` over a comparison must branch on an i1 discriminant:\n{}",
        ir
    );
}

// ---------------------------------------------------------------------------
// EXEC — the decisive end-to-end evidence. The wrapper `main` does not
// reliably expose a user return value, so runtime behaviour is observed via
// `اطبع_عدد` (mapped to the runtime `print_i64`) on stdout.
// ---------------------------------------------------------------------------

#[test]
fn d1_exec_boolean_return_comparison() {
    // Pre-fix this program does not even compile: `ف` emitted `ret i1` from an
    // i64 value. Post-fix it compiles and runs, and the true branch is taken.
    let src = r#"
دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }

دالة main() -> عدد {
    اذا ف(1) { اطبع_عدد(111) }
    اذا ف(2) { اطبع_عدد(222) }
    ارجع 0
}
"#;
    let out = prod_compile_and_run(src, "ao05_d1_bool_ret.exe")
        .expect("boolean-returning comparison program must compile and run");
    assert!(
        out.contains("111"),
        "true branch must run; stdout={:?}",
        out
    );
    assert!(
        !out.contains("222"),
        "false branch must not run; stdout={:?}",
        out
    );
}

#[test]
fn d1_exec_comparison_in_if_no_regression() {
    let src = r#"
دالة main() -> عدد {
    متغير ن = 9
    اذا ن == 9 { اطبع_عدد(909) }
    اذا ن != 9 { اطبع_عدد(0) }
    اذا ن < 10 { اطبع_عدد(919) }
    اذا ن > 10 { اطبع_عدد(0) }
    ارجع 0
}
"#;
    let out = prod_compile_and_run(src, "ao05_d1_if_cmp.exe")
        .expect("comparison inside `اذا` must compile and run");
    assert!(
        out.contains("909"),
        "`==` branch must run; stdout={:?}",
        out
    );
    assert!(out.contains("919"), "`<` branch must run; stdout={:?}", out);
}

#[test]
fn d1_exec_o1_arithmetic_shift_comparison() {
    // O-1: `>>` is sign-preserving, so `(-8) >> 1 == -4`.
    let src = r#"
دالة main() -> عدد {
    متغير س = 0 - 8
    اذا س >> 1 == 0 - 4 { اطبع_عدد(310) } والا { اطبع_عدد(0) }
    ارجع 0
}
"#;
    let out = prod_compile_and_run(src, "ao05_d1_o1.exe")
        .expect("arithmetic-shift comparison program must compile and run");
    assert!(
        out.contains("310"),
        "(-8) >> 1 must equal -4; stdout={:?}",
        out
    );
}

#[test]
fn d1_o3_shl_63_folds_to_i64_min_in_production_mir() {
    // O-3: the representation is signed 64-bit; `1 << 63 == i64::MIN`.
    let json = prod_mir_json("دالة الرئيسية() -> عدد { ارجع 1 << 63 }\n");
    assert!(
        json.contains("-9223372036854775808"),
        "`1 << 63` must fold to i64::MIN in production MIR:\n{}",
        json
    );
}

#[test]
fn d1_exec_o3_shl_63_runtime() {
    let src = "دالة main() -> عدد { اطبع_عدد(1 << 63)\n ارجع 0 }\n";
    let out =
        prod_compile_and_run(src, "ao05_d1_o3.exe").expect("shl program must compile and run");
    assert!(
        out.contains("-9223372036854775808"),
        "`1 << 63` must print i64::MIN at runtime; stdout={:?}",
        out
    );
}
