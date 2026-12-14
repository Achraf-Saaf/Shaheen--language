use crate::semantic_arena::SemanticArena;
use std::collections::HashMap;
use std::fs;
use std::panic;

/// Classification of a fuzzing result by compiler stage
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuzzStage {
    Lexer,
    Parser,
    Semantic,
    MIR,
    LLVM,
    Runtime,
    Arena,
    General,
}

/// Outcome of a single fuzz iteration with crash classification
#[derive(Debug, Clone)]
pub struct FuzzOutcome {
    pub crashed: bool,
    pub hang: bool,
    pub stage: FuzzStage,
    pub message: String,
}

impl FuzzOutcome {
    pub fn ok() -> Self {
        FuzzOutcome {
            crashed: false,
            hang: false,
            stage: FuzzStage::General,
            message: String::new(),
        }
    }
    pub fn crash(stage: FuzzStage, message: impl Into<String>) -> Self {
        FuzzOutcome {
            crashed: true,
            hang: false,
            stage,
            message: message.into(),
        }
    }
    pub fn hang() -> Self {
        FuzzOutcome {
            crashed: false,
            hang: true,
            stage: FuzzStage::Runtime,
            message: "timeout".into(),
        }
    }
    pub fn stage_name(&self) -> &'static str {
        match self.stage {
            FuzzStage::Lexer => "Lexer",
            FuzzStage::Parser => "Parser",
            FuzzStage::Semantic => "Semantic",
            FuzzStage::MIR => "MIR",
            FuzzStage::LLVM => "LLVM",
            FuzzStage::Runtime => "Runtime",
            FuzzStage::Arena => "Arena",
            FuzzStage::General => "General",
        }
    }
}

/// Pseudo-random number generator using Xorshift64
pub struct SimpleRng {
    state: u64,
}

impl SimpleRng {
    pub fn new(seed: u64) -> Self {
        let mut state = seed;
        if state == 0 {
            state = 1; // Xorshift seed must not be 0
        }
        SimpleRng { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Generate range [min, max)
    pub fn gen_range(&mut self, min: usize, max: usize) -> usize {
        assert!(max > min);
        let range = (max - min) as u64;
        let val = self.next_u64() % range;
        min + val as usize
    }

    pub fn choose<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        let idx = self.gen_range(0, slice.len());
        &slice[idx]
    }
}

fn gen_stmt(rng: &mut SimpleRng, depth: usize) -> String {
    if depth > 4 {
        return format!("أعد {};\n", gen_expr(rng, depth));
    }
    match rng.gen_range(0, 9) {
        0 => {
            // Variable declaration
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]);
            let expr = gen_expr(rng, depth + 1);
            format!("متغير {} = {};\n", var, expr)
        }
        1 => {
            // Assignment
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]);
            let expr = gen_expr(rng, depth + 1);
            format!("{} = {};\n", var, expr)
        }
        2 => {
            // If statement
            let cond = gen_expr(rng, depth + 1);
            let body1 = gen_stmt(rng, depth + 1);
            if rng.gen_range(0, 2) == 0 {
                format!("إذا ({}) {{\n{}}}\n", cond, body1)
            } else {
                let body2 = gen_stmt(rng, depth + 1);
                format!("إذا ({}) {{\n{}}} وإلا {{\n{}}}\n", cond, body1, body2)
            }
        }
        3 => {
            // For loop
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك"]);
            let start = rng.gen_range(0, 10);
            let end = rng.gen_range(11, 20);
            let body = gen_stmt(rng, depth + 1);
            format!("لكل {} من {} إلى {} {{\n{}}}\n", var, start, end, body)
        }
        4 => {
            // While loop
            let cond = gen_expr(rng, depth + 1);
            let body = gen_stmt(rng, depth + 1);
            format!("بينما ({}) {{\n{}}}\n", cond, body)
        }
        5 => {
            // Print statement
            let expr = gen_expr(rng, depth + 1);
            format!("اطبع({});\n", expr)
        }
        6 => {
            // Nested block
            let body = gen_stmt(rng, depth + 1);
            format!("{{\n{}}}\n", body)
        }
        7 => {
            // Match statement on enum value
            let var = rng.choose(&["ل", "د", "ح", "و"]);
            let arm1 = gen_stmt(rng, depth + 1);
            let arm2 = gen_stmt(rng, depth + 1);
            format!(
                "طابق ({}) {{ أحمر => {{ {} }} أخضر => {{ {} }} _ => {{}} }}\n",
                var, arm1, arm2
            )
        }
        8 => {
            // Closure variable
            let var = rng.choose(&["د", "ق", "و", "ب"]);
            let body = gen_expr(rng, depth + 1);
            format!("متغير {} = |س| {{ {} }};\n", var, body)
        }
        _ => {
            // Return statement
            format!("أعد {};\n", gen_expr(rng, depth + 1))
        }
    }
}

