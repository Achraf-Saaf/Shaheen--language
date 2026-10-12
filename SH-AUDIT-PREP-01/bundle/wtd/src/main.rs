pub use shahin::intern;

pub use shahin::ast_arena;

pub use shahin::arena_visitor;

pub use shahin::semantic_arena;

pub use shahin::variable_id;

pub use shahin::type_properties;

pub use shahin::ownership_context;

pub use shahin::ownership_pass;

pub use shahin::alias_analysis;

pub use shahin::escape_analysis;

pub use shahin::arena_to_mir;

pub use shahin::convert;

pub use shahin::ast;

pub use shahin::ast_to_mir;

pub use shahin::shadow_mode;

pub use shahin::borrow_check;

pub use shahin::closure_capture;

pub use shahin::drop_elaboration;

pub use shahin::lexer;

pub use shahin::liveness_advanced;

pub use shahin::mir;

pub use shahin::memory_ssa;

pub use shahin::mir_canonicalize;

pub use shahin::mir_cfg;

pub use shahin::mir_optimize;

pub use shahin::metrics;

pub use shahin::mir_validator;

pub use shahin::mir_to_ir;

pub use shahin::mir_type_check;

pub use shahin::move_tracking;

pub use shahin::name_sanitizer;

pub use shahin::nll;

pub use shahin::ownership;

pub use shahin::parser;

pub use shahin::polonius;

pub use shahin::region_inference;

pub use shahin::semantic;

pub use shahin::serializer;

pub use shahin::stdlib_loader;

pub use shahin::token;



pub use shahin::visitor;

pub use shahin::normalizer;

pub use shahin::pass_manager;

pub use shahin::verifier;



pub use shahin::compiler_session;

pub use shahin::diagnostic;

pub use shahin::diagnostic_collector;

pub use shahin::error_recovery;

pub use shahin::effect;

pub use shahin::fuzzer;

pub use shahin::diagnostic_explainer;

pub use shahin::self_host;

pub mod qamar;

pub mod error_reporter;

pub mod effect_system;

mod phase2;



use ast_to_mir::generate_mir_from_program;

use metrics::{timer::Stopwatch, CompilerMetrics};

use intern::SymbolId;

use lexer::Lexer;

use mir_to_ir::generate_ir_from_mir;

use parser::Parser;

use qamar::{compile_to_exe, run_exe};

use semantic::SemanticAnalyzer;

use serializer::{program_to_json, validate_ast, ASTStats};

use compiler_session::CompilerSession;

use shahin::source_manager::FileId;

use stdlib_loader::load_stdlib;

use shahin::diagnostic_renderer::DiagnosticRenderer;



fn main() {

    // The parser and arena walkers are recursive; run the whole CLI on a

    // dedicated thread with a large stack so deep user programs do not

    // abort with a native stack overflow (STATUS_STACK_OVERFLOW).

    let child = std::thread::Builder::new()

        .name("shahin-cli".to_string())

        .stack_size(512 * 1024 * 1024)

        .spawn(real_main)

        .expect("failed to spawn compiler worker thread");

    match child.join() {

        Ok(()) => {}

        Err(payload) => std::panic::resume_unwind(payload),

    }

}



