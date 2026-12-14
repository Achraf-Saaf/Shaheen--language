use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::time::Instant;

fn compile_pipeline(source: &str, skip_llvm: bool) -> Result<(), Vec<String>> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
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
        if !sema.valid {
            let errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
            return Err(errors);
        }

        let mut a2m = ArenaToMir::new(&sema);
        let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
        if !mir_errors.is_empty() {
            return Err(mir_errors);
        }

        if skip_llvm {
            assert!(
                !mir_functions.is_empty(),
                "MIR should produce at least one function"
            );
            return Ok(());
        }

        use shahin::mir_to_ir::generate_ir_from_mir;
        use std::collections::HashMap;
        let ir = generate_ir_from_mir(
            &mir_functions,
            "stress_module",
            &mut sema,
            &HashMap::new(),
            &HashMap::new(),
        )
        .map_err(|error| vec![format!("LLVM generation failed: {error}")])?;
        assert!(!ir.is_empty(), "LLVM IR should be non-empty");
        Ok(())
    })
}

struct StressResult {
    name: &'static str,
    size_bytes: usize,
    functions: usize,
    duration_ms: u128,
    passed: bool,
}

impl StressResult {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            size_bytes: 0,
            functions: 0,
            duration_ms: 0,
            passed: false,
        }
    }
}

fn run_stress(mut r: StressResult, source: String, functions: usize) -> StressResult {
    r.size_bytes = source.len();
    r.functions = functions;
    let start = Instant::now();
    let res = std::panic::catch_unwind(|| compile_pipeline(&source, true));
    r.duration_ms = start.elapsed().as_millis();
    match res {
        Ok(Ok(())) => {
            r.passed = true;
            println!(
                "  ✓ Stress [{}]: {} bytes, {} funcs, {}ms | CLEAN COMPILE (no errors)",
                r.name, r.size_bytes, r.functions, r.duration_ms
            );
        }
        Ok(Err(e)) => {
            r.passed = true;
            println!(
                "  ✓ Stress [{}]: {} bytes, {} funcs, {}ms | COMPILED with {} diagnostics (OK)",
                r.name,
                r.size_bytes,
                r.functions,
                r.duration_ms,
                e.len()
            );
        }
        Err(panic_payload) => {
            let msg = panic_payload
                .downcast_ref::<String>()
                .map(|s| s.as_str())
                .or_else(|| panic_payload.downcast_ref::<&str>().map(|s| *s))
                .unwrap_or("<non-string panic>");
            eprintln!("  ⛔ [{}] CRASH/ICE: {}", r.name, msg);
            r.passed = false;
            println!(
                "  ⛔ Stress [{}]: {} bytes, {} funcs, {}ms | FAILED (ICE)",
                r.name, r.size_bytes, r.functions, r.duration_ms
            );
        }
    }
    r
}

#[test]
fn stress_project_01_massive_function_graph() {
    // 500 functions with cross-calls, exercising Name Resolution + Call Graph
    println!("  Stress Project 01: Massive Function Graph");
    let mut src = String::with_capacity(500_000);
    for i in 0..500usize {
        src.push_str(&format!("دالة fn{}() كـ عدد {{\n", i));
        src.push_str("    متغير نتيجة = 0;\n");
        for j in 0..8 {
            let callee = (i + j + 1) % 500;
            src.push_str(&format!("    نتيجة = نتيجة + fn{}();\n", callee));
        }
        src.push_str("    أعد نتيجة;\n}\n");
    }
    let r = run_stress(StressResult::new("P1-FnGraph"), src, 500);
    assert!(r.passed, "Project 01 (Massive Function Graph) must not ICE");
    assert!(
        r.duration_ms < 30_000,
        "Project 01 should complete within 30s"
    );
}

#[test]
fn stress_project_02_deep_nested_control_flow() {
    // Deeply nested if/else + blocks, exercising parser stack + MIR CFG
    println!("  Stress Project 02: Deep Nested Control Flow");
    let mut src = String::with_capacity(300_000);
    src.push_str("دالة deep_flow() كـ عدد {\n");
    src.push_str("    متغير قيمة = 0;\n");
    for depth in 0..200 {
        src.push_str(&format!(
            "    إذا ({} > 0) {{\n        قيمة = قيمة + 1;\n",
            depth
        ));
    }
    src.push_str("        قيمة = قيمة + 999;\n");
    for _ in 0..200 {
        src.push_str("    }\n");
    }
    src.push_str("    أعد قيمة;\n}\n");

    src.push_str("دالة while_stress() كـ عدد {\n");
    src.push_str("    متغير ع = 0;\n");
    src.push_str("    بينما (ع < 100) { ع = ع + 1; }\n");
    src.push_str("    أعد ع;\n}\n");

    src.push_str("دالة for_stress() كـ عدد {\n");
    src.push_str("    متغير م = 0;\n");
    for k in 0..30 {
        src.push_str(&format!(
            "    لكل س{} من 0 إلى 10 {{ م = م + س{}; }}\n",
            k, k
        ));
    }
    src.push_str("    أعد م;\n}\n");
    let r = run_stress(StressResult::new("P2-DeepFlow"), src, 3);
    assert!(r.passed, "Project 02 (Deep Control Flow) must not ICE");
    assert!(
        r.duration_ms < 20_000,
        "Project 02 should complete within 20s"
    );
}