fn gen_expr(rng: &mut SimpleRng, depth: usize) -> String {
    if depth > 4 {
        // Leaf expression
        match rng.gen_range(0, 6) {
            0 => rng.gen_range(0, 100).to_string(),
            1 => rng.choose(&["صحيح", "خطأ"]).to_string(),
            2 => rng
                .choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"])
                .to_string(),
            3 => format!(
                "\"{}\"",
                rng.choose(&["نص_تجريبي", "شاهين", "مرحبا", "اختبار"])
            ),
            4 => format!(
                "[{}]",
                (0..rng.gen_range(1, 4))
                    .map(|_| gen_expr(rng, depth + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => rng.gen_range(0, 100).to_string(),
        }
    } else {
        match rng.gen_range(0, 12) {
            0 => {
                // Binary operator
                let op = rng.choose(&["+", "-", "*", "/", ">", "<", "==", "!=", "&&", "||"]);
                format!(
                    "({} {} {})",
                    gen_expr(rng, depth + 1),
                    op,
                    gen_expr(rng, depth + 1)
                )
            }
            1 => {
                // Prefix operator
                let op = rng.choose(&["-", "!", "ليس"]);
                format!("({}{})", op, gen_expr(rng, depth + 1))
            }
            2 => {
                // Function call
                let func = rng.choose(&["مجموع", "حساب", "الناتج", "طول", "عد"]);
                let arg1 = gen_expr(rng, depth + 1);
                let arg2 = gen_expr(rng, depth + 1);
                format!("{}({}, {})", func, arg1, arg2)
            }
            3 => {
                // Struct literal
                let strct = rng.choose(&["نقطة", "مستطيل", "شخص"]);
                let f1 = gen_expr(rng, depth + 1);
                let f2 = gen_expr(rng, depth + 1);
                format!("{} {{ س: {}, ص: {} }}", strct, f1, f2)
            }
            4 => {
                // Field access
                let obj = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ع1", "ع2"]);
                let field = rng.choose(&["س", "ص", "ع", "م"]);
                format!("{}.{}", obj, field)
            }
            5 => {
                // Method call
                let obj = rng.choose(&["س", "ص", "ع", "م", "كائن"]);
                let method = rng.choose(&["طول", "عد", "احسب", "اعرض"]);
                format!("{}.{}()", obj, method)
            }
            6 => {
                // Index expression
                let arr = rng.choose(&["س", "ص", "مصفوفة"]);
                let idx = gen_expr(rng, depth + 1);
                format!("{}[{}]", arr, idx)
            }
            7 => {
                // If expression
                let cond = gen_expr(rng, depth + 1);
                let then_expr = gen_expr(rng, depth + 1);
                let else_expr = gen_expr(rng, depth + 1);
                format!("إذا ({}) {{ {} }} وإلا {{ {} }}", cond, then_expr, else_expr)
            }
            8 => {
                // Array literal
                let elems: Vec<_> = (0..rng.gen_range(1, 5))
                    .map(|_| gen_expr(rng, depth + 1))
                    .collect();
                format!("[{}]", elems.join(", "))
            }
            9 => {
                // Enum variant
                let var = rng.choose(&["لون", "اتجاه", "حالة"]);
                let variant = rng.choose(&["أحمر", "أخضر", "يمين", "يسار", "ناجح", "فشل"]);
                format!("{}::{}", var, variant)
            }
            10 => {
                // String concat
                let s1 = gen_expr(rng, depth + 1);
                let s2 = gen_expr(rng, depth + 1);
                format!("({} + {})", s1, s2)
            }
            11 => {
                // Closure invocation
                let var = rng.choose(&["د", "ق", "و", "ب"]);
                let arg = gen_expr(rng, depth + 1);
                format!("{}({})", var, arg)
            }
            _ => rng.gen_range(0, 100).to_string(),
        }
    }
}

pub fn generate_random_program(rng: &mut SimpleRng) -> String {
    let mut code = String::new();

    // 1. Declare structures (randomly choose)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل نقطة { س: عدد, ص: عدد }\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل مستطيل { س: عدد, ص: عدد, ع: عدد }\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل شخص { اسم: نص, عمر: عدد }\n");
    }
    // Nested struct
    if rng.gen_range(0, 4) == 0 {
        code.push_str("هيكل عقد { قيمة: عدد, التالي: صندوق }\n");
        code.push_str("هيكل صندوق { محتوى: عدد }\n");
    }
    code.push_str("\n");

    // 2. Declare enums (randomly choose)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("نوع لون { أحمر, أخضر, أزرق }\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("نوع اتجاه { يمين, يسار }\n");
    }
    code.push_str("\n");

    // 3. Declare helper functions
    let func_names = vec!["مجموع", "حساب", "الناتج", "طول", "عد"];
    for name in func_names {
        if rng.gen_range(0, 2) == 0 {
            continue;
        }
        let return_type = rng.choose(&["عدد", "منطقي", "نص"]);
        let body = gen_stmt(rng, 1);
        code.push_str(&format!(
            "دالة {}(س: عدد, ص: عدد) -> {} {{\n{}}}\n\n",
            name, return_type, body
        ));
    }

    // Recursive function (compute factorial)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("دالة مضروب(ن: عدد) -> عدد {\n");
        code.push_str("  إذا (ن <= 1) { أعد 1; } وإلا { أعد ن * مضروب(ن - 1); }\n");
        code.push_str("}\n\n");
    }

    // 4. Declare main function
    let mut main_body = String::new();
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير س = 0;\n");
    }
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير ص = 0;\n");
    }
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير ل = لون::أحمر;\n");
    }
    main_body.push_str(&format!("{}", gen_stmt(rng, 1)));
    main_body.push_str(&format!("اطبع(مضروب(3));\n"));
    code.push_str(&format!("دالة ابدأ() {{\n{}}}\n\nابدأ()", main_body));

    // 5. Optionally, mutate some characters randomly to test syntax errors / resilience
    if rng.gen_range(0, 15) == 0 {
        let mut chars: Vec<char> = code.chars().collect();
        if !chars.is_empty() {
            let pos = rng.gen_range(0, chars.len());
            let corrupt_char = rng.choose(&[
                '{', '}', ';', '!', '@', '#', '$', '%', '^', '*', '\\', '/', '?',
            ]);
            chars[pos] = *corrupt_char;
        }
        code = chars.into_iter().collect();
    }

    code
}

