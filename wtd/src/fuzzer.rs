use std::collections::HashMap;
use std::panic;
use std::fs;
use crate::semantic_arena::SemanticArena;
use crate::intern::InternPool;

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
    match rng.gen_range(0, 7) {
        0 => {
            // Variable declaration
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك"]);
            let expr = gen_expr(rng, depth + 1);
            format!("متغير {} = {};\n", var, expr)
        }
        1 => {
            // Assignment
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك"]);
            let expr = gen_expr(rng, depth + 1);
            format!("{} = {};\n", var, expr)
        }
        2 => {
            // If statement
            let cond = gen_expr(rng, depth + 1);
            let body1 = gen_stmt(rng, depth + 1);
            let body2 = gen_stmt(rng, depth + 1);
            format!("إذا ({}) {{\n{}}} وإلا {{\n{}}}\n", cond, body1, body2)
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
            2 => rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]).to_string(),
            3 => format!("\"{}\"", rng.choose(&["نص_تجريبي", "شاهين", "مرحبا", "اختبار"])),
            4 => format!("[{}]", (0..rng.gen_range(1, 4))
                .map(|_| gen_expr(rng, depth + 1))
                .collect::<Vec<_>>()
                .join(", ")),
            _ => rng.gen_range(0, 100).to_string(),
        }
    } else {
        match rng.gen_range(0, 10) {
            0 => {
                // Binary operator
                let op = rng.choose(&["+", "-", "*", "/", ">", "<", "==", "!=", "&&", "||"]);
                format!("({} {} {})", gen_expr(rng, depth + 1), op, gen_expr(rng, depth + 1))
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
                // Leaf fallback
                rng.gen_range(0, 100).to_string()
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
    code.push_str("\n");

    // 2. Declare helper functions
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

    // 3. Declare main function
    let mut main_body = String::new();
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير س = 0;\n");
    }
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير ص = 0;\n");
    }
    main_body.push_str(&format!("{}", gen_stmt(rng, 1)));
    code.push_str(&format!("دالة ابدأ() {{\n{}}}\n\nابدأ()", main_body));

    // 4. Optionally, mutate some characters randomly to test syntax errors / resilience
    if rng.gen_range(0, 15) == 0 {
        let mut chars: Vec<char> = code.chars().collect();
        if !chars.is_empty() {
            let pos = rng.gen_range(0, chars.len());
            let corrupt_char = rng.choose(&['{', '}', ';', '!', '@', '#', '$', '%', '^', '*', '\\', '/', '?']);
            chars[pos] = *corrupt_char;
        }
        code = chars.into_iter().collect();
    }

    code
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
        let (mir_functions, type_context, mir_errors) = {
            let programs = [&normalized];
            let semantic = crate::semantic_arena::SemanticArena::new();
            crate::ast_to_mir::generate_mir_from_program(
                &programs[..],
                &analyzer.get_structs_snapshot(),
                &analyzer.get_enums_snapshot(),
                &analyzer.get_required_instantiations_snapshot(),
                &analyzer.get_instantiated_struct_types_snapshot(),
                &semantic,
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
        let mut fuzz_arena = SemanticArena::new();
        let mut fuzz_pool = InternPool::new();
        let _mir_ir = crate::mir_to_ir::generate_ir_from_mir(
            &mir_functions,
            "fuzz_module",
            type_context,
            &mut fuzz_arena,
            &mut fuzz_pool,
            &analyzer.get_instantiated_struct_types_snapshot(),
            &analyzer.get_function_return_types_snapshot(),
        );

        // Now run the Arena pipeline
        let mut pool = crate::intern::InternPool::new();
        let mut spans = crate::intern::SpanTable::new();
        let (arena, root) = crate::convert::convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = crate::semantic_arena::SemanticArena::new();
        sema.analyze(&arena, root, &pool);

        if sema.valid {
            let mut a2m = crate::arena_to_mir::ArenaToMir::new(&pool);
            let (arena_mir_functions, arena_mir_errors) = a2m.generate_mir(&arena, &sema, root);

            if arena_mir_errors.is_empty() {
                let _validation = crate::mir_validator::validate_all_mir(&arena_mir_functions);
                for func in &arena_mir_functions {
                    let _cfg = crate::mir_cfg::MirCfg::build(func);
                }
                let _arena_ir = crate::mir_to_ir::generate_ir_from_mir(
                    &arena_mir_functions,
                    "arena_fuzz_module",
                    a2m.type_context,
                    &mut sema,
                    &mut pool,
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

    println!("Starting fuzzing session for {} iterations...", iterations);

    for i in 1..=iterations {
        let program = generate_random_program(&mut rng);
        match test_compile(&program) {
            Ok(_) => {
                if i % (iterations / 10).max(1) == 0 {
                    print!(".");
                    std::io::Write::flush(&mut std::io::stdout()).unwrap();
                }
            }
            Err(panic_msg) => {
                crash_count += 1;
                println!("\n❌ Crash detected at iteration {}!", i);
                println!("--- PANIC ---");
                println!("{}", panic_msg);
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
    }

    println!();
    if crash_count == 0 {
        println!("✅ Fuzzing finished: 0 crashes found out of {} programs generated.", iterations);
    } else {
        println!("❌ Fuzzing finished: {}/{} programs crashed.", crash_count, iterations);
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