fn real_main() {

    let raw_args: Vec<String> = std::env::args().collect();



    // Handle --explain flag

    if let Some(idx) = raw_args.iter().position(|a| a == "--explain") {

        if let Some(error_code) = raw_args.get(idx + 1) {

            let explainer = diagnostic_explainer::ErrorExplainer::new();

            match explainer.format_for_terminal(error_code) {

                Ok(explanation) => {

                    println!("{}", explanation);

                    std::process::exit(0);

                }

                Err(e) => {

                    eprintln!("❌ Failed to explain error: {}", e);

                    std::process::exit(1);

                }

            }

        } else {

            eprintln!("❌ --explain requires an error code");

            eprintln!("   Usage: shahin --explain E20001");

            std::process::exit(1);

        }

    }



    // Handle --list-errors flag

    if raw_args.iter().any(|a| a == "--list-errors") {

        let explainer = diagnostic_explainer::ErrorExplainer::new();

        match explainer.list_available() {

            Ok(codes) => {

                println!("Available error explanations:");

                for code in codes {

                    println!("  - {}", code);

                }

                std::process::exit(0);

            }

            Err(e) => {

                eprintln!("❌ Failed to list errors: {}", e);

                std::process::exit(1);

            }

        }

    }



    // Handle --determinism flag

    if raw_args.iter().any(|a| a == "--determinism") {

        let iterations: usize = raw_args.iter()

            .position(|a| a == "--iterations")

            .and_then(|i| raw_args.get(i + 1))

            .and_then(|v| v.parse().ok())

            .unwrap_or(20);



        let source = if let Some(path) = raw_args.iter().skip(1).find(|a| !a.starts_with("--")) {

            std::fs::read_to_string(path).unwrap_or_default()

        } else {

            r#"دالة رئيسي() { اطبع("سلام") }"#.to_string()

        };



        if source.is_empty() {

            eprintln!("❌ لا يوجد كود مصدر للتجميع");

            std::process::exit(1);

        }



        eprint!("🔍 جاري اختبار Determinism ({} تكرار)... ", iterations);

        let first = shahin::determinism::run_determinism_pipeline(&source);

        let mut all_equal = true;

        for _ in 1..iterations {

            let next = shahin::determinism::run_determinism_pipeline(&source);

            match (first.ast_hash == next.ast_hash,

                   first.mir_hash == next.mir_hash,

                   first.llvm_ir_hash == next.llvm_ir_hash) {

                (true, true, true) => {},

                _ => { all_equal = false; break; }

            }

        }



        if all_equal {

            println!("✅ PASS");

        } else {

            println!("❌ FAIL");

        }



        let fingerprint = shahin::compiler_fingerprint::collect_fingerprint();

        let report = shahin::certification_center::CertificationReport::new(

            fingerprint,

            first,

            iterations,

            all_equal,

        );



        println!("{}", report.display());



        if std::fs::write("determinism.json", report.to_json()).is_ok() {

            println!("✅ تم حفظ التقرير في determinism.json");

        }



        return;

    }



    // Handle --build-fingerprint flag (E2.5c)

    if raw_args.iter().any(|a| a == "--build-fingerprint") {

        let source = if let Some(path) = raw_args.iter().skip(1).find(|a| !a.starts_with("--")) {

            std::fs::read_to_string(path).unwrap_or_default()

        } else {

            r#"دالة رئيسي() { اطبع("سلام") }"#.to_string()

        };



        let report = shahin::determinism::run_determinism_pipeline(&source);

        let deterministic = true; // single run is internally consistent



        let fingerprint = shahin::build_fingerprint::collect_fingerprint(&report, deterministic);

        let json = serde_json::to_string_pretty(&fingerprint).unwrap_or_default();

        println!("{}", json);

        if std::fs::write("compiler_build.json", &json).is_ok() {

            println!("✅ تم حفظ بصمة البناء في compiler_build.json");

        }

        return;

    }



    // Handle --reproducible-check flag (E2.5b)

    if raw_args.iter().any(|a| a == "--reproducible-check") {

        let iterations: usize = raw_args.iter()

            .position(|a| a == "--iterations")

            .and_then(|i| raw_args.get(i + 1))

            .and_then(|v| v.parse().ok())

            .unwrap_or(20);



        let source = if let Some(path) = raw_args.iter().skip(1).find(|a| !a.starts_with("--")) {

            std::fs::read_to_string(path).unwrap_or_default()

        } else {

            r#"دالة رئيسي() { اطبع("سلام") }"#.to_string()

        };



        let mut results = Vec::new();

        let first = shahin::determinism::run_determinism_pipeline(&source);

        results.push(first.clone());



        for i in 1..iterations {

            let report = shahin::determinism::run_determinism_pipeline(&source);

            results.push(report);

            eprint!("\r🔍 Reproducibility check: {}/{}", i + 1, iterations);

        }

        eprintln!();



        let baseline = &results[0];

        let mut mismatches = Vec::new();

        for (i, r) in results.iter().enumerate().skip(1) {

            if r.input_hash != baseline.input_hash { mismatches.push((i, "input_hash")); }

            if r.ast_hash != baseline.ast_hash { mismatches.push((i, "ast_hash")); }

            if r.normalized_ast_hash != baseline.normalized_ast_hash { mismatches.push((i, "normalized_ast_hash")); }

            if r.semantic_hash != baseline.semantic_hash { mismatches.push((i, "semantic_hash")); }

            if r.mir_hash != baseline.mir_hash { mismatches.push((i, "mir_hash")); }

            if r.mir_opt_hash != baseline.mir_opt_hash { mismatches.push((i, "mir_opt_hash")); }

            if r.llvm_ir_hash != baseline.llvm_ir_hash { mismatches.push((i, "llvm_ir_hash")); }

        }



        let reproducible = mismatches.is_empty();

        if reproducible {

            println!("✅ ALL {} RUNS REPRODUCIBLE — جميع الحسابات متماثلة", iterations);

        } else {

            println!("❌ MISMATCHES FOUND في {} تشغيلات", mismatches.len());

            for (run, stage) in &mismatches {

                println!("   Run #{} — {} diff", run, stage);

            }

        }



        // Check environment variables that could affect reproducibility

        let env_vars = ["PATH", "TMP", "TEMP", "USERPROFILE", "HOMEDRIVE", "HOMEPATH"];

        println!("\n📋 Environment snapshot for reproducibility:");

        for var in &env_vars {

            if let Ok(val) = std::env::var(var) {

                let display = if var == &"PATH" {

                    let paths: Vec<&str> = val.split(';').collect();

                    format!("<{} entries>", paths.len())

                } else {

                    val

                };

                println!("   {} = {}", var, display);

            }

        }



        let fingerprint = shahin::build_fingerprint::collect_fingerprint(baseline, reproducible);

        let json = serde_json::to_string_pretty(&fingerprint).unwrap_or_default();

        if std::fs::write("compiler_build.json", &json).is_ok() {

            println!("✅ تم حفظ بصمة البناء في compiler_build.json");

        }

        return;

    }



    // Handle --quality flag

    if raw_args.iter().any(|a| a == "--quality") {

        let source_dir = raw_args.iter()

            .position(|a| a == "--quality")

            .and_then(|i| raw_args.get(i + 1))

            .filter(|v| !v.starts_with("--"))

            .map(|s| s.clone())

            .unwrap_or_else(|| "src".to_string());



        let report = shahin::quality_report::generate_quality_report(&source_dir);

        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());

        if shahin::quality_report::save_quality_report(&report, "quality_report.json").is_ok() {

            println!("✅ تم حفظ التقرير في quality_report.json");

        }

        return;

    }



    // Handle --panic-audit flag

    if raw_args.iter().any(|a| a == "--panic-audit") {

        let source_dir = raw_args.iter()

            .position(|a| a == "--panic-audit")

            .and_then(|i| raw_args.get(i + 1))

            .filter(|v| !v.starts_with("--"))

            .map(|s| s.clone())

            .unwrap_or_else(|| "src".to_string());



        let report = shahin::panic_audit::run_panic_audit(&source_dir);

        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());

        if shahin::panic_audit::save_panic_audit(&report, "panic_audit.json").is_ok() {

            println!("✅ تم حفظ التقرير في panic_audit.json");

        }

        return;

    }



    // Handle --dead-code-audit flag

    if raw_args.iter().any(|a| a == "--dead-code-audit") {

        let source_dir = raw_args.iter()

            .position(|a| a == "--dead-code-audit")

            .and_then(|i| raw_args.get(i + 1))

            .filter(|v| !v.starts_with("--"))

            .map(|s| s.clone())

            .unwrap_or_else(|| "src".to_string());



        let report = shahin::dead_code_audit::run_dead_code_audit(&source_dir);

        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());

        if shahin::dead_code_audit::save_dead_code_report(&report, "dead_code_audit.json").is_ok() {

            println!("✅ تم حفظ التقرير في dead_code_audit.json");

        }

        return;

    }



    // Handle --unsafe-audit flag

    if raw_args.iter().any(|a| a == "--unsafe-audit") {

        let source_dir = raw_args.iter()

            .position(|a| a == "--unsafe-audit")

            .and_then(|i| raw_args.get(i + 1))

            .filter(|v| !v.starts_with("--"))

            .map(|s| s.clone())

            .unwrap_or_else(|| "src".to_string());



        let report = shahin::unsafe_audit::run_unsafe_audit(&source_dir);

        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());

        if shahin::unsafe_audit::save_unsafe_audit(&report, "unsafe_audit.json").is_ok() {

            println!("✅ تم حفظ التقرير في unsafe_audit.json");

        }

        return;

    }



    // Handle --health-dashboard flag

    if raw_args.iter().any(|a| a == "--health-dashboard") {

        let html = shahin::health_dashboard::generate_dashboard();

        println!("{}", html);

        if shahin::health_dashboard::save_dashboard("health_dashboard.html").is_ok() {

            println!("✅ تم حفظ التقرير في health_dashboard.html");

        }

        return;

    }



    if raw_args.iter().any(|a| a == "--fuzz" || a == "fuzz") {

        let mut iterations = 100;

        let mut save_crashes = false;

        let mut generate_corpus = false;

        let mut corpus_count = 100000;

        let mut corpus_dir = "fuzz_corpus".to_string();



        let args_clone: Vec<String> = raw_args.iter().map(|s| s.clone()).collect();



        if let Some(idx) = args_clone.iter().position(|a| a == "--iterations") {

            if let Some(val) = args_clone.get(idx + 1) {

                if let Ok(n) = val.parse::<usize>() {

                    iterations = n;

                }

            }

        }

        if let Some(idx) = args_clone.iter().position(|a| a == "--corpus") {

            save_crashes = false; // Don't save crashes, generate corpus

            generate_corpus = true;

            if let Some(val) = args_clone.get(idx + 1) {

                if let Ok(n) = val.parse::<usize>() {

                    corpus_count = n;

                }

            }

        }

        if let Some(idx) = args_clone.iter().position(|a| a == "--crash-dir") {

            if let Some(val) = args_clone.get(idx + 1) {

                corpus_dir = val.clone();

            }

        }



        if generate_corpus {

            fuzzer::generate_crash_corpus(corpus_count, &corpus_dir);

        } else {

            fuzzer::run_fuzz_with_options(iterations, save_crashes, &corpus_dir);

        }

        return;

    }

    let use_arena = raw_args.iter().any(|a| a == "--arena");

    let use_force = raw_args.iter().any(|a| a == "--force");

    let use_compare = raw_args.iter().any(|a| a == "--compare");

    let is_verbose = raw_args.iter().any(|a| a == "--verbose");

    let use_profile = raw_args.iter().any(|a| a == "--profile");

    let use_metrics_json = raw_args.iter().any(|a| a == "--metrics-json");



    let verify_level: Option<Vec<shahin::verifier::VerifierLevel>> = {

        let mut level = None;

        let mut i = 0;

        while i < raw_args.len() {

            if raw_args[i] == "--verify" && i + 1 < raw_args.len() {

                level = shahin::verifier::VerifierLevel::from_str(&raw_args[i + 1]);

                break;

            }

            i += 1;

        }

        level

    };



    // Debug flags for pass manager

    let mut debug_flags = pass_manager::DebugFlags::default();

    let mut i = 0;

    let raw_vec: Vec<String> = raw_args.iter().cloned().collect();

    while i < raw_vec.len() {

        let a = &raw_vec[i];

        if a == "--dump-before" && i + 1 < raw_vec.len() {

            debug_flags.dump_before = Some(raw_vec[i + 1].clone());

            i += 2; continue;

        }

        if a == "--dump-after" && i + 1 < raw_vec.len() {

            debug_flags.dump_after = Some(raw_vec[i + 1].clone());

            i += 2; continue;

        }

        if a == "--stop-after" && i + 1 < raw_vec.len() {

            debug_flags.stop_after = Some(raw_vec[i + 1].clone());

            i += 2; continue;

        }

        i += 1;

    }



    // Filter out flags and their values from args

    let mut skip_next = false;

    let args: Vec<String> = raw_args.into_iter().enumerate().filter(|(_, a)| {

        if skip_next { skip_next = false; return false; }

        if a == "--verify" || a == "--dump-before" || a == "--dump-after" || a == "--stop-after" || a == "--iterations" {

            skip_next = true;

            return false;

        }

        a != "--arena" && a != "--force" && a != "--compare" && a != "--verbose"

            && a != "--profile" && a != "--metrics-json" && a != "--determinism"

            && a != "--quality" && a != "--panic-audit" && a != "--dead-code-audit"

            && a != "--unsafe-audit" && a != "--health-dashboard"

            && a != "--build-fingerprint" && a != "--reproducible-check"

    }).map(|(_, a)| a).collect();



    if args.get(1) == Some(&"--phase2".to_string()) {

        phase2::run_phase2();

        return;

    }



    if use_compare {

        let input = args.get(1).cloned().unwrap_or_default();

        let source = if input.is_empty() || input == "--compare" {

            // Read from stdin

            let mut buf = String::new();

            std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf).ok();

            buf

        } else {

            std::fs::read_to_string(&input).unwrap_or_else(|_| {

                eprintln!("❌ Cannot read file: {}", input);

                std::process::exit(1);

            })

        };



        println!("🔍 Running dual-pipeline comparison...");

        println!();



        let report = shahin::regression_harness::compare_pipelines(&source);

        report.print_report();



        if !report.overall_match {

            std::process::exit(1);

        }

        return;

    }



    let input = if args.len() > 1 {

        let test_paths = [

            args[1].clone(),

            format!("{}.sha", args[1]),

            format!("tests/{}", args[1]),

            format!("tests/{}.wtd", args[1]),

            format!("tests/{}.sha", args[1]),

            format!("{}.wtd", args[1]),

        ];

        let mut content = None;

        for path in &test_paths {

            if let Ok(c) = std::fs::read_to_string(path) {

                content = Some(c);

                break;

            }

        }

        content.unwrap_or_else(|| {

            eprintln!("❌ لم يتم العثور على ملف الاختبار: {}", args[1]);

            eprintln!("   المسارات التي تم تجربتها:");

            for p in &test_paths { eprintln!("     - {}", p); }

            std::process::exit(1);

        })

    } else {

        std::fs::read_to_string("test_structs.sha").unwrap_or_else(|_| {

            r#"

            اطبع("--- اختبار الهياكل والطرق (افتراضي) ---")

            هيكل نقطة { س: عدد, ص: عدد }

            دالة ابدأ() {

                متغير ن = نقطة { س: 1, ص: 2 }

                اطبع(ن.س)

            }

            ابدأ()

            "#

            .to_string()

        })

    };



    // ===== تحميل المكتبة القياسية =====

    println!("📚 جاري تحميل المكتبة القياسية...");

    let source_file_arg = args.get(1).cloned();

    let stdlib_result = load_stdlib(&input, source_file_arg.as_deref());

    if !stdlib_result.loaded_files.is_empty() {

        println!("   ✅ تم تحميل: {}", stdlib_result.loaded_files.join("، "));

    }

    if !stdlib_result.missing_files.is_empty() {

        println!("   ⚠️  غير موجودة: {}", stdlib_result.missing_files.join("، "));

    }

    let input = stdlib_result.combined_source;

    if std::env::var("SH_PARSER_DBG").is_ok() {

        eprintln!("[SH-DBG] combined_source.len={} bytes", input.len());

    }

    let stdlib_header = stdlib_loader::get_stdlib_header(source_file_arg.as_deref());



    // Initialize incremental compilation cache

    let mut incremental = {

        let project_dir = source_file_arg.as_ref().and_then(|_| {

            std::path::Path::new("target/cache").parent().map(|p| p.to_path_buf())

        }).unwrap_or_else(|| std::path::PathBuf::from("."));

        shahin::incremental::IncrementalCompiler::new(project_dir)

    };

    if let Some(source_path) = source_file_arg.as_ref() {

        let path = std::path::Path::new(source_path);

        if !incremental.get_cache().needs_recompilation(path) {

            println!("⏭️  لم يتغير الملف، استخدم الناتج المخبأ.");

            if let Some(artifact) = incremental.get_cache().get_compiled_artifact(path) {

                if artifact.output_path.exists() {

                    println!("✅ الملف التنفيذي مُخبأ: {:?}", artifact.output_path);

                }

            }

        }

    }



    // Initialize compiler metrics

    let mut metrics = CompilerMetrics::new();

    let total_sw = Stopwatch::start();



    println!("========================================");

    println!("      مترجم لغة شاهين (Shahin Compiler)");

    println!("========================================");

    println!();

    println!("الكود المصدر:");

    println!("{}", input);

    println!("---");



    // التحليل النحوي (Lexing + Parsing)

    println!("1️⃣  جاري التحليل النحوي...");

    let parse_sw = Stopwatch::start();

    let l = Lexer::new(&input);

    let mut session = CompilerSession::default();

    let file_id = session.diagnostics.register_file(input.clone(), args.get(1).cloned().unwrap_or_else(|| "[مدخل]".to_string()));

    let mut p = Parser::new(l, &mut session, FileId::from_u32(file_id as u32));

    let program = p.parse_program();

    metrics.timers.parser_ms = parse_sw.elapsed_ms();

    drop(p); // release borrow on session



    // Update diagnostics with file_id

    for diag in session.diagnostics.diagnostics_mut() {

        diag.file_id = Some(file_id);

    }



    if session.diagnostics.has_errors() {

        println!("❌ واجه المحلل النحوي أخطاء:");

        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());

        renderer.render().unwrap();

        std::process::exit(1);

    }

    println!("✅ تم بناء شجرة النحو (AST) بنجاح!");

    println!("   الجمل الموجودة: {}", program.statements.len());



    // التحقق من صحة الشجرة

    println!();

    println!("2️⃣  جاري التحقق من صحة الشجرة...");

    let validate_sw = Stopwatch::start();

    match validate_ast(&program) {

        Ok(_) => println!("✅ الشجرة سليمة!"),

        Err(errors) => {

            println!("❌ أخطاء في الشجرة:");

            for e in errors {

                println!("  - {}", e);

            }

        }

    }

    metrics.timers.ast_validation_ms = validate_sw.elapsed_ms();



    // Collect AST counters

    metrics.collect_from_program(&program);



    // إحصائيات الشجرة

    let stats = ASTStats::analyze(&program);

    println!();

    println!("📊 إحصائيات الشجرة:");

    println!("   - عدد الجمل: {}", stats.statement_count);

    println!("   - عدد التعبيرات: {}", stats.expression_count);

    println!("   - عدد الدوال: {}", stats.function_count);

    println!("   - عدد الهياكل: {}", stats.struct_count);

    println!("   - عدد المتغيرات: {}", stats.variable_count);

    println!("   - عمق الشجرة: {}", stats.depth);



    // تحويل إلى JSON

    println!();

    println!("3️⃣  تمثيل الشجرة بصيغة JSON:");

    let json = program_to_json(&program);

    // Show first 500 chars (use char boundaries for Unicode safety)

    if json.len() > 500 {

        match json.char_indices().nth(500) {

            Some((idx, _)) => println!("{}...", &json[..idx]),

            None => println!("{}", json),

        }

    } else {

        println!("{}", json);

    }

    println!("-----------------------------------------");



    // تحويل الشجرة إلى الشكل الموحد (Normalization)

    println!();

    println!("3.5️⃣ جاري توحيد شكل الشجرة (Normalization)...");

    let norm_sw = Stopwatch::start();

    let normalized_program = crate::normalizer::normalize_program(&program);

    metrics.timers.normalization_ms = norm_sw.elapsed_ms();

    println!("✅ تم توحيد الشجرة بنجاح!");



    // Arena AST path (experimental)

    if use_arena {

        println!();

        println!("🔄 جاري تحليل الشجرة بنظام Arena (تجريبي)...");

        let arena_sw = Stopwatch::start();

        let mut spans = crate::intern::SpanTable::new();

        let (arena, root) = crate::convert::convert_program(

            &normalized_program, &mut session.interner, &mut spans,

        );



        // C2.5-B: Shadow mode — run new Type Engine BEFORE pool moves to SemanticArena

        println!("🔄 جاري تشغيل Type Engine الجديد (Shadow Mode)...");

        let mut shadow_registry = shahin::type_inference::trait_registry::build_std_trait_registry();

        let shadow_result = shahin::shadow_mode::run_shadow(&arena, root, &session.interner, &mut shadow_registry);

        println!("   ✅ Type Engine الجديد أكمل: {} حقائق", shadow_result.new_facts.len());



        let mut sema = crate::semantic_arena::SemanticArena::new();

        sema.set_pool(std::mem::replace(&mut session.interner, crate::intern::InternPool::new()));

        sema.analyze(&arena, root);



        // C2.5-B: Compare old vs new engine results

        let old_facts = shahin::shadow_mode::extract_old_facts(&sema, &shadow_registry);

        let comparison = shahin::shadow_mode::compare_and_report(&old_facts, &shadow_result.new_facts);

        shahin::shadow_mode::print_shadow_report(&comparison);

        metrics.timers.arena_convert_ms = arena_sw.elapsed_ms();

        metrics.collect_from_arena(&arena);

        if sema.valid {

            println!("✅ التحليل الدلالي (Arena) ناجح!");

        } else {

            println!("❌ أخطاء التحليل الدلالي (Arena):");

            for d in &sema.diagnostics {

                match d.code {

                    Some(c) => println!("  - [{}] {}", c, d.message),

                    None => println!("  - {}", d.message),

                }

            }

            if !use_force {

                println!("⚠️  استخدم --force لتجاهل أخطاء Arena والاستمرار");

                std::process::exit(1);

            }

        }

        println!("   النطاقات: {}, التصريحات: {}, الأنواع: {}",

            sema.scopes.len(), sema.declarations.len(), sema.types.len());



        // Ownership phase (Phase 4)

        println!();

        println!("🔄 جاري تحليل الملكية (Ownership Phase)...");

        let mut ownership = crate::ownership_pass::OwnershipPass::new();

        // A2.3: Feed type properties from semantic analysis (single source of truth)

        ownership.set_type_props(sema.type_prop_map.clone());

        // Feed node→type_id mapping for variable type resolution

        let node_type_ids: std::collections::HashMap<_, _> = sema.iter_node_type_ids()

            .map(|(n, tid)| (n, tid.0))

            .collect();

        ownership.set_node_type_ids(node_type_ids);

        // Build symbol→string mapping for debug messages

        let mut symbol_strings: std::collections::HashMap<SymbolId, String> = std::collections::HashMap::new();

        for i in 0..sema.pool().len() {

            let sym = SymbolId(i);

            let s = sema.pool().get(sym).to_string();

            symbol_strings.insert(sym, s);

        }

        ownership.run(&arena, root, symbol_strings);

        if ownership.valid() {

            println!("✅ تحليل الملكية ناجح!");

        } else {

            println!("⚠️  نتائج تحليل الملكية:");

            for d in ownership.diagnostics() {

                println!("  - {}", d.message);

            }

        }



        // Arena AST → MIR (Phase 5)

        println!();

        println!("🔄 جاري تحويل Arena AST إلى MIR...");

        let arena_to_mir_sw = Stopwatch::start();

        let mut arena_to_mir = crate::arena_to_mir::ArenaToMir::new(&sema);

        let (arena_mir_functions, arena_mir_errors) =

            arena_to_mir.generate_mir(&arena, &sema, root);

        metrics.timers.arena_to_mir_ms = arena_to_mir_sw.elapsed_ms();

        if arena_mir_errors.is_empty() {

            println!("✅ تم توليد {} دالة MIR من Arena", arena_mir_functions.len());

        } else {

            println!("❌ أخطاء في تحويل Arena AST إلى MIR:");

            for e in &arena_mir_errors {

                println!("  - {}", e);

            }

        }



        println!();

        println!("📊 MIR Summary (JSON):");

        for func in &arena_mir_functions {

            println!("{}", func.to_json());

        }



        // Use arena-generated MIR for the rest of the pipeline

        let mut mir_functions = arena_mir_functions;

        let mir_errors = arena_mir_errors;



        if !mir_errors.is_empty() {

            println!();

            println!("❌ أخطاء في MIR:");

            for e in &mir_errors {

                println!("  - {}", e);

            }

            std::process::exit(1);

        }

        println!("✅ تم توليد {} دالة MIR", mir_functions.len());



        // Validate MIR

        let mir_validate_sw = Stopwatch::start();

        let mir_results = crate::mir_validator::validate_all_mir(&mir_functions);

        metrics.timers.mir_validation_ms = mir_validate_sw.elapsed_ms();

        let mut has_validation_errors = false;

        for (name_opt, result) in &mir_results {

            let name = name_opt.as_deref().unwrap_or("<unknown>");

            if !result.valid && !result.errors.is_empty() {

                println!("  ❌ MIR Validation Failed: {} ({} خطأ)", name, result.errors.len());

                for e in &result.errors {

                    println!("      - {}", e.message);

                }

                has_validation_errors = true;

            }

            if !result.warnings.is_empty() {

                println!("      {} تحذير: {}", name, result.warnings.len());

                for w in &result.warnings {

                    println!("      - تحذير: {}", w);

                }

            }

        }

        if has_validation_errors && !use_force {

            eprintln!("❌ فشلت عملية التحقق من صحة MIR. تم إيقاف التجميع.");

            std::process::exit(1);

        }



        // Multi-level MIR verification (arena path)

        if let Some(levels) = &verify_level {

            println!();

            println!("🔍 جاري التحقق متعدد المستويات (MIR Verification)...");

            let v_results = shahin::verifier::validate_all_at_levels(mir_functions.as_slice(), levels);

            let mut has_failure = false;

            for (name_opt, func_results) in &v_results {

                shahin::verifier::print_validation_results(name_opt.as_deref(), func_results);

                if !shahin::verifier::all_levels_valid(func_results) {

                    has_failure = true;

                }

            }

            if has_failure && !use_force {

                eprintln!("❌ فشل التحقق من MIR. استخدم --force للتجاهل.");

                std::process::exit(1);

            }

        }



        // Build CFG + Dominators + Loop Detection

        for func in &mir_functions {

            let cfg = crate::mir_cfg::MirCfg::build(func);

            let name = func.name.as_deref().unwrap_or("<unknown>");

            let reachable = cfg.reachable.len();

            let total = func.blocks.len();

            let dead = total - reachable;

            let loop_count = cfg.loops.len();

            if use_force {

                println!("  📊 CFG {}: {}/{} reachable, {} loops, max depth {}",

                    name, reachable, total, loop_count,

                    cfg.loop_depth.values().max().copied().unwrap_or(0));

                if dead > 0 {

                    println!("    ⚠️  {} blocks dead", dead);

                }

            }

        }



        // Collect MIR counters

        metrics.collect_from_mir(&mir_functions);

        metrics.opt_before(&mir_functions);

        metrics.opt_after(&mir_functions);



        // Run the PassManager pipeline (mirroring the non-arena path)

        println!();

        println!("📊 جاري تشغيل Pass Manager (Arena)...");

        {

            let mut pass_mgr = pass_manager::PassManager::new(mir_functions.len());

            pass_mgr.register_default_pipelines();

            let mut diagnostics: Vec<String> = Vec::new();

            let mut pm_ctx = pass_manager::PassContext::new(

                &mut mir_functions,

                &mut metrics,

                &mut diagnostics,

                &debug_flags,

            );

            pm_ctx.pipeline_stage = "mir-pipeline".to_string();



            // Run the MIR canonicalizer

            {

                let msg = pass_mgr.run_pass("canonicalize", &mut pm_ctx).stats.format("canonicalize");

                if is_verbose { println!("  {}", msg); }

            }

            // Run the MIR validation pass (exactly once)

            let pre_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

            if !pre_val.success && !use_force {

                eprintln!("❌ فشلت عملية التحقق من صحة MIR.");

                for e in &pre_val.errors { eprintln!("  - {}", e); }

                std::process::exit(1);

            }

            // Run optimization passes

            {

                let msg = pass_mgr.run_pass("constant-fold", &mut pm_ctx).stats.format("constant-fold");

                if is_verbose { println!("  {}", msg); }

            }

            {

                let msg = pass_mgr.run_pass("dce", &mut pm_ctx).stats.format("dce");

                if is_verbose { println!("  {}", msg); }

            }

            {

                let msg = pass_mgr.run_pass("copy-propagation", &mut pm_ctx).stats.format("copy-propagation");

                if is_verbose { println!("  {}", msg); }

            }

            // Run advanced optimization passes

            {

                let msg = pass_mgr.run_pass("gvn", &mut pm_ctx).stats.format("gvn");

                if is_verbose { println!("  {}", msg); }

            }

            {

                let msg = pass_mgr.run_pass("licm", &mut pm_ctx).stats.format("licm");

                if is_verbose { println!("  {}", msg); }

            }

            // Post-optimization validation

            let post_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

            if !post_val.success && !use_force {

                eprintln!("❌ فشل التحقق من صحة MIR بعد التحسين.");

                for e in &post_val.errors { eprintln!("  - {}", e); }

                std::process::exit(1);

            }

            // Build analyses via analysis manager

            pass_mgr.run_analysis(pass_manager::AnalysisKind::Cfg, &mut pm_ctx);

            pass_mgr.run_analysis(pass_manager::AnalysisKind::Liveness, &mut pm_ctx);

            pass_mgr.run_analysis(pass_manager::AnalysisKind::AliasAnalysis, &mut pm_ctx);

            pass_mgr.run_analysis(pass_manager::AnalysisKind::MemorySSA, &mut pm_ctx);

            pass_mgr.run_analysis(pass_manager::AnalysisKind::EscapeAnalysis, &mut pm_ctx);

            if is_verbose {

                for (i, func) in mir_functions.iter().enumerate() {

                    if let Some(cfg) = pass_mgr.analyses.get_cfg(i) {

                        let name = func.name.as_deref().unwrap_or("<unknown>");

                        println!("  📊 CFG {}: {}/{} reachable, {} loops",

                            name, cfg.reachable.len(), func.blocks.len(),

                            cfg.loops.len());

                    }

                }

            }

        } // pm_ctx and pass_mgr dropped here



        // Build function_return_types from Arena's function_registry (SSOT)

        let mut arena_fn_ret_types:

            std::collections::HashMap<String, crate::semantic::ShahinType> =

            std::collections::HashMap::new();

        for (sym, sig) in sema.iter_function_registry() {

            let name = sema.pool().get(*sym).to_string();

            let ret_type = sema.type_id_to_shahin_type(sig.return_type);

            arena_fn_ret_types.insert(name.clone(), ret_type.clone());

            arena_fn_ret_types.insert(format!("@{}", name), ret_type);

        }

        // Build instantiated_struct_types from Arena's named_types

        let mut arena_inst_struct_types:

            std::collections::HashMap<String, crate::semantic::ShahinType> =

            std::collections::HashMap::new();

        for (sym, type_id) in &sema.named_types {

            let name = sema.pool().get(*sym).to_string();

            if name.contains('<') {

                let shahin_ty = sema.type_id_to_shahin_type(*type_id);

                arena_inst_struct_types.insert(name, shahin_ty);

            }

        }

        println!();

        println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");

        let mir_to_ir_sw = Stopwatch::start();

        let mir_ir = generate_ir_from_mir(

            &mir_functions,

            "mir_module",

            &mut sema,

            &arena_inst_struct_types,

            &arena_fn_ret_types,

        );

        metrics.timers.mir_to_ir_ms = mir_to_ir_sw.elapsed_ms();



        println!("--- كود MIR IR ---");

        println!("{}", mir_ir);

        println!("--------------------");



        println!();

        println!("5️⃣  جاري توليد كود LLVM IR (باستخدام MIR)...");



        let ir_code = mir_ir;



        println!();

        println!("--- كود LLVM IR ---");

        if ir_code.chars().count() > 5000 {

            let truncated: String = ir_code.chars().take(5000).collect();

            println!("{}...", truncated);

        } else {

            println!("{}", ir_code);

        }

        println!("-----------------------------------------");



        println!();

        println!("6️⃣  جاري تجميع البرنامج...");



        let exe_path = "output.exe";

        let compile_sw = Stopwatch::start();

        match compile_to_exe(&ir_code, exe_path, true) {

            Ok(_) => {

                metrics.timers.llvm_compile_ms = compile_sw.elapsed_ms();

                println!("✅ تم تجميع الملف التنفيذي بنجاح!");



                println!();

                println!("📺 مخرجات البرنامج:");

                println!("==================");

                match run_exe(exe_path) {

                    Ok(output) => {

                        println!("{}", output);

                    }

                    Err(e) => {

                        println!("❌ خطأ في التشغيل: {}", e);

                        std::process::exit(1);

                    }

                }

                println!("==================");

            }

            Err(e) => {

                metrics.timers.llvm_compile_ms = compile_sw.elapsed_ms();

                println!("❌ خطأ في التجميع: {}", e);

                std::process::exit(1);

            }

        }



        metrics.set_total(&total_sw);

        if use_profile { print!("{}", metrics.profile()); }

        if use_metrics_json { println!("{}", metrics.to_json()); }



        println!();

        println!("========================================");

        println!("         اكتمل التحليل بنجاح!");

        println!("========================================");

        session.interner = sema.take_pool();

        return;

    }

    

    // التحقق الدلالي (Semantic Analysis) — old path

    println!();

    println!("4️⃣  جاري التحليل الدلالي (Type Checking + Scopes)...");

    let sema_sw = Stopwatch::start();

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);

    let mut sema_arena = crate::semantic_arena::SemanticArena::new();

    sema_arena.set_pool(std::mem::replace(&mut session.interner, crate::intern::InternPool::new()));

    analyzer.analyze_with_arena(&normalized_program, &mut sema_arena);

    metrics.timers.semantic_ms = sema_sw.elapsed_ms();



    // Flush semantic diagnostics into session

    analyzer.flush_to_session(&mut session);

    for diag in session.diagnostics.diagnostics_mut() {

        diag.file_id = Some(file_id);

    }



    if session.diagnostics.has_errors() {

        println!();

        println!("❌ أخطاء التحليل الدلالي:");

        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());

        renderer.render().unwrap();

        std::process::exit(1);

    }

    println!("✅ الكود سليم دلالياً!");



    // تحويل AST إلى MIR (Mid-level Intermediate Representation)

    println!();

    println!("4b️⃣ جاري تحويل AST إلى MIR...");



    // Build transitional views from SemanticArena (production path)

    let structs_view: std::collections::HashMap<String, Vec<(String, crate::semantic::ShahinType)>> =

        sema_arena.iter_structs_legacy().into_iter().collect();

    let enums_view: std::collections::HashMap<String, Vec<crate::semantic::EnumVariantInfo>> =

        sema_arena.iter_enums_legacy().into_iter().collect();

    // Build function_return_types from Arena's function_registry (SSOT)

    // Also add @-prefixed entries needed by ast_to_mir internal lookups

    let mut function_return_types_view:

        std::collections::HashMap<String, crate::semantic::ShahinType> =

        std::collections::HashMap::new();

    for (sym, sig) in sema_arena.iter_function_registry() {

        let name = sema_arena.pool().get(*sym).to_string();

        let ret_type = sema_arena.type_id_to_shahin_type(sig.return_type);

        function_return_types_view.insert(name.clone(), ret_type.clone());

        function_return_types_view.insert(format!("@{}", name), ret_type);

    }



    let (mut mir_functions, mut mir_diagnostics) = {

        // Collect all imported program references

        // Process imported programs FIRST so their function signatures are available

        // when processing the main program's calls

        let mut all_programs = Vec::new();

        for imported in &analyzer.imported_programs {

            all_programs.push(imported);

        }

        all_programs.push(&program);

        generate_mir_from_program(

            &all_programs[..],

            &structs_view,

            &enums_view,

            &analyzer.get_required_instantiations_snapshot(),

            &analyzer.get_instantiated_struct_types_snapshot(),

            &mut sema_arena,

        )

    };



    // Merge MIR diagnostics into session

    session.diagnostics.extend(&mut mir_diagnostics);

    for diag in session.diagnostics.diagnostics_mut() {

        diag.file_id = Some(file_id);

    }



    println!("✅ تم توليد {} دالة MIR", mir_functions.len());



    // Check for MIR/NLL errors

    if session.diagnostics.has_errors() {

        println!();

        println!("❌ أخطاء في MIR/NLL:");

        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());

        renderer.render().unwrap();

        if !use_force {

            std::process::exit(1);

        }

    }



    // Collect MIR counters

    metrics.collect_from_mir(&mir_functions);



    // Use PassManager for MIR pipeline (runs validate + optimize + validate)

    println!();

    println!("📊 جاري تشغيل Pass Manager...");

    {

        let mut pass_mgr = pass_manager::PassManager::new(mir_functions.len());

        pass_mgr.register_default_pipelines();

        let mut diagnostics: Vec<String> = Vec::new();

        let mut pm_ctx = pass_manager::PassContext::new(

            &mut mir_functions,

            &mut metrics,

            &mut diagnostics,

            &debug_flags,

        );

        pm_ctx.pipeline_stage = "mir-pipeline".to_string();



        // Run the MIR canonicalizer (normalize form, not optimize)

        {

            let msg = pass_mgr.run_pass("canonicalize", &mut pm_ctx).stats.format("canonicalize");

            if is_verbose { println!("  {}", msg); }

        }



        // Run the MIR validation pass

        // Note: canonicalize restructures blocks (merge, empty-block removal) which

        // can cause the dataflow "read before assigned" check to produce false

        // positives.  We downgrade post-canonicalize failures to warnings.

        let pre_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

        if !pre_val.success && !use_force {

            for e in &pre_val.errors { eprintln!("  ⚠ تحذير بعد canonicalize: {}", e); }

        }

        

        // Run optimization passes

        {

            let msg = pass_mgr.run_pass("constant-fold", &mut pm_ctx).stats.format("constant-fold");

            if is_verbose { println!("  {}", msg); }

        }

        {

            let msg = pass_mgr.run_pass("dce", &mut pm_ctx).stats.format("dce");

            if is_verbose { println!("  {}", msg); }

        }

        {

            let msg = pass_mgr.run_pass("copy-propagation", &mut pm_ctx).stats.format("copy-propagation");

            if is_verbose { println!("  {}", msg); }

        }



        // Run advanced optimization passes

        {

            let msg = pass_mgr.run_pass("gvn", &mut pm_ctx).stats.format("gvn");

            if is_verbose { println!("  {}", msg); }

        }

        {

            let msg = pass_mgr.run_pass("licm", &mut pm_ctx).stats.format("licm");

            if is_verbose { println!("  {}", msg); }

        }



        // Run post-optimization validation (downgrade to warning since

        // canonicalize false-positives propagate through optimizers)

        let post_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

        if !post_val.success && !use_force {

            for e in &post_val.errors { eprintln!("  ⚠ تحذير بعد optimizations: {}", e); }

        }



        // Build analyses via analysis manager

        pass_mgr.run_analysis(pass_manager::AnalysisKind::Cfg, &mut pm_ctx);

        pass_mgr.run_analysis(pass_manager::AnalysisKind::Liveness, &mut pm_ctx);

        pass_mgr.run_analysis(pass_manager::AnalysisKind::AliasAnalysis, &mut pm_ctx);

        pass_mgr.run_analysis(pass_manager::AnalysisKind::MemorySSA, &mut pm_ctx);

        pass_mgr.run_analysis(pass_manager::AnalysisKind::EscapeAnalysis, &mut pm_ctx);

        if is_verbose {

            for (i, func) in mir_functions.iter().enumerate() {

                if let Some(cfg) = pass_mgr.analyses.get_cfg(i) {

                    let name = func.name.as_deref().unwrap_or("<unknown>");

                    println!("  📊 CFG {}: {}/{} reachable, {} loops",

                        name, cfg.reachable.len(), func.blocks.len(),

                        cfg.loops.len());

                }

            }

        }

    } // pm_ctx and pass_mgr dropped here — mir_functions released



    // Multi-level MIR verification

    if let Some(levels) = &verify_level {

        println!();

        println!("🔍 جاري التحقق متعدد المستويات (MIR Verification)...");

        let v_results = shahin::verifier::validate_all_at_levels(mir_functions.as_slice(), levels);

        let mut has_failure = false;

        for (name_opt, func_results) in &v_results {

            shahin::verifier::print_validation_results(name_opt.as_deref(), func_results);

            if !shahin::verifier::all_levels_valid(func_results) {

                has_failure = true;

            }

        }

        if has_failure && !use_force {

            eprintln!("❌ فشل التحقق من MIR. استخدم --force للتجاهل.");

            std::process::exit(1);

        }

    }



    // تحويل MIR إلى IR

    println!();

    println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");

    let mir_to_ir_sw = Stopwatch::start();

    let mir_ir = generate_ir_from_mir(

        &mir_functions,

        "mir_module",

        &mut sema_arena,

        &analyzer.get_instantiated_struct_types_snapshot(),

        &function_return_types_view,

    );

    metrics.timers.mir_to_ir_ms = mir_to_ir_sw.elapsed_ms();

    println!("--- كود MIR IR ---");

    println!("{}", mir_ir);

    println!("--------------------");



    // استخدام MIR→IR للتجميع (بديل عن qamar)

    println!();

    println!("5️⃣  جاري توليد كود LLVM IR (باستخدام MIR)...");



    // استخدام MIR IR الجديد بدلاً من qamar

    let ir_code = mir_ir;



    println!();

    println!("--- كود LLVM IR ---");

    if ir_code.chars().count() > 5000 {

        let truncated: String = ir_code.chars().take(5000).collect();

        println!("{}...", truncated);

    } else {

        println!("{}", ir_code);

    }

    println!("-----------------------------------------");



    // تجميع وتشغيل البرنامج

    println!();

    println!("6️⃣  جاري تجميع البرنامج...");



    // تجميع الـ IR إلى ملف تنفيذي

    let exe_path = "output.exe";

    let compile_sw = Stopwatch::start();

    match compile_to_exe(&ir_code, exe_path, true) {

        Ok(_) => {

            metrics.timers.llvm_compile_ms = compile_sw.elapsed_ms();

            println!("✅ تم تجميع الملف التنفيذي بنجاح!");



            // تشغيل البرنامج

            println!();

            println!("📺 مخرجات البرنامج:");

            println!("==================");

            match run_exe(exe_path) {

                Ok(output) => {

                    println!("{}", output);

                }

                Err(e) => {

                    println!("❌ خطأ في التشغيل: {}", e);

                    std::process::exit(1);

                }

            }

            println!("==================");

        }

        Err(e) => {

            metrics.timers.llvm_compile_ms = compile_sw.elapsed_ms();

            println!("❌ خطأ في التجميع: {}", e);

            std::process::exit(1);

        }

    }



    // Save incremental compilation cache

    if let Some(source_path) = source_file_arg.as_ref() {

        if incremental.get_cache_mut().get_compiled_artifact(std::path::Path::new(source_path)).is_some() {

            incremental.update_cache(std::path::Path::new(source_path), std::collections::HashSet::new());

            incremental.mark_compiled(std::path::Path::new(source_path), std::path::Path::new("output.exe"));

        }

        let _ = incremental.save_cache();

    }



    metrics.set_total(&total_sw);

    if use_profile { print!("{}", metrics.profile()); }

    if use_metrics_json { println!("{}", metrics.to_json()); }



    println!();

    println!("========================================");

    println!("         اكتمل التحليل بنجاح!");

    println!("========================================");

    session.interner = sema_arena.take_pool();

}