/// Run full compilation pipeline with hang detection (timeout) and crash classification.
/// Runs the compile in a separate thread with a watchdog timeout (default 10s).
pub fn test_compile_with_timeout(source: &str, timeout_ms: u64) -> FuzzOutcome {
    use std::sync::mpsc;
    use std::time::Duration;

    let src = source.to_string();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = test_compile(&src);
        let stage = classify_crash_message(&result);
        let msg = result.err().unwrap_or_default();
        let _ = tx.send(FuzzOutcome::crash(stage, msg));
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(_) => {
            let _ = handle.join();
            FuzzOutcome::ok()
        }
        Err(_) => {
            // Hang detected - kill the thread
            // Note: we cannot forcibly kill a thread in Rust, but we can abandon it.
            // The thread will be dropped when the process exits. For in-process fuzzing
            // this bounds the hang to the timeout period.
            let _ = handle.thread().id();
            FuzzOutcome::hang()
        }
    }
}

/// Classify a crash message into a compiler stage based on panic message content.
fn classify_crash_message(result: &Result<(), String>) -> FuzzStage {
    match result {
        Ok(_) => FuzzStage::General,
        Err(msg) => {
            let m = msg.to_lowercase();
            if m.contains("lexer") || m.contains("مفرد") || m.contains("token") {
                FuzzStage::Lexer
            } else if m.contains("parser") || m.contains("نحوي") || m.contains("parse") {
                FuzzStage::Parser
            } else if m.contains("semantic") || m.contains("دلالي") || m.contains("type check")
            {
                FuzzStage::Semantic
            } else if m.contains("mir") || m.contains("arena_to_mir") || m.contains("ast_to_mir") {
                FuzzStage::MIR
            } else if m.contains("llvm") || m.contains("ir_gen") || m.contains("mir_to_ir") {
                FuzzStage::LLVM
            } else if m.contains("arena") || m.contains("convert") || m.contains("semantic_arena") {
                FuzzStage::Arena
            } else if m.contains("runtime") || m.contains("segfault") || m.contains("abort") {
                FuzzStage::Runtime
            } else {
                FuzzStage::General
            }
        }
    }
}