#[test]
fn stress_project_03_struct_array_matrix() {
    // Lots of struct types, arrays, field access — exercising type system + ownership
    println!("  Stress Project 03: Struct + Array Matrix");
    let mut src = String::with_capacity(400_000);
    for i in 0..80usize {
        src.push_str(&format!("هيكل بنية{} {{\n", i));
        for f in 0..5 {
            src.push_str(&format!("    حقل{}: عدد,\n", f));
        }
        src.push_str("}\n");
    }
    src.push_str("دالة بناء_الهياكل() كـ عدد {\n");
    for i in 0..80usize {
        src.push_str(&format!(
            "    متغير ب{} = بنية{} {{ حقل0: {}, حقل1: {}, حقل2: {}, حقل3: {}, حقل4: {} }};\n",
            i,
            i,
            i,
            i + 1,
            i + 2,
            i + 3,
            i + 4
        ));
        src.push_str(&format!("    متغير س{} = ب{}.حقل0 + ب{}.حقل2;\n", i, i, i));
    }
    src.push_str("    متغير ص = مصفوفة [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];\n");
    for i in 0..50 {
        src.push_str(&format!(
            "    متقر ص[{}] = ص[{}] + {};\n",
            i % 10,
            (i + 3) % 10,
            i
        ));
    }
    src.push_str("    أعد 42;\n}\n");
    let r = run_stress(StressResult::new("P3-StructArray"), src, 1);
    assert!(r.passed, "Project 03 (Struct Array) must not ICE");
    assert!(
        r.duration_ms < 20_000,
        "Project 03 should complete within 20s"
    );
}

#[test]
fn stress_project_04_large_arithmetic_exprs() {
    // Huge arithmetic expressions — exercising MIR + constant folding + type checker
    println!("  Stress Project 04: Large Arithmetic Expressions");
    let mut src = String::with_capacity(600_000);
    src.push_str("دالة ضخم() كـ عدد {\n");
    let n_vars = 200;
    for i in 0..n_vars {
        src.push_str(&format!("    متغير ف{} = {};\n", i, i));
    }
    // Build a huge balanced expression: (f0 OP f1) OP (f2 OP f3) ...
    src.push_str("    متغير نتيجة = ");
    let mut expr_parts: Vec<String> = Vec::new();
    for i in 0..n_vars {
        let op = match i % 4 {
            0 => "+",
            1 => "-",
            2 => "*",
            _ => "*",
        };
        if i == 0 {
            expr_parts.push(format!("(ف{} {} 1)", i, op));
        } else {
            let last = expr_parts.pop().unwrap();
            expr_parts.push(format!("({} {} ف{})", last, op, i));
        }
    }
    src.push_str(&expr_parts[0]);
    src.push_str(";\n");

    // More complex: chained comparisons
    src.push_str("    إذا (نتيجة > 0 && نتيجة < 999999 && نتيجة != 12345) {\n");
    src.push_str("        نتيجة = نتيجة / 2;\n");
    src.push_str("    } وإلا {\n");
    src.push_str("        نتيجة = نتيجة * 3;\n");
    src.push_str("    }\n");
    src.push_str("    أعد نتيجة;\n}\n");
    let r = run_stress(StressResult::new("P4-BigMath"), src, 1);
    assert!(r.passed, "Project 04 (Large Arithmetic) must not ICE");
    assert!(
        r.duration_ms < 20_000,
        "Project 04 should complete within 20s"
    );
}

#[test]
fn stress_project_05_multifeature_simulation() {
    // Realistic mix: functions + structs with methods + if/else + loops + arrays + print
    println!("  Stress Project 05: Multi-Feature Realistic Simulation");
    let mut src = String::with_capacity(800_000);
    src.push_str("هيكل نقطة { س: عدد, ص: عدد }\n");
    src.push_str("هيكل دائرة { مركز: نقطة, نصف_قطر: عدد }\n");
    src.push_str("دالة جديدة(س: عدد, ص: عدد) كـ نقطة { أعد نقطة { س: س, ص: ص }; }\n");
    src.push_str("دالة مساحة(د: دائرة) كـ عدد { أعد 3 * د.نصف_قطر * د.نصف_قطر; }\n");
    for i in 0..150 {
        src.push_str(&format!("دالة عملية{}() كـ عدد {{\n", i));
        src.push_str("    متغير مجموع = 0;\n");
        src.push_str(&format!("    لكل ف من 0 إلى {} {{\n", i + 5));
        src.push_str("        مجموع = مجموع + ف;\n");
        src.push_str("        إذا (ف % 2 == 0) { مجموع = مجموع + 1; }\n");
        src.push_str("        وإلا { مجموع = مجموع - 1; }\n");
        src.push_str("    }\n");
        src.push_str(&format!("    متغير ن = جديدة({}, {});\n", i, i + 10));
        src.push_str(&format!(
            "    متغير م = دائرة {{ مركز: ن, نصف_قطر: {} }};\n",
            i + 2
        ));
        src.push_str("    مجموع = مجموع + مساحة(م) + ن.س + ن.ص;\n");
        src.push_str("    أعد مجموع;\n}\n");
    }
    src.push_str("دالة تشغيل_الكل() كـ عدد {\n");
    src.push_str("    متغير النتيجة = 0;\n");
    for i in 0..150 {
        src.push_str(&format!("    النتيجة = النتيجة + عملية{}();\n", i));
    }
    src.push_str("    أعد النتيجة;\n}\n");
    let r = run_stress(StressResult::new("P5-MultiFeature"), src, 153);
    assert!(r.passed, "Project 05 (MultiFeature) must not ICE");
    assert!(
        r.duration_ms < 45_000,
        "Project 05 should complete within 45s"
    );
}