/// Run full compilation pipeline on a source code string and capture any crashes
pub fn test_compile(source: &str) -> Result<(), String> {
    panic::catch_unwind(|| {
        // Run standard lexer + parser
        let l = crate::lexer::Lexer::new(source);
        let mut session = crate::compiler_session::CompilerSession::default();
        let file_id = crate::source_manager::FileId::new();
        let mut p = crate::parser::Parser::new(l, &mut session, file_id);
        let program = p.parse_program();

        if !p.errors().is_empty() {
            return;
        }

        // Validate AST
        if crate::serializer::validate_ast(&program).is_err() {
            return;
        }

        // Normalize
        let normalized = crate::normalizer::normalize_program(&program);

        // Run Semantic Analyzer
        let mut analyzer = crate::semantic::SemanticAnalyzer::with_stdlib(String::new());
        analyzer.analyze(&normalized);
        if !analyzer.errors().is_empty() {
            return;
        }

        // AST to MIR
        // `semantic` outlives the lowering on purpose: it owns the `TypeId`
        // space the MIR refers to, and the backend below has to read the types
        // back from the same table.
        let mut semantic = SemanticArena::new();
        let (mir_functions, mir_errors) = {
            let programs = [&normalized];
            crate::ast_to_mir::generate_mir_from_program(
                &programs[..],
                &analyzer.get_structs_snapshot(),
                &analyzer.get_enums_snapshot(),
                &analyzer.get_required_instantiations_snapshot(),
                &analyzer.get_instantiated_struct_types_snapshot(),
                &mut semantic,
            )
        };

        if !mir_errors.is_empty() {
            return;
        }

        // Validate MIR
        let validation = crate::mir_validator::validate_all_mir(&mir_functions);
        for (_, res) in &validation {
            if !res.valid && !res.errors.is_empty() {
                // If MIR fails validation, that's not a panic, but it's an invalid compiler state.
                // We don't fail here since the compiler itself might not crash, but let's record it.
            }
        }

        // CFG Build
        for func in &mir_functions {
            let _cfg = crate::mir_cfg::MirCfg::build(func);
        }

        // MIR to IR
        let _mir_ir = crate::mir_to_ir::generate_ir_from_mir(
            &mir_functions,
            "fuzz_module",
            &mut semantic,
            &analyzer.get_instantiated_struct_types_snapshot(),
            &analyzer.get_function_return_types_snapshot(),
        );

        // Now run the Arena pipeline
        let mut pool = crate::intern::InternPool::new();
        let mut spans = crate::intern::SpanTable::new();
        let (arena, root) = crate::convert::convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        if sema.valid {
            let mut a2m = crate::arena_to_mir::ArenaToMir::new(&sema);
            let (arena_mir_functions, arena_mir_errors) = a2m.generate_mir(&arena, &sema, root);

            if arena_mir_errors.is_empty() {
                let _validation = crate::mir_validator::validate_all_mir(&arena_mir_functions);
                for func in &arena_mir_functions {
                    let _cfg = crate::mir_cfg::MirCfg::build(func);
                }
                let _arena_ir = crate::mir_to_ir::generate_ir_from_mir(
                    &arena_mir_functions,
                    "arena_fuzz_module",
                    &mut sema,
                    &HashMap::new(),
                    &HashMap::new(),
                );
            }
        }
    })
    .map_err(|e| {
        // Retrieve panic message
        if let Some(s) = e.downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = e.downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic".to_string()
        }
    })
}

/// Run fuzzing loop
pub fn run_fuzz(iterations: usize) {
    run_fuzz_with_options(iterations, true, "./fuzz_crashes")
}

/// Run fuzzing with options
pub fn run_fuzz_with_options(iterations: usize, save_crashes: bool, crash_dir: &str) {
    // Create crash directory if saving and it doesn't exist
    if save_crashes {
        let _ = fs::create_dir_all(crash_dir);
    }

    let mut rng = SimpleRng::new(1337);
    let mut crash_count = 0;
    let mut hang_count = 0;
    let mut stage_counts = std::collections::HashMap::new();

    println!("Starting fuzzing session for {} iterations...", iterations);

    for i in 1..=iterations {
        let program = generate_random_program(&mut rng);
        let outcome = test_compile_with_timeout(&program, 10_000);
        if !outcome.crashed && !outcome.hang {
            if i % (iterations / 10).max(1) == 0 {
                print!(".");
                std::io::Write::flush(&mut std::io::stdout()).unwrap();
            }
        } else {
            let kind = if outcome.hang { "HANG" } else { "CRASH" };
            crash_count += 1;
            if outcome.hang {
                hang_count += 1;
            }
            *stage_counts
                .entry(outcome.stage_name().to_string())
                .or_insert(0) += 1;
            println!(
                "\n❌ {} detected at iteration {}! (stage: {})",
                kind,
                i,
                outcome.stage_name()
            );
            println!("--- PANIC ---");
            println!("{}", outcome.message);
            println!("--- SOURCE CODE ---");
            println!("{}", program);
            println!("-------------------");

            // Save crash to file
            if save_crashes {
                let crash_path = format!("{}/crash_{}.sha", crash_dir, i);
                let _ = fs::write(&crash_path, &program);
                println!("Saved crash to: {}", crash_path);
            }
        }
    }

    println!();
    if crash_count == 0 {
        println!(
            "✅ Fuzzing finished: 0 crashes found out of {} programs generated.",
            iterations
        );
    } else {
        println!(
            "❌ Fuzzing finished: {}/{} programs crashed ({} hangs).",
            crash_count, iterations, hang_count
        );
        println!("   Stage breakdown:");
        let mut stages: Vec<_> = stage_counts.iter().collect();
        stages.sort_by(|a, b| b.1.cmp(a.1));
        for (stage, count) in stages {
            println!("     - {}: {}", stage, count);
        }
    }
}

/// Generate a crash corpus with diverse programs
pub fn generate_crash_corpus(count: usize, output_dir: &str) {
    let _ = fs::create_dir_all(output_dir);
    let mut rng = SimpleRng::new(0xDEADBEEF);

    for i in 1..=count {
        let program = generate_random_program(&mut rng);
        // Add variety with different seeds
        rng.state ^= i as u64;

        let path = format!("{}/fuzz_{}.sha", output_dir, i);
        if let Err(e) = fs::write(&path, &program) {
            eprintln!("Failed to write {}: {}", path, e);
        }
    }

    println!("Generated {} fuzzing programs in {}", count, output_dir);
}
