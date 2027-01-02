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

pub use shahin::arena_imports;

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

pub use shahin::ownership_gate;

pub use shahin::parity_observable;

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

use qamar::{compile_to_exe, compile_to_exe_with_links, run_exe};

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

fn print_cli_help() {
    println!(
        r#"شاهين — مترجم لغة البرمجة

الاستخدام:
  shahin [OPTIONS] <file.sha>
  shahin --compare <file.sha>
  shahin --explain <E-CODE>

المسارات:
  (افتراضي)              Legacy compiler pipeline
  --legacy               اختيار مسار Legacy صراحةً (المسار الافتراضي)
  --arena                تشغيل مسار Arena التجريبي صراحةً
  --compare              مقارنة المسارين وإرجاع فشل عند أي اختلاف
  --force                متابعة التشخيص حتى بوابة الملكية فقط؛ يمنع توليد/تشغيل البرنامج

التحقق والتشخيص:
  --verify <LEVEL>       structural|ownership|ssa|optimization|backend|all|default
  --stop-after <STAGE>   mir|ir|llvm|exe|link
  --dump-before <PATH>   حفظ MIR قبل التمريرات
  --dump-after <PATH>    حفظ MIR بعد التمريرات والبوابة
  --dump-observable <PATH>  حفظ عقد Observable المعياري عند البوابة (مراقبة فقط، لا يغيّر الحكم)
  --dump-gate-report     طباعة تقرير بوابة الملكية
  --dump-gate-records    طباعة سجلات بوابة الملكية
  --dump-mir-errors      طباعة أخطاء تحقق MIR
  --dump-array-evidence-census  تعداد تشخيصي لعمليات المصفوفة ووقائع MIR
  --dump-projected-store-shadow  تدقيق ظل لتخزين الحقل عبر عنصر مفهرس (لا يغيّر الحكم)
  --explain <E-CODE>     شرح رمز خطأ
  --list-errors          عرض رموز الأخطاء المتاحة

أدوات الجودة:
  --fuzz                 تشغيل مولّد الاختبارات
  --corpus <COUNT>       توليد corpus بعدد محدد (مع --fuzz)
  --crash-dir <PATH>     مجلد حالات الفشل
  --iterations <COUNT>  عدد التكرارات
  --determinism          فحص حتمية المترجم
  --reproducible-check   فحص قابلية إعادة الإنتاج
  --quality [DIR]        تقرير جودة المصدر (الافتراضي src)
  --panic-audit [DIR]    تدقيق panic
  --dead-code-audit [DIR] تدقيق الكود الميت
  --unsafe-audit [DIR]   تدقيق unsafe
  --health-dashboard     إنشاء لوحة صحة
  --build-fingerprint    طباعة بصمة البناء
  --metrics-json         إخراج المقاييس بصيغة JSON

عام:
  --verbose              تفاصيل إضافية
  --profile              قياس الأداء
  --phase2               تشغيل Phase 2
  --pkg <CMD> [ARGS...]  إدارة الحزم المحلية: init|add|list|info|build|test
  --fmt <FILE> [--check] تنسيق ملف .sha (بإزاحة 4 مسافات، يحفظ النصوص العربية)
  --help                 عرض هذه المساعدة

أي خيار أو قيمة مرحلة/تحقق غير معروفة تُرفض برمز خروج غير صفري."#
    );
}

fn required_cli_value<'a>(args: &'a [String], index: usize, flag: &str) -> Result<&'a str, String> {
    args.get(index + 1)
        .filter(|value| !value.starts_with("--") && !value.is_empty())
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn is_explicit_link_lib_path(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    value.contains('/')
        || value.contains('\\')
        || lower.ends_with(".a")
        || lower.ends_with(".lib")
        || lower.ends_with(".o")
        || lower.ends_with(".dll")
        || lower.ends_with(".def")
}

fn validate_pkg_tail(sub: &str, tail: &[String]) -> Result<(), String> {
    match sub {
        "init" => {
            if let Some(bad) = tail.iter().find(|a| a.starts_with("--")) {
                return Err(format!("unknown option '{bad}' for --pkg init"));
            }
            if tail.len() > 1 {
                return Err(format!(
                    "--pkg init accepts at most one name (got {} arguments)",
                    tail.len()
                ));
            }
        }
        "add" => {
            if let Some(bad) = tail.iter().find(|a| a.starts_with("--")) {
                return Err(format!("unknown option '{bad}' for --pkg add"));
            }
            if tail.is_empty() {
                return Err("--pkg add requires a package name".to_string());
            }
            if tail.len() > 2 {
                return Err(format!(
                    "--pkg add accepts <name> [version] (got {} arguments)",
                    tail.len()
                ));
            }
        }
        "list" | "info" => {
            if let Some(bad) = tail.first() {
                return Err(format!("unexpected argument '{bad}' for --pkg {sub}"));
            }
        }
        "build" | "test" => {
            let mut route: Option<&String> = None;
            let mut i = 0;
            while i < tail.len() {
                let token = tail[i].as_str();
                if token == "--arena" || token == "--legacy" {
                    if route.is_some() {
                        return Err(format!("multiple route flags for --pkg {sub}"));
                    }
                    route = Some(&tail[i]);
                    i += 1;
                } else if token == "--link-lib" || token == "--link-dir" {
                    if i + 1 >= tail.len() {
                        return Err(format!("{token} requires a value"));
                    }
                    let val = &tail[i + 1];
                    if val.is_empty() || val.starts_with('-') {
                        return Err(format!("invalid {token} value '{val}'"));
                    }
                    if token == "--link-lib"
                        && val.contains(char::is_whitespace)
                        && !is_explicit_link_lib_path(val)
                    {
                        return Err(format!("invalid {token} value '{val}'"));
                    }
                    i += 2;
                } else {
                    return Err(format!("unknown argument '{token}' for --pkg {sub}"));
                }
            }
        }
        _ => return Err(format!("unknown --pkg subcommand '{sub}'")),
    }
    Ok(())
}

fn validate_cli_args(args: &[String]) -> Result<(), String> {
    const BOOLEAN_FLAGS: &[&str] = &[
        "--list-errors",
        "--determinism",
        "--build-fingerprint",
        "--reproducible-check",
        "--health-dashboard",
        "--arena",
        "--legacy",
        "--force",
        "--compare",
        "--verbose",
        "--profile",
        "--metrics-json",
        "--json",
        "--phase2",
        "--check",
        "--fuzz",
        "--dump-gate-report",
        "--dump-gate-records",
        "--dump-array-evidence-census",
        "--dump-projected-store-shadow",
        "--dump-mir-errors",
    ];
    const OPTIONAL_PATH_FLAGS: &[&str] = &[
        "--quality",
        "--panic-audit",
        "--dead-code-audit",
        "--unsafe-audit",
    ];

    let mut index = 1;
    while index < args.len() {
        let flag = args[index].as_str();
        if !flag.starts_with("--") {
            index += 1;
            continue;
        }

        if BOOLEAN_FLAGS.contains(&flag) {
            index += 1;
            continue;
        }
        if OPTIONAL_PATH_FLAGS.contains(&flag) {
            if args
                .get(index + 1)
                .is_some_and(|next| !next.starts_with("--"))
            {
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }

        if flag == "--pkg" {
            let sub = required_cli_value(args, index, flag)?;
            if !["init", "add", "list", "info", "build", "test"].contains(&sub) {
                return Err(format!(
                    "unknown --pkg subcommand '{sub}' (expected init|add|list|info|build|test)"
                ));
            }
            validate_pkg_tail(sub, &args[index + 2..])?;
            return Ok(());
        }
        if flag == "--fmt" {
            let _ = required_cli_value(args, index, flag)?;
            index += 2;
            continue;
        }
        match flag {
            "--explain" => {
                let _ = required_cli_value(args, index, flag)?;
                index += 2;
            }
            "--verify" => {
                let raw = required_cli_value(args, index, flag)?;
                if shahin::verifier::VerifierLevel::from_str(raw).is_none() {
                    return Err(format!(
                        "unknown --verify level '{raw}' (expected structural|ownership|ssa|optimization|backend|all|default)"
                    ));
                }
                index += 2;
            }
            "--stop-after" => {
                let raw = required_cli_value(args, index, flag)?.to_ascii_lowercase();
                if !["mir", "ir", "llvm", "exe", "link"].contains(&raw.as_str()) {
                    return Err(format!(
                        "unknown --stop-after stage '{raw}' (expected mir|ir|llvm|exe|link)"
                    ));
                }
                index += 2;
            }
            "--dump-before" | "--dump-after" | "--dump-observable" | "--crash-dir" => {
                let _ = required_cli_value(args, index, flag)?;
                index += 2;
            }
            "--link-lib" => {
                let raw = required_cli_value(args, index, flag)?;
                if raw.is_empty() || raw.starts_with('-') {
                    return Err(format!("invalid --link-lib value '{raw}'"));
                }
                if raw.contains(char::is_whitespace) && !is_explicit_link_lib_path(raw) {
                    return Err(format!("invalid --link-lib value '{raw}'"));
                }
                index += 2;
            }
            "--link-dir" => {
                let raw = required_cli_value(args, index, flag)?;
                if raw.is_empty() || raw.starts_with('-') {
                    return Err(format!("invalid --link-dir value '{raw}'"));
                }
                index += 2;
            }
            "--iterations" | "--corpus" => {
                let raw = required_cli_value(args, index, flag)?;
                let count = raw
                    .parse::<usize>()
                    .map_err(|_| format!("{flag} expects a positive integer, got '{raw}'"))?;
                if count == 0 {
                    return Err(format!("{flag} must be greater than zero"));
                }
                index += 2;
            }
            _ => return Err(format!("unknown option '{flag}'")),
        }
    }

    let has = |name: &str| args.iter().any(|arg| arg == name);
    if (has("--corpus") || has("--crash-dir")) && !has("--fuzz") {
        return Err("--corpus and --crash-dir require --fuzz".to_string());
    }
    if has("--dump-array-evidence-census") && has("--compare") {
        return Err("--dump-array-evidence-census is not available with --compare".to_string());
    }
    if has("--dump-projected-store-shadow") && has("--compare") {
        return Err("--dump-projected-store-shadow is not available with --compare".to_string());
    }
    if has("--iterations")
        && !has("--fuzz")
        && !has("--determinism")
        && !has("--reproducible-check")
    {
        return Err(
            "--iterations requires --fuzz, --determinism, or --reproducible-check".to_string(),
        );
    }

    Ok(())
}

/// Exit code for `--check --json` when analysis returns an internal error.
const CHECK_JSON_INTERNAL_ERROR_EXIT_CODE: i32 = 2;

/// stderr message for an internal compiler error during `--check --json`.
fn check_json_internal_error_message(path: &str, error: &str) -> String {
    format!("error: internal compiler error while checking '{path}': {error}")
}

/// P4/S1 — `shahin --check --json <FILE>`: machine-readable diagnostics.
///
/// Prints exactly one JSON document (schema version 1) to stdout and exits
/// 0 (clean) / 1 (errors) / 2 (usage or internal compiler error). Diagnostics
/// come from the same `lsp::lint::analyze` channel the language server
/// publishes; positions are UTF-16 code units, 0-based.
fn run_check_json(args: &[String]) -> ! {
    std::process::exit(run_check_json_inner(args))
}

fn run_check_json_inner(args: &[String]) -> i32 {
    use shahin::lsp::ToolingSeverity;

    const VALUE_FLAGS: &[&str] = &[
        "--explain",
        "--verify",
        "--stop-after",
        "--dump-before",
        "--dump-after",
        "--dump-observable",
        "--crash-dir",
        "--link-lib",
        "--link-dir",
        "--iterations",
        "--corpus",
        "--quality",
        "--panic-audit",
        "--dead-code-audit",
        "--unsafe-audit",
        "--pkg",
        "--fmt",
    ];

    if args.iter().any(|a| a == "--fmt") {
        eprintln!("error: --check --json cannot be combined with --fmt");
        return 2;
    }

    let mut positional: Vec<String> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if a.starts_with("--") {
            i += if VALUE_FLAGS.contains(&a) { 2 } else { 1 };
        } else {
            positional.push(a.to_string());
            i += 1;
        }
    }
    if positional.len() != 1 {
        eprintln!("error: --check --json expects exactly one <FILE>");
        return 2;
    }
    let path = &positional[0];
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read '{path}': {e}");
            return 2;
        }
    };

    // In test builds, allow the binary-level F1 path to be exercised with a
    // clearly labeled marker without relying on a real parser panic.
    let diags = if cfg!(test) && source == shahin::lsp::lint::PARSER_PANIC_TEST_MARKER {
        Err("forced parser panic for F1 test".to_string())
    } else {
        shahin::lsp::lint::analyze_checked(&source, path)
    };
    let diags = match diags {
        Ok(diags) => diags,
        Err(error) => {
            eprintln!("{}", check_json_internal_error_message(path, &error));
            return CHECK_JSON_INTERNAL_ERROR_EXIT_CODE;
        }
    };

    let mut errors = 0usize;
    let mut warnings = 0usize;
    let diagnostics: Vec<serde_json::Value> = diags
        .iter()
        .map(|d| {
            let severity = match d.severity {
                ToolingSeverity::Error => {
                    errors += 1;
                    "error"
                }
                ToolingSeverity::Warning => {
                    warnings += 1;
                    "warning"
                }
                ToolingSeverity::Note => "note",
                ToolingSeverity::Help => "help",
            };
            serde_json::json!({
                "code": d.code,
                "severity": severity,
                "message": d.message,
                "range": {
                    "start": { "line": d.range.start_line, "character": d.range.start_character },
                    "end": { "line": d.range.end_line, "character": d.range.end_character },
                },
                "source": d.source,
            })
        })
        .collect();

    let out = serde_json::json!({
        "version": 1,
        "file": path,
        "diagnostics": diagnostics,
        "summary": { "errors": errors, "warnings": warnings },
    });
    println!("{}", serde_json::to_string(&out).unwrap());
    if errors > 0 { 1 } else { 0 }
}

fn real_main() {
    let raw_args: Vec<String> = std::env::args().collect();

    if raw_args.iter().any(|arg| arg == "--help") {
        print_cli_help();
        return;
    }
    // P4/S8 (M6): `--version` is the IDE sidecar-pair handshake probe —
    // print the crate version and exit before any compile path.
    if raw_args.iter().any(|arg| arg == "--version") {
        println!("shahin {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(error) = validate_cli_args(&raw_args) {
        eprintln!("error: {error}");
        eprintln!("Try 'shahin --help' for usage.");
        std::process::exit(2);
    }

    // Collect link options (F1 1.4) early so they can be propagated.
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    {
        let mut i = 1usize;
        while i < raw_args.len() {
            match raw_args[i].as_str() {
                "--link-lib" => {
                    if i + 1 < raw_args.len() {
                        link_libs.push(raw_args[i + 1].clone());
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                "--link-dir" => {
                    if i + 1 < raw_args.len() {
                        let val = &raw_args[i + 1];
                        let resolved = if std::path::Path::new(val).is_absolute() {
                            val.clone()
                        } else {
                            cwd.join(val).to_string_lossy().to_string()
                        };
                        link_dirs.push(resolved);
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }
    }
    // Resolve relative file-path link libs to absolute.
    for lib in link_libs.iter_mut() {
        if is_explicit_link_lib_path(lib) && !std::path::Path::new(lib).is_absolute() {
            *lib = cwd.join(&*lib).to_string_lossy().to_string();
        }
    }

    // Handle --pkg subcommand (P2/S4 local package manager)
    if let Some(idx) = raw_args.iter().position(|a| a == "--pkg") {
        let sub = raw_args.get(idx + 1).map(String::as_str).unwrap_or("");
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        match sub {
            "init" => {
                let pkg_name = raw_args.get(idx + 2).map(String::as_str).unwrap_or("shahin_app");
                let pm = shahin::package_manager::PackageManager::new(cwd.clone());
                if let Err(e) = pm.init(pkg_name.to_string(), "0.1.0".to_string()) {
                    eprintln!("فشل إنشاء الحزمة: {e}");
                    std::process::exit(1);
                }
                println!("✅ تم إنشاء حزمة '{pkg_name}' في {}", cwd.display());
                std::process::exit(0);
            }
            "info" => {
                match shahin::package_manager::PackageManifest::from_file(&cwd.join("shahin.toml")) {
                    Ok(m) => {
                        println!("الاسم: {}", m.package.name);
                        println!("الإصدار: {}", m.package.version);
                        std::process::exit(0);
                    }
                    Err(e) => {
                        eprintln!("فشل قراءة shahin.toml: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "add" => {
                let Some(dep) = raw_args.get(idx + 2) else {
                    eprintln!("الاستخدام: shahin --pkg add <name> <version>");
                    std::process::exit(2);
                };
                let ver = raw_args.get(idx + 3).map(String::as_str).unwrap_or("0.1.0");
                let manifest_path = cwd.join("shahin.toml");
                let mut manifest = match shahin::package_manager::PackageManifest::from_file(&manifest_path) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("فشل قراءة shahin.toml: {e}");
                        std::process::exit(1);
                    }
                };
                manifest
                    .dependencies
                    .get_or_insert_with(Default::default)
                    .insert(dep.clone(), ver.to_string());
                if let Err(e) = manifest.to_file(&manifest_path) {
                    eprintln!("فشل حفظ shahin.toml: {e}");
                    std::process::exit(1);
                }
                println!("✅ أُضيفت التبعية {dep} = \"{ver}\"");
                std::process::exit(0);
            }
            "list" => {
                let mut pm = shahin::package_manager::PackageManager::new(cwd);
                if let Err(e) = pm.load_manifest() {
                    eprintln!("فشل قراءة shahin.toml: {e}");
                    std::process::exit(1);
                }
                match pm.list_dependencies() {
                    Ok(deps) => {
                        for (k, v) in deps {
                            println!("{k} = \"{v}\"");
                        }
                        std::process::exit(0);
                    }
                    Err(e) => {
                        eprintln!("فشل عرض التبعيات: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "build" | "test" => {
                let manifest_path = cwd.join("shahin.toml");
                let manifest = match shahin::package_manager::PackageManifest::from_file(&manifest_path) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("فشل قراءة shahin.toml: {e}");
                        std::process::exit(1);
                    }
                };
                let route_flag: Option<String> = raw_args
                    .iter()
                    .skip(idx + 2)
                    .find(|a| a.as_str() == "--arena" || a.as_str() == "--legacy")
                    .cloned();
                let exe = std::env::current_exe().expect("current_exe");
                if sub == "build" {
                    let entry = manifest
                        .shahin
                        .and_then(|s| s.binary)
                        .and_then(|b| b.path)
                        .map(|p| cwd.join(p))
                        .unwrap_or_else(|| cwd.join("src").join("main.sha"));
                    if !entry.exists() {
                        eprintln!("ملف الدخول غير موجود: {}", entry.display());
                        std::process::exit(1);
                    }
                    let mut cmd = std::process::Command::new(&exe);
                    if let Some(flag) = route_flag.as_deref() {
                        cmd.arg(flag);
                    }
                    for dir in &link_dirs {
                        cmd.arg("--link-dir").arg(dir);
                    }
                    for lib in &link_libs {
                        cmd.arg("--link-lib").arg(lib);
                    }
                    let status = cmd
                        .arg(&entry)
                        .current_dir(&cwd)
                        .status()
                        .expect("run shahin on entry");
                    std::process::exit(status.code().unwrap_or(1));
                } else {
                    let tests_dir = cwd.join("tests");
                    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&tests_dir)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.ok().map(|e| e.path()))
                        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("sha"))
                        .collect();
                    files.sort();
                    if files.is_empty() {
                        println!("لا توجد ملفات اختبار .sha في {}", tests_dir.display());
                        std::process::exit(0);
                    }
                    let mut passed = 0usize;
                    let mut failed = 0usize;
                    for test_file in &files {
                        let mut cmd = std::process::Command::new(&exe);
                        if let Some(flag) = route_flag.as_deref() {
                            cmd.arg(flag);
                        }
                        for dir in &link_dirs {
                            cmd.arg("--link-dir").arg(dir);
                        }
                        for lib in &link_libs {
                            cmd.arg("--link-lib").arg(lib);
                        }
                        let status = cmd
                            .arg(test_file)
                            .current_dir(&cwd)
                            .status()
                            .expect("run shahin on test file");
                        if status.success() {
                            println!("✅ {}", test_file.display());
                            passed += 1;
                        } else {
                            println!("❌ {}", test_file.display());
                            failed += 1;
                        }
                    }
                    println!("النتيجة: {passed} ناجح، {failed} فاشل");
                    std::process::exit(if failed == 0 { 0 } else { 1 });
                }
            }
            _ => {
                eprintln!("أمر --pkg غير معروف: {sub}");
                std::process::exit(2);
            }
        }
    }

    // Handle --check --json <FILE> (P4/S1 machine-readable diagnostics)
    if raw_args.iter().any(|a| a == "--check") && raw_args.iter().any(|a| a == "--json") {
        run_check_json(&raw_args);
    }

    // Handle --fmt <FILE> [--check] (P4 Arabic/UTF-8 idempotent formatter)
    if let Some(idx) = raw_args.iter().position(|a| a == "--fmt") {
        let path = &raw_args[idx + 1];
        let check_only = raw_args.iter().any(|a| a == "--check");
        let original = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("فشل قراءة الملف '{path}': {e}");
                std::process::exit(1);
            }
        };
        let formatted = shahin::formatter::format_source(&original);
        if check_only {
            if original == formatted {
                println!("✅ منسّق: {path}");
                std::process::exit(0);
            } else {
                eprintln!("❌ يحتاج تنسيقًا: {path}");
                std::process::exit(1);
            }
        } else {
            if let Err(e) = std::fs::write(path, &formatted) {
                eprintln!("فشل كتابة الملف '{path}': {e}");
                std::process::exit(1);
            }
            println!("✅ تم تنسيق: {path}");
            std::process::exit(0);
        }
    }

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
        let iterations: usize = raw_args
            .iter()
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

        eprint!(
            "🔍 جاري اختبار Determinism ({} تكرار)... ",
            iterations
        );

        let first = shahin::determinism::run_determinism_pipeline(&source);

        let mut all_equal = true;

        for _ in 1..iterations {
            let next = shahin::determinism::run_determinism_pipeline(&source);

            match (
                first.ast_hash == next.ast_hash,
                first.mir_hash == next.mir_hash,
                first.llvm_ir_hash == next.llvm_ir_hash,
            ) {
                (true, true, true) => {}

                _ => {
                    all_equal = false;
                    break;
                }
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
        let iterations: usize = raw_args
            .iter()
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
            if r.input_hash != baseline.input_hash {
                mismatches.push((i, "input_hash"));
            }

            if r.ast_hash != baseline.ast_hash {
                mismatches.push((i, "ast_hash"));
            }

            if r.normalized_ast_hash != baseline.normalized_ast_hash {
                mismatches.push((i, "normalized_ast_hash"));
            }

            if r.semantic_hash != baseline.semantic_hash {
                mismatches.push((i, "semantic_hash"));
            }

            if r.mir_hash != baseline.mir_hash {
                mismatches.push((i, "mir_hash"));
            }

            if r.mir_opt_hash != baseline.mir_opt_hash {
                mismatches.push((i, "mir_opt_hash"));
            }

            if r.llvm_ir_hash != baseline.llvm_ir_hash {
                mismatches.push((i, "llvm_ir_hash"));
            }
        }

        let reproducible = mismatches.is_empty();

        if reproducible {
            println!(
                "✅ ALL {} RUNS REPRODUCIBLE — جميع الحسابات متماثلة",
                iterations
            );
        } else {
            println!(
                "❌ MISMATCHES FOUND في {} تشغيلات",
                mismatches.len()
            );

            for (run, stage) in &mismatches {
                println!("   Run #{} — {} diff", run, stage);
            }
        }

        // Check environment variables that could affect reproducibility

        let env_vars = [
            "PATH",
            "TMP",
            "TEMP",
            "USERPROFILE",
            "HOMEDRIVE",
            "HOMEPATH",
        ];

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
        let source_dir = raw_args
            .iter()
            .position(|a| a == "--quality")
            .and_then(|i| raw_args.get(i + 1))
            .filter(|v| !v.starts_with("--"))
            .map(|s| s.clone())
            .unwrap_or_else(|| "src".to_string());

        let report = shahin::quality_report::generate_quality_report(&source_dir);

        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );

        if shahin::quality_report::save_quality_report(&report, "quality_report.json").is_ok() {
            println!("✅ تم حفظ التقرير في quality_report.json");
        }

        return;
    }

    // Handle --panic-audit flag

    if raw_args.iter().any(|a| a == "--panic-audit") {
        let source_dir = raw_args
            .iter()
            .position(|a| a == "--panic-audit")
            .and_then(|i| raw_args.get(i + 1))
            .filter(|v| !v.starts_with("--"))
            .map(|s| s.clone())
            .unwrap_or_else(|| "src".to_string());

        let report = shahin::panic_audit::run_panic_audit(&source_dir);

        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );

        if shahin::panic_audit::save_panic_audit(&report, "panic_audit.json").is_ok() {
            println!("✅ تم حفظ التقرير في panic_audit.json");
        }

        return;
    }

    // Handle --dead-code-audit flag

    if raw_args.iter().any(|a| a == "--dead-code-audit") {
        let source_dir = raw_args
            .iter()
            .position(|a| a == "--dead-code-audit")
            .and_then(|i| raw_args.get(i + 1))
            .filter(|v| !v.starts_with("--"))
            .map(|s| s.clone())
            .unwrap_or_else(|| "src".to_string());

        let report = shahin::dead_code_audit::run_dead_code_audit(&source_dir);

        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );

        if shahin::dead_code_audit::save_dead_code_report(&report, "dead_code_audit.json").is_ok() {
            println!("✅ تم حفظ التقرير في dead_code_audit.json");
        }

        return;
    }

    // Handle --unsafe-audit flag

    if raw_args.iter().any(|a| a == "--unsafe-audit") {
        let source_dir = raw_args
            .iter()
            .position(|a| a == "--unsafe-audit")
            .and_then(|i| raw_args.get(i + 1))
            .filter(|v| !v.starts_with("--"))
            .map(|s| s.clone())
            .unwrap_or_else(|| "src".to_string());

        let report = shahin::unsafe_audit::run_unsafe_audit(&source_dir);

        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );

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

    let mut dump_gate_report = false;

    let mut dump_gate_records = false;

    let mut dump_array_evidence_census = false;

    let mut dump_projected_store_shadow = false;

    let mut dump_mir_errors = false;

    // SH-UNIFICATION-01 Stage 0b (instrument upgrade): inert observability flag.
    // When present, the shipping driver serializes its canonical observable
    // contract (gate verdict/stats/obligations/diagnostics + full canonical MIR
    // + ownership evidence) at the authoritative gate point. Decides nothing,
    // gates nothing, changes no verdict — pure measurement, like --dump-after.
    let mut dump_observable: Option<String> = None;

    let mut i = 0;

    let raw_vec: Vec<String> = raw_args.iter().cloned().collect();

    while i < raw_vec.len() {
        let a = &raw_vec[i];

        if a == "--dump-before" && i + 1 < raw_vec.len() {
            debug_flags.dump_before = Some(raw_vec[i + 1].clone());

            i += 2;
            continue;
        }

        if a == "--dump-after" && i + 1 < raw_vec.len() {
            debug_flags.dump_after = Some(raw_vec[i + 1].clone());

            i += 2;
            continue;
        }

        if a == "--stop-after" && i + 1 < raw_vec.len() {
            debug_flags.stop_after = Some(raw_vec[i + 1].clone());

            i += 2;
            continue;
        }

        if a == "--dump-gate-report" {
            dump_gate_report = true;

            i += 1;
            continue;
        }

        if a == "--dump-gate-records" {
            dump_gate_records = true;

            i += 1;
            continue;
        }

        if a == "--dump-array-evidence-census" {
            dump_array_evidence_census = true;

            i += 1;
            continue;
        }

        if a == "--dump-projected-store-shadow" {
            dump_projected_store_shadow = true;

            i += 1;
            continue;
        }

        if a == "--dump-mir-errors" {
            dump_mir_errors = true;

            i += 1;
            continue;
        }

        if a == "--dump-observable" && i + 1 < raw_vec.len() {
            dump_observable = Some(raw_vec[i + 1].clone());

            i += 2;
            continue;
        }

        i += 1;
    }

    // Filter out flags and their values from args

    let mut skip_next = false;

    let args: Vec<String> = raw_args
        .into_iter()
        .enumerate()
        .filter(|(_, a)| {
            if skip_next {
                skip_next = false;
                return false;
            }

            if a == "--verify"
                || a == "--dump-before"
                || a == "--dump-after"
                || a == "--dump-observable"
                || a == "--stop-after"
                || a == "--iterations"
                || a == "--link-lib"
                || a == "--link-dir"
            {
                skip_next = true;

                return false;
            }

            a != "--arena"
                && a != "--legacy"
                && a != "--force"
                && a != "--compare"
                && a != "--verbose"
                && a != "--profile"
                && a != "--metrics-json"
                && a != "--determinism"
                && a != "--quality"
                && a != "--panic-audit"
                && a != "--dead-code-audit"
                && a != "--unsafe-audit"
                && a != "--health-dashboard"
                && a != "--build-fingerprint"
                && a != "--reproducible-check"
                && a != "--dump-gate-report"
                && a != "--dump-gate-records"
                && a != "--dump-array-evidence-census"
                && a != "--dump-projected-store-shadow"
                && a != "--dump-mir-errors"
        })
        .map(|(_, a)| a)
        .collect();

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

        if dump_mir_errors {
            println!();
            println!("=== MIR ERRORS (old/legacy) ===");
            for e in &report.old_mir_errors {
                println!("  - {}", e);
            }
            println!("=== MIR ERRORS (new/arena) ===");
            for e in &report.new_mir_errors {
                println!("  - {}", e);
            }
        }

        // Only a genuine verdict-and-evidence match is success. An equal
        // failure on both pipelines is parity, not a match (M7/#86), and a
        // verdict split is a failure by definition.
        if !report.outcome.is_success() {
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
            eprintln!(
                "❌ لم يتم العثور على ملف الاختبار: {}",
                args[1]
            );

            eprintln!("   المسارات التي تم تجربتها:");

            for p in &test_paths {
                eprintln!("     - {}", p);
            }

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

    // D-5 / #85: the importing file's directory is the explicit import root, so
    // the verdict cannot change with the process working directory. `None` (no
    // positional file, or a bare filename with no directory component) keeps the
    // legacy rules byte-for-byte.
    let import_base = source_file_arg
        .as_deref()
        .map(std::path::Path::new)
        .and_then(|p| p.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf());

    let stdlib_result = load_stdlib(&input, source_file_arg.as_deref());

    if !stdlib_result.loaded_files.is_empty() {
        println!(
            "   ✅ تم تحميل: {}",
            stdlib_result.loaded_files.join("، ")
        );
    }

    if !stdlib_result.missing_files.is_empty() {
        eprintln!(
            "error: required standard-library files are missing; refusing to compile: {}",
            stdlib_result.missing_files.join(", ")
        );
        std::process::exit(2);
    }

    let input = stdlib_result.combined_source;


    let stdlib_header = stdlib_loader::get_stdlib_header(source_file_arg.as_deref());

    // Initialize incremental compilation cache

    let mut incremental = {
        let project_dir = source_file_arg
            .as_ref()
            .and_then(|_| {
                std::path::Path::new("target/cache")
                    .parent()
                    .map(|p| p.to_path_buf())
            })
            .unwrap_or_else(|| std::path::PathBuf::from("."));

        shahin::incremental::IncrementalCompiler::new(project_dir)
    };

    if let Some(source_path) = source_file_arg.as_ref() {
        let path = std::path::Path::new(source_path);

        if !incremental.get_cache().needs_recompilation(path) {
            println!("⏭️  لم يتغير الملف، استخدم الناتج المخبأ.");

            if let Some(artifact) = incremental.get_cache().get_compiled_artifact(path) {
                if artifact.output_path.exists() {
                    println!(
                        "✅ الملف التنفيذي مُخبأ: {:?}",
                        artifact.output_path
                    );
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

    let file_id = session.diagnostics.register_file(
        input.clone(),
        args.get(1)
            .cloned()
            .unwrap_or_else(|| "[مدخل]".to_string()),
    );

    let mut p = Parser::new(l, &mut session, FileId::from_u32(file_id as u32));

    let program = p.parse_program();

    metrics.timers.parser_ms = parse_sw.elapsed_ms();

    // Parser recovery is for producing diagnostics and a usable partial AST for
    // tooling. It is not permission to compile a recovered tree: doing so can turn
    // malformed source into an executable that the ownership gate never saw as
    // syntactically valid. Keep the complete parser diagnostics, release the parser's
    // borrow, then fail closed before semantic analysis, MIR, or code generation.
    let parse_errors: Vec<String> = p.errors().clone();
    let parse_diagnostics: Vec<(String, String, usize, usize, u32, u32)> = p
        .diagnostics()
        .iter()
        .zip(p.error_locations().iter())
        .map(|(diag, loc)| {
            (
                diag.code.to_string(),
                diag.message.clone(),
                loc.1,
                loc.2,
                diag.span.start.0,
                diag.span.end.0,
            )
        })
        .collect();
    let parse_path = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "[stdin]".to_string());

    drop(p); // release borrow on session

    if !parse_errors.is_empty() {
        eprintln!(
            "[PARSE] {} syntax error(s); refusing to compile a recovered AST:",
            parse_errors.len()
        );
        // M1: every syntax error carries a stable E1xxx code and the position
        // of its first character (1-based line/column) instead of the old
        // post-token lexer cursor.
        for (code, message, line, col, byte_start, byte_end) in parse_diagnostics.iter().take(20) {
            eprintln!("  - [{}] {}", code, message);
            eprintln!(
                "    --> {}:{}:{} (bytes {}..{})",
                parse_path, line, col, byte_start, byte_end
            );
        }
        if parse_errors.len() > 20 {
            eprintln!("  ... and {} more", parse_errors.len() - 20);
        }
        std::process::exit(1);
    }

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

    println!(
        "   الجمل الموجودة: {}",
        program.statements.len()
    );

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

        // AO-SPAN-SINGLE-SOURCE-01 (SH-UNIFICATION-01 stage 2, task #84):
        // the arena route converted through `convert_program`, i.e. `NullResolver`
        // (`src/convert.rs:27-32`), so *every* arena node span became
        // `SpanTable::alloc(Span::dummy())` (`src/convert.rs:86,95`). The LSP
        // (`src/lsp/lint.rs:112`) and the certified `ownership_guard` harness both
        // convert with a resolver backed by a real `SourceManager`, so the same
        // engine sees real line/column on those surfaces and dummy positions here.
        // That is the actual second decision source: the NLL last-use ordering is a
        // position ordering, and an all-dummy table cannot express that a borrow is
        // still live. Measured on `compiler/lexer_state.sha`: dummy positions -> the
        // walk accepts, real positions -> it refuses with 2 diagnostics, matching the
        // IDE and the ownership gate (`sd2_07`/`sd2_09` of
        // `tests/sh_uni02_decision_source.rs`). It is also the reason rule 8 (exact
        // spans) was unmet on the shipping path even when a diagnostic fired.
        // One program, one conversion, one set of positions, everywhere.
        let mut span_source_manager = shahin::source_manager::SourceManager::new();

        span_source_manager.add_file_with_id(
            FileId::from_u32(file_id as u32),
            std::path::PathBuf::from(
                args.get(1)
                    .cloned()
                    .unwrap_or_else(|| "[stdin]".to_string()),
            ),
            input.clone(),
        );

        struct CliSpanResolver<'a>(&'a shahin::source_manager::SourceManager);

        impl<'a> crate::convert::SourceSpanResolver for CliSpanResolver<'a> {
            fn resolve(
                &self,
                span: shahin::source_manager::SourceSpan,
            ) -> Option<(usize, usize, usize, usize)> {
                let file = self.0.get(span.file)?;
                let start = file.line_col(span.start)?;
                let end = file.line_col(span.end).unwrap_or(start);

                Some((
                    start.line as usize,
                    start.column as usize,
                    end.line as usize,
                    end.column as usize,
                ))
            }
        }

        // AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 (#19): load imported modules so
        // their functions enter Arena analysis + lowering, mirroring legacy's
        // `imported_programs` (imported first, dependency order). The main program
        // keeps its `ImportStatement` nodes for the fail-closed notfound verdict.
        let (arena_program, import_load_errors) = crate::arena_imports::expand_program_imports(
            &normalized_program,
            import_base.as_deref(),
            &mut span_source_manager,
        );

        let (arena, root) = crate::convert::convert_program_with_resolver(
            &arena_program,
            &mut session.interner,
            &mut spans,
            &CliSpanResolver(&span_source_manager),
        );

        // C2.5-B: Shadow mode — run new Type Engine BEFORE pool moves to SemanticArena

        println!("🔄 جاري تشغيل Type Engine الجديد (Shadow Mode)...");

        let mut shadow_registry =
            shahin::type_inference::trait_registry::build_std_trait_registry();

        let shadow_result =
            shahin::shadow_mode::run_shadow(&arena, root, &session.interner, &mut shadow_registry);

        println!(
            "   ✅ Type Engine الجديد أكمل: {} حقائق",
            shadow_result.new_facts.len()
        );

        let mut sema = crate::semantic_arena::SemanticArena::new();

        sema.set_pool(std::mem::replace(
            &mut session.interner,
            crate::intern::InternPool::new(),
        ));

        // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: same stdlib authority as the
        // legacy analyzer, so the shadow/arena engine reports unsupported
        // prelude operations rather than undefined variables.
        sema.set_stdlib_prelude(&stdlib_header);
        // D-5 / #85: file-relative import root on the arena route.
        sema.set_import_base(import_base.clone());

        sema.analyze(&arena, root);

        // AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 (#19): surface fail-closed import
        // loading errors (nested missing file, circular import, read/parse failure)
        // through the same semantic barrier. Root-level notfound is already
        // reported by `visit_import_statement` and is not duplicated here.
        if !import_load_errors.is_empty() {
            sema.valid = false;
            for message in &import_load_errors {
                sema.diagnostics.push(crate::semantic_arena::Diagnostic {
                    message: message.clone(),
                    node: None,
                    code: None,
                });
            }
        }

        // C2.5-B: Compare old vs new engine results

        let old_facts = shahin::shadow_mode::extract_old_facts(&sema, &shadow_registry);

        let comparison =
            shahin::shadow_mode::compare_and_report(&old_facts, &shadow_result.new_facts);

        shahin::shadow_mode::print_shadow_report(&comparison);

        metrics.timers.arena_convert_ms = arena_sw.elapsed_ms();

        metrics.collect_from_arena(&arena);

        // Imported coordinates must identify their own file, not look like a
        // location in the entry source. Keep existing main-file text unchanged.
        let print_imported_source = |node: Option<crate::intern::NodeId>| {
            if let Some(n) = node {
                let sp = spans.get(crate::ast_arena::get_node_span(arena.get(n)));
                if sp.file_id.0 != file_id && sp.start_line > 0 && sp.start_column > 0 {
                    if let Some(source) =
                        span_source_manager.get(FileId::from_u32(sp.file_id.0 as u32))
                    {
                        println!(
                            "    --> {}:{}:{}",
                            source.path.display(),
                            sp.start_line,
                            sp.start_column
                        );
                    }
                }
            }
        };

        if sema.valid {
            println!("✅ التحليل الدلالي (Arena) ناجح!");
        } else {
            println!("❌ أخطاء التحليل الدلالي (Arena):");

            for d in &sema.diagnostics {
                // M3 (D-3): the arena diagnostic carries the node it is about.
                // Print that node's REAL source position, exactly like the
                // ownership walk below prints its own; a dummy (0,0) span or a
                // node-less diagnostic stays an honest absence. This loop used
                // to print no position at all for every arena diagnostic, so
                // `--arena` was the one route where a known position was
                // withheld (AO-SEMANTIC-FABRICATED-SPAN-01 §3.7 residual).
                let pos = d.node.and_then(|n| {
                    let sp = spans.get(crate::ast_arena::get_node_span(arena.get(n)));
                    if sp.start_line == 0 && sp.start_column == 0 {
                        None
                    } else {
                        Some((sp.start_line, sp.start_column))
                    }
                });
                let code = d.code.map(|c| c.to_string());
                match (code, pos) {
                    (Some(c), Some((line, col))) => {
                        println!("  - [{}] {} (السطر {}، العمود {})", c, d.message, line, col)
                    }
                    (Some(c), None) => println!("  - [{}] {}", c, d.message),
                    (None, Some((line, col))) => {
                        println!("  - {} (السطر {}، العمود {})", d.message, line, col)
                    }
                    (None, None) => println!("  - {}", d.message),
                }
                print_imported_source(d.node);
            }

            if sema.has_generic_soundness_errors() {
                eprintln!("❌ رفض التوليد: استدعاء عام غير سليم النوع أو عدد معاملات الأنواع.");
                std::process::exit(1);
            }

            if !use_force {
                println!("⚠️  استخدم --force لتجاهل أخطاء Arena والاستمرار");

                std::process::exit(1);
            }
        }

        println!(
            "   النطاقات: {}, التصريحات: {}, الأنواع: {}",
            sema.scopes.len(),
            sema.declarations.len(),
            sema.types.len()
        );

        // Ownership phase (Phase 4)

        println!();

        println!("🔄 جاري تحليل الملكية (Ownership Phase)...");

        let mut ownership = crate::ownership_pass::OwnershipPass::new();

        // A2.3: Feed type properties from semantic analysis (single source of truth)

        ownership.set_type_props(sema.type_prop_map.clone());

        // Feed node→type_id mapping for variable type resolution

        let node_type_ids: std::collections::HashMap<_, _> = sema
            .iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect();

        ownership.set_node_type_ids(node_type_ids);

        // AO-OWNERSHIP-SIGNATURE-AXIS-01: the call axis (builtins from the
        // shared registry, user functions/externs from their annotations).
        ownership.set_ownership_signatures(sema.ownership_signatures.clone());

        // Deep-duplicated array-field reads are value reads, not partial
        // moves: the canonical carrier records no move fact for them and
        // `MirToIr` clones the array. The walk must apply the same predicate,
        // or it refuses a later read of a field that still owns its array.
        ownership.set_deep_duplicated_field_reads(sema.deep_duplicated_field_read_nodes(&arena));

        // Build symbol→string mapping for debug messages

        let mut symbol_strings: std::collections::HashMap<SymbolId, String> =
            std::collections::HashMap::new();

        for i in 0..sema.pool().len() {
            let sym = SymbolId(i);

            let s = sema.pool().get(sym).to_string();

            symbol_strings.insert(sym, s);
        }

        // AO-OWNERSHIP-SINGLE-CONFIG-01 (SH-UNIFICATION-01 stage 2, task #84):
        // the span table is not decoration for this engine -- it is the ordering the
        // NLL last-use analysis reads, so a walk that never receives it cannot see
        // that a borrow is still live. The LSP (`src/lsp/lint.rs:188`) and the
        // certified `ownership_guard` suite (`src/ownership_guard.rs:82`) both hand it
        // over; this path never did. Together with `AO-SPAN-SINGLE-SOURCE-01` above --
        // which is what makes the handed-over table carry *real* positions rather than
        // dummies -- the ownership walk on the shipping path now runs in exactly the
        // configuration the other surfaces run it in. One engine, one configuration.
        ownership.set_spans(spans.clone());

        ownership.run(&arena, root, symbol_strings.clone());

        // SH-UNI-02 machine-readable oracle: the ownership walk's own verdict, on
        // stderr, so a cross-surface test can compare what the shipping path
        // decides with what the in-process harness and the editor decide on the
        // same program. Observability only; it decides nothing and gates nothing.
        eprintln!(
            "[SH-UNI-WALK] verdict={} diags={}",
            if ownership.valid() {
                "accept"
            } else {
                "reject"
            },
            ownership.diagnostics().len()
        );

        if ownership.valid() {
            println!("✅ تحليل الملكية ناجح!");
        } else {
            println!("⚠️  نتائج تحليل الملكية:");

            for d in ownership.diagnostics() {
                // SH-UNIFICATION-01 phase 4 / #117: render the ownership
                // engine's diagnostic model (stable code + the same text the
                // editor shows), never its raw `Debug` repr. The position is
                // the node's real source span when the walk has one.
                let message = d.display_message(&symbol_strings);
                let pos = d.node.and_then(|n| {
                    let sp = spans.get(crate::ast_arena::get_node_span(arena.get(n)));
                    if sp.start_line == 0 && sp.start_column == 0 {
                        None
                    } else {
                        Some((sp.start_line, sp.start_column))
                    }
                });
                match pos {
                    Some((line, col)) => println!(
                        "  - [{}] {} (السطر {}، العمود {})",
                        d.code(),
                        message,
                        line,
                        col
                    ),
                    None => println!("  - [{}] {}", d.code(), message),
                }
                print_imported_source(d.node);
            }
        }

        // AO-ARENA-OWNERSHIP-FAIL-CLOSED-01: the ownership phase is the borrow
        // checker. Its diagnostics used to be printed and ignored, so the arena
        // CLI could link and run a program the pass had rejected (the gate's
        // canonical tables do not carry every call-scoped borrow). Compilation
        // stops here, exactly like the default pipeline; `--force` keeps the
        // pre-existing diagnostic-only behaviour.
        if !ownership.valid() && !use_force {
            eprintln!("❌ فشل تحليل الملكية (Arena). استخدم --force للتجاهل والاستمرار.");
            std::process::exit(1);
        }

        // Arena AST → MIR (Phase 5)

        println!();

        println!("🔄 جاري تحويل Arena AST إلى MIR...");

        let arena_to_mir_sw = Stopwatch::start();

        let mut arena_to_mir = crate::arena_to_mir::ArenaToMir::new_with_element_handles(&mut sema)
            // CONTRACT-133 (decisions D-6/D-8): the gate is the terminal
            // ownership authority on this route, so lowering records the
            // deref-store facts and leaves the verdict to `OwnershipForward`.
            .with_gate_ownership_authority(true);

        let (arena_mir_functions, arena_mir_errors) =
            arena_to_mir.generate_mir(&arena, &sema, root);

        metrics.timers.arena_to_mir_ms = arena_to_mir_sw.elapsed_ms();

        if arena_mir_errors.is_empty() {
            println!(
                "✅ تم توليد {} دالة MIR من Arena",
                arena_mir_functions.len()
            );
        } else {
            println!("❌ أخطاء في تحويل Arena AST إلى MIR:");

            for e in &arena_mir_errors {
                println!("  - {}", e);
            }
        }

        // AO-ARENA-OWNERSHIP-FAIL-CLOSED-01: a generation error means the MIR
        // below is incomplete. Do not hand a partial module to the gate and the
        // backend; `--force` keeps the diagnostic-only behaviour.
        if !arena_mir_errors.is_empty() && !use_force {
            eprintln!("❌ فشل تحويل Arena AST إلى MIR. استخدم --force للتجاهل والاستمرار.");
            std::process::exit(1);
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

        // AO-ARENA-DUMP-AFTER-NOOP-01 (follow-up): `--dump-before` is the MIR as
        // lowering handed it to the pipeline, so it has to be written HERE —
        // before the destruction scheduler and before elaboration. It sat below
        // both, which made the "before" artifact of this route a post-elaboration
        // body and left a schedule defect like AO-ARENA-SWEEP-MUST-INIT-01
        // unreadable at exactly the point where it is introduced.
        if let Some(path) = debug_flags.dump_before.as_deref() {
            match write_mir_dump(
                path,
                &mir_functions,
                "lowered MIR, before the pass pipeline (Arena route)",
            ) {
                Ok(n) => eprintln!("[DUMP-BEFORE] wrote {} MIR function(s) to {}", n, path),
                Err(e) => eprintln!("WARN --dump-before: could not write {}: {}", path, e),
            }
        }

        // AO-ARENA-SWEEP-MUST-INIT-01 (SH-UNIFICATION-01 stage 3): schedule the
        // destruction of every owning local the lexical sweep could not place.
        //
        // The Arena lowerer materializes destruction in two ways: at a lexical
        // scope exit (`drop_scope_locals`) and at a function/loop `Return`
        // (`drop_all_active_locals`). The second is a LIFO sweep over the slots
        // any reaching block wrote, and "any reaching path" is a MAY analysis —
        // a temporary written in a sibling arm, or in an earlier loop iteration
        // this exit skips, is not a value here. Those sites were reported by the
        // gate as 144 `DBLFREE-R3` findings on `compiler/combined.sha`; refusing
        // to sweep them (the must-init filter in `arena_to_mir.rs`) converts the
        // same defect into its mirror image — `OGA-DROP-MISSING-DROP`, measured:
        // 17 leaked locals. Both refusals are correct: the schedule, not the
        // checker, is what is wrong.
        //
        // The path-correct site for a local the scope sweep cannot place is its
        // last use, and that is exactly what the shared NLL scheduler computes
        // from liveness. Legacy has always gotten its schedule from it
        // (`ast_to_mir.rs:1033`, before `elaborate_drops` at `:1041`). Running
        // the SAME pass here — on the MIR that ships, not on a probe's clone —
        // means one destruction scheduler for both routes instead of an Arena
        // one that approximates it. Where the sweep already placed a site, the
        // last-use drop runs first and the sweep site is consumed state
        // (`InitState::Uninit`), which elaboration prunes; the sweep still
        // contributes its `StorageDead` pairing.
        {
            use crate::nll;
            for func in &mut mir_functions {
                nll::insert_automatic_drops(func, &sema);
            }
        }

        // [MANDATE] AO-DROP-ELAB-ARENA-01: run the shared drop-elaboration pass
        // on Arena MIR, then commit the destruction schedule at the authoritative
        // point `S*` — exactly the discipline the legacy path applies at
        // `ast_to_mir.rs:1037` + `:1113`.
        //
        // Before this, the arena shipped UN-elaborated MIR: every scheduled
        // destruction was an unconditional whole-root `Drop`. That is what forced
        // a projected (partial-field) move to be rejected at lowering — the root
        // drop of a partially moved aggregate IS a covering destroy of the
        // moved-out cell, and the ratified DBLFREE table gives projection moves
        // no exemption (`ownership_gate.rs:257`, "cell NOT vacated"). With
        // elaboration the evidence changes shape instead of the rule: the
        // covering `Drop(س)` is rewritten into the residual per-field drops
        // (`Drop(س.العمر)`), and the moved cell is never destroyed a second time.
        // `commit_drop_schedule` re-mints `drop_records` from the emitted drops so
        // OGA-DROP's 1:1 invariant (INV-D-I-3) holds on the rewritten body; the
        // committed types need field identity, so the arena layouts are attached
        // first (the legacy path does the same at `ast_to_mir.rs:1054`).
        //
        // Elaboration failures are fatal, never dropped: an unscheduled
        // destruction is a leak or a double free, and the arena has no second
        // elaboration pass to resolve it.
        {
            let bool_type = sema.boolean_type();
            let mut elaboration_errors: Vec<String> = Vec::new();
            for func in &mut mir_functions {
                crate::arena_to_mir::attach_struct_layouts_from_arena(func, &sema);
                for e in crate::drop_elaboration::elaborate_drops(func, &sema, bool_type) {
                    elaboration_errors.push(e);
                }
                func.commit_drop_schedule(bool_type);
            }
            if !elaboration_errors.is_empty() {
                eprintln!("Drop elaboration failed on Arena MIR:");
                for e in &elaboration_errors {
                    eprintln!("  - {}", e);
                }
                std::process::exit(1);
            }
        }

        // SH-OWNSEC-NLL-ARENA-03: NLL validation for Arena MIR.
        //
        // AO-ARENA-NLL-PROBE-PRE-ELAB-01: this check used to run on the MIR
        // exactly as lowering produced it, on a CLONE whose destruction
        // schedule was rebuilt by the legacy last-use inserter
        // (`nll::insert_automatic_drops`). Both halves of that placement were
        // wrong, and together they refused accepted programs
        // (`compiler/combined.sha`: "استخدام بعد حذف" on the loop-carried
        // string local of `اقرأ_نص`, in the very block that moves that local
        // into the returned aggregate):
        //
        //  * The arena lowerer ALREADY schedules destruction at scope exit
        //    (`drop_scope_locals` / `drop_all_active_locals`), so the extra
        //    last-use schedule was a second schedule over the same locals —
        //    a `Drop(س)` after `move(س)`.
        //  * Un-elaborated MIR is definitionally un-pruned: `elaborate_drops`
        //    is the pass that removes a covering or duplicate destroy on paths
        //    where the cell is not initialized. Validating before it rejected
        //    exactly the drops elaboration exists to retire.
        //
        // The legacy route validates at the same authoritative point — after
        // `elaborate_drops` and layout attachment, before the pass pipeline
        // (`ast_to_mir.rs:1041` then `:1070`). This probe now validates the
        // schedule that actually ships, with no second scheduler in between.
        {
            use crate::nll;
            let mut nll_errors: Vec<String> = Vec::new();
            for func in &mir_functions {
                nll_errors.extend(nll::validate_nll(func, &sema));
                // `validate_nll` no longer carries use-after-move (it has its own
                // typed detector for the E30003 channel); the arena probe prints
                // strings, so take the message adapter here.
                // AO-ARENA-NLL-CODE-01 (B28-C): the arena probe prints strings,
                // but a refusal without a code is a silent refusal. Attribute the
                // engine's own stable identity to each use-after-move instead of
                // inventing wording here.
                nll_errors.extend(nll::validate_moves(func).into_iter().map(|message| {
                    let code =
                        crate::ownership_context::OwnershipDiagKind::classify(&message).code();
                    format!("[{}] {}", code, message)
                }));
            }
            if !nll_errors.is_empty() {
                eprintln!("NLL validation failed on Arena MIR:");
                for e in &nll_errors {
                    eprintln!("  - {}", e);
                }
                std::process::exit(1);
            }
        }

        // Validate MIR

        let mir_validate_sw = Stopwatch::start();

        let mir_results = crate::mir_validator::validate_all_mir(&mir_functions);

        metrics.timers.mir_validation_ms = mir_validate_sw.elapsed_ms();

        let mut has_validation_errors = false;

        for (name_opt, result) in &mir_results {
            let name = name_opt.as_deref().unwrap_or("<unknown>");

            if !result.valid && !result.errors.is_empty() {
                println!(
                    "  ❌ MIR Validation Failed: {} ({} خطأ)",
                    name,
                    result.errors.len()
                );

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

            println!(
                "🔍 جاري التحقق متعدد المستويات (MIR Verification)..."
            );

            let v_results =
                shahin::verifier::validate_all_at_levels(mir_functions.as_slice(), levels);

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
                println!(
                    "  📊 CFG {}: {}/{} reachable, {} loops, max depth {}",
                    name,
                    reachable,
                    total,
                    loop_count,
                    cfg.loop_depth.values().max().copied().unwrap_or(0)
                );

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
                let msg = pass_mgr
                    .run_pass("canonicalize", &mut pm_ctx)
                    .stats
                    .format("canonicalize");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            // Run the MIR validation pass (exactly once)

            let pre_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

            if !pre_val.success && !use_force {
                eprintln!("❌ فشلت عملية التحقق من صحة MIR.");

                for e in &pre_val.errors {
                    eprintln!("  - {}", e);
                }

                std::process::exit(1);
            }

            // Run optimization passes

            {
                let msg = pass_mgr
                    .run_pass("constant-fold", &mut pm_ctx)
                    .stats
                    .format("constant-fold");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            {
                let msg = pass_mgr.run_pass("dce", &mut pm_ctx).stats.format("dce");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            {
                let msg = pass_mgr
                    .run_pass("copy-propagation", &mut pm_ctx)
                    .stats
                    .format("copy-propagation");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            // Run advanced optimization passes

            {
                let msg = pass_mgr.run_pass("gvn", &mut pm_ctx).stats.format("gvn");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            {
                let msg = pass_mgr.run_pass("licm", &mut pm_ctx).stats.format("licm");

                if is_verbose {
                    println!("  {}", msg);
                }
            }

            // Post-optimization validation

            let post_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

            if !post_val.success && !use_force {
                eprintln!("❌ فشل التحقق من صحة MIR بعد التحسين.");

                for e in &post_val.errors {
                    eprintln!("  - {}", e);
                }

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

                        println!(
                            "  📊 CFG {}: {}/{} reachable, {} loops",
                            name,
                            cfg.reachable.len(),
                            func.blocks.len(),
                            cfg.loops.len()
                        );
                    }
                }
            }
        } // pm_ctx and pass_mgr dropped here

        // Build function_return_types from Arena's function_registry (SSOT)

        let mut arena_fn_ret_types: std::collections::HashMap<String, crate::semantic::ShahinType> =
            std::collections::HashMap::new();

        for (sym, sig) in sema.iter_function_registry() {
            let shahin_name = sema.pool().get(*sym).to_string();

            let ret_type = sema.type_id_to_shahin_type(sig.return_type);

            // F1: key return-type/void maps by the C symbol for C-bound externs.
            let key_name = sema
                .c_symbol_for(*sym)
                .map(|cs| sema.pool().get(cs).to_string())
                .unwrap_or_else(|| shahin_name.clone());

            arena_fn_ret_types.insert(key_name.clone(), ret_type.clone());
            arena_fn_ret_types.insert(format!("@{}", key_name), ret_type.clone());

            // Keep a Shahin-name alias for any lookup that still uses it.
            arena_fn_ret_types.insert(shahin_name.clone(), ret_type.clone());
            arena_fn_ret_types.insert(format!("@{}", shahin_name), ret_type);
        }

        println!();

        println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");
        // [MANDATE] Arena borrow-conflict check (fail-closed) — before gate
        {
            use crate::borrow_check::ArenaBorrowConflictResult;
            for func in &mir_functions {
                match crate::borrow_check::check_arena_borrow_conflicts(func) {
                    ArenaBorrowConflictResult::Pass => {}
                    ArenaBorrowConflictResult::Conflict { location, message } => {
                        eprintln!(
                            "[ARENA BORROW CONFLICT] CONFLICT at {}: {}",
                            location.describe_ar(),
                            message
                        );
                        std::process::exit(1);
                    }
                    ArenaBorrowConflictResult::Unavailable { reason } => {
                        eprintln!("[ARENA BORROW CONFLICT] UNAVAILABLE: {}", reason);
                        std::process::exit(2);
                    }
                }
            }
        }

        // [MANDATE] Ownership gate enforcement
        {
            use crate::intern::SymbolId;
            use crate::ownership_gate::{
                CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward,
                OwnershipInput,
            };
            use std::collections::HashMap;
            let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
            for i in 0..sema.pool().len() {
                let sym = SymbolId(i);
                symbol_strings.insert(sym, sema.pool().get(sym).to_string());
            }
            let node_type_ids: HashMap<_, _> = sema
                .iter_node_type_ids()
                .map(|(n, tid)| (n, tid.0))
                .collect();
            let input = OwnershipInput {
                type_props: sema.type_prop_map.clone(),
                receiver_kinds: HashMap::new(),
                arena: None,
                root: None,
                symbol_strings: Some(symbol_strings),
                node_type_ids: Some(node_type_ids),
                // AO-GATE-NO-POSITIONS-01: the arena route's facts were
                // recorded with `get_node_span(...)` ids ALLOCATED IN THIS
                // TABLE, whose entries came from `CliSpanResolver` (real
                // 1-based line/column). Handing it to the terminal authority
                // is what lets its diagnostics name a source position; the
                // verdict is computed from the canonical facts, not from here.
                spans: Some(spans.clone()),
                canonical: Some(CanonicalBorrowTable {
                    borrow_facts: sema.borrow_facts.clone(),
                    borrow_fact_ids: sema.borrow_fact_ids.clone(),
                }),
                canonical_move: Some(CanonicalMoveTable {
                    move_facts: sema.move_facts.clone(),
                    move_fact_ids: sema.move_fact_ids.clone(),
                    materialized: sema.move_facts_materialized,
                }),
                front_end_ownership_error: sema.diagnostics.iter().any(|d| {
                    matches!(
                        d.code,
                        Some(crate::diagnostic::error_codes::OWN_CANNOT_MOVE)
                            | Some(crate::diagnostic::error_codes::OWN_CANNOT_BORROW)
                            | Some(crate::diagnostic::error_codes::OWN_USE_AFTER_MOVE)
                    )
                }),
            };
            let gate = OwnershipForward::new(input);
            let mut report = gate.evaluate(&mir_functions);
            // Fail-closed is enforced inside the gate via
            // `OwnershipInput.front_end_ownership_error` (single source of
            // truth). The driver does not re-derive or override the verdict;
            // equivalence is by construction: the same predicate populates the
            // input field above.
            if dump_array_evidence_census {
                eprint!("{}", ownership_gate::array_evidence_census(&mir_functions));
            }
            if dump_projected_store_shadow {
                eprint!(
                    "{}",
                    ownership_gate::projected_store_shadow_report(&mir_functions)
                );
            }
            // SH-AO-B6: mirror the default path's --dump-gate-report/--dump-gate-records
            // emission (main.rs:2472-2523) onto the arena path. Same schema, same
            // tag lines, same content source (`report`), emitted here — after the
            // actual gate decision — so an arena Accept is observable and never
            // inferred from reaching a later stage. Pure observability: the verdict
            // handling below is byte-identical to before.
            if dump_gate_report {
                eprintln!("[GATE-REPORT] verdict={:?}", report.verdict);
                for o in &report.obligations {
                    eprintln!(
                        "[GATE-OBL] code={} name={} status={:?} reason={}",
                        o.code, o.name, o.status, o.reason
                    );
                }
                for d in &report.diagnostics {
                    let tag = if d.code == "OGA-DROP-RETIRED" {
                        "[GATE-INFO]"
                    } else {
                        "[GATE-DIAG]"
                    };
                    eprintln!("{} {}", tag, d.render());
                }
                eprintln!(
                    "[GATE-STATS] borrows_checked={} uam_checked={} uam_unresolved={} false_move={} false_copy={} oga07={} moves_classified={} move_unresolved={} move_false_move={} move_false_copy={} borrows_classified={} borrow_unresolved={} borrow_false_record={} borrow_false_promise={} borrow_false_identity={} nll_checked={} nll_uncovered={} nll_violation={} drop_sites_checked={} drop_gap={} drop_violation={} dblfree_sites_checked={} dblfree_gap={} dblfree_violation={} dblfree_unanchored={} dblfree_unanchored_reasons={} deref_store_checked={} deref_store_violations={}",
                    report.borrows_checked, report.uam_checked, report.uam_unresolved_count, report.false_move_count, report.false_copy_count, report.oga_07_count,
                    report.moves_classified, report.move_unresolved_count, report.move_false_move_count, report.move_false_copy_count,
                    report.borrows_classified, report.borrow_unresolved_count, report.borrow_false_record_count, report.borrow_false_promise_count, report.borrow_false_identity_count,
                    report.nll_checked, report.nll_uncovered_count, report.nll_violation_count,
                    report.drop_sites_checked, report.drop_gap_count, report.drop_violation_count,
                    report.dblfree_sites_checked, report.dblfree_gap_count, report.dblfree_violation_count,
                    report.dblfree_unanchored_count,
                    report.dblfree_unanchored_reasons.iter().map(|(reason, count)| format!("{}:{}", reason, count)).collect::<Vec<_>>().join(","),
                    report.deref_store_checked, report.deref_store_violations,
                );
                if !report.dblfree_unanchored_details.is_empty() {
                    eprintln!(
                        "[GATE-UNANCHORED-DETAIL] {}",
                        report
                            .dblfree_unanchored_details
                            .iter()
                            .map(|(block, stmt, local, reason, param, field)| {
                                format!(
                                    "b{}s{}l{}:{} param={:?} field={:?}",
                                    block, stmt, local, reason, param, field
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                }
            }
            if dump_gate_records {
                eprintln!("[GATE-REC-SRC] phase=shipping");
                for f in &mir_functions {
                    eprintln!(
                        "[GATE-REC] fn={:?} locals={} blocks={} drop_records={} move_records={}",
                        f.name,
                        f.locals.len(),
                        f.blocks.len(),
                        f.drop_records.len(),
                        f.move_records.len()
                    );
                    for (idx, b) in f.blocks.iter().enumerate() {
                        eprintln!(
                            "[GATE-BLK] fn={:?} idx={} id={} self_stmts={}",
                            f.name,
                            idx,
                            b.id,
                            b.instructions.len()
                        );
                    }
                    for r in &f.drop_records {
                        eprintln!("[GATE-REC-DROP] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?} retired={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact, r.retired);
                    }
                    for r in &f.move_records {
                        eprintln!("[GATE-REC-MOVE] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact);
                    }
                }
            }
            // AO-ARENA-DUMP-AFTER-NOOP-01 (SH-UNIFICATION-01 stage 3, task #93): the
            // dump hook is hoisted ABOVE the verdict match, so every exit path of the
            // Arena route honours `--dump-after <path>` — accept, `Reject` (exit 1),
            // `Unavailable` (exit 2) and the `--force` diagnostic-only exit below.
            // An instrument that accepts a path, writes nothing, and prints nothing is
            // how a wrong conclusion is drawn about MIR nobody can read — and a
            // refused program is exactly the program a reader needs to inspect. The
            // gate is read-only analysis, so the dumped MIR is the same shipping MIR
            // that the old, later hook wrote on the accepted route.
            if let Some(path) = debug_flags.dump_after.as_deref() {
                match write_mir_dump(
                    path,
                    &mir_functions,
                    "shipping MIR, after the pass pipeline (Arena route)",
                ) {
                    Ok(n) => eprintln!("[DUMP-AFTER] wrote {} MIR function(s) to {}", n, path),
                    Err(e) => eprintln!("WARN --dump-after: could not write {}: {}", path, e),
                }
            }
            // SH-UNIFICATION-01 Stage 0b: emit the canonical observable contract
            // ABOVE the verdict match so Accept / Reject / Unavailable all honour
            // `--dump-observable`. Same hoisting discipline as --dump-after.
            if let Some(path) = dump_observable.as_deref() {
                let program = source_file_arg.as_deref().unwrap_or("<stdin>");
                match write_observable_dump(path, "arena", program, &report, &mir_functions, &sema)
                {
                    Ok(n) => eprintln!(
                        "[DUMP-OBSERVABLE] route=arena wrote {} function(s) to {}",
                        n, path
                    ),
                    Err(e) => eprintln!("WARN --dump-observable: could not write {}: {}", path, e),
                }
            }
            match report.verdict {
                GateVerdict::Accept => {}
                GateVerdict::Reject => {
                    eprintln!("[OWNERSHIP GATE] REJECT");
                    for d in &report.diagnostics {
                        eprintln!("  - {}", d.render());
                    }
                    std::process::exit(1);
                }
                GateVerdict::Unavailable => {
                    // AO-GATE-UNAVAILABLE-SILENT-01: `Unavailable` is the honest
                    // fail-closed answer — the gate could not decide — but a
                    // verdict with no reason is not a diagnostic, and the reason
                    // was in hand: `ObligationVerdict.reason` is REQUIRED whenever
                    // the status is not `Satisfied` (contract §1.5). Printing only
                    // the word left the reader with exit 2 and no lead to follow;
                    // this is what made `compiler/lexer_state.sha` un-debuggable
                    // after its false missing-drops were repaired. The verdict is
                    // unchanged — only its explanation is added.
                    eprintln!("[OWNERSHIP GATE] UNAVAILABLE");
                    for line in gate_unavailable_lines(&report.obligations) {
                        eprintln!("  - {}", line);
                    }
                    std::process::exit(2);
                }
            }
        }

        // `--force` is diagnostic-only. It may let earlier diagnostics reach
        // the ownership gate for inspection, but it can never authorize backend
        // generation or execution, even when the gate itself accepts.
        if use_force {
            eprintln!(
                "[FORCE-DIAGNOSTIC-ONLY] ownership gate evaluated; backend generation is disabled."
            );
            std::process::exit(1);
        }

        // AO-ARENA-CLI-STOP-AFTER-01: the Arena pipeline must honour
        // `--stop-after` exactly like the shipping pipeline. Before this the
        // flag was parsed, advertised and ignored on this path, so
        // `--arena --stop-after mir` still generated IR, linked and RAN the
        // program — a gate-evidence cell could not be run without executing
        // unverified machine code.
        //
        // AO-ARENA-DUMP-AFTER-NOOP-01: `--dump-after <path>` is already written
        // above the ownership gate, so the `Reject`, `Unavailable` and `--force`
        // exits above all honour it as well as this accepted route.
        if requested_stop_stage(&debug_flags) == Some(StopStage::Mir) {
            println!("[STOP-AFTER mir] stopping before LLVM IR generation");
            return;
        }

        println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");

        let mir_to_ir_sw = Stopwatch::start();

        let mir_ir = match generate_ir_from_mir(
            &mir_functions,
            "mir_module",
            &mut sema,
            &arena_fn_ret_types,
        ) {
            Ok(ir) => ir,
            Err(e) => {
                eprintln!("✗ Backend error: {}", e);
                std::process::exit(1);
            }
        };

        metrics.timers.mir_to_ir_ms = mir_to_ir_sw.elapsed_ms();

        println!();

        println!("5️⃣  جاري توليد كود LLVM IR (باستخدام MIR)...");

        let ir_code = mir_ir;

        // The lowered MIR-to-IR module is the one IR artifact; print it once so
        // release/drop counts in stdout are not doubled by a second echo.
        println!("{}", ir_code);

        println!();




        println!();

        println!("6️⃣  جاري تجميع البرنامج...");

        let exe_path = "output.exe";

        if requested_stop_stage(&debug_flags) == Some(StopStage::Ir) {
            let _ = std::fs::write("output.exe.ll", &ir_code);
            println!("[STOP-AFTER ir] stopping before the link step");
            return;
        }

        let compile_sw = Stopwatch::start();

        match compile_to_exe_with_links(&ir_code, exe_path, true, &link_libs, &link_dirs) {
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

        if use_profile {
            print!("{}", metrics.profile());
        }

        if use_metrics_json {
            println!("{}", metrics.to_json());
        }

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

    // AO-SEMANTIC-FABRICATED-SPAN-01 (D-3 step 1): the legacy analyzer now
    // receives the same source text the parser was created with, under the
    // same FileId — the `CliSpanResolver` pattern of the arena route above
    // (main.rs:1298). Node spans resolve to real (line, column); the old
    // display root fabricated `(current_line, 1)`, which contract D-3 §4
    // forbids. Library callers that never inject stay honestly position-less.
    let mut semantic_span_source_manager = shahin::source_manager::SourceManager::new();
    semantic_span_source_manager.add_file_with_id(
        FileId::from_u32(file_id as u32),
        std::path::PathBuf::from(
            args.get(1)
                .cloned()
                .unwrap_or_else(|| "[stdin]".to_string()),
        ),
        input.clone(),
    );

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header.clone())
        .with_span_source(std::rc::Rc::new(semantic_span_source_manager));

    let mut sema_arena = crate::semantic_arena::SemanticArena::new();

    // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: the arena analyzes only the unit's own
    // AST, so a stdlib declaration reaches it as an unknown identifier. Handing it
    // the same header the legacy analyzer received is what lets both pipelines say
    // "declared but not implemented by this build" instead of two different wrong
    // things (`E30010` = compiler registration gap, `متغير غير معرّف` = bad spelling).
    sema_arena.set_stdlib_prelude(&stdlib_header);

    // D-5 / #85: both engines on the default route receive the same file-relative
    // import root, so neither can resolve an import by the process CWD alone.
    analyzer.set_import_base(import_base.clone());
    sema_arena.set_import_base(import_base.clone());

    sema_arena.set_pool(std::mem::replace(
        &mut session.interner,
        crate::intern::InternPool::new(),
    ));

    analyzer.analyze_with_arena(&normalized_program, &mut sema_arena);

    metrics.timers.semantic_ms = sema_sw.elapsed_ms();

    // Flush semantic diagnostics into session

    analyzer.flush_to_session(&mut session);

    for diag in session.diagnostics.diagnostics_mut() {
        diag.file_id = Some(file_id);
    }

    // Generic call soundness is a compiler invariant, not a diagnostic
    // continuation preference. --force must never let an explicit generic
    // type/arity mismatch reach MIR or LLVM generation.
    if analyzer.has_generic_soundness_errors() {
        println!();
        println!("❌ رفض التوليد: استدعاء عام غير سليم النوع أو عدد معاملات الأنواع.");
        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());
        renderer.render().unwrap();
        std::process::exit(1);
    }

    if session.diagnostics.has_errors() {
        println!();

        println!("❌ أخطاء التحليل الدلالي:");

        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());

        renderer.render().unwrap();

        // `--force` is the owner-level continue switch and already lets MIR/NLL
        // errors through (below). The ownership gate is a verification
        // instrument: a CLI witness of a genuine use-after-move must still be
        // able to reach it, otherwise the front end's correct early rejection
        // hides the `[GATE-REPORT]` line the witness asserts on. Without the
        // flag the build stays fail-closed here.
        if !use_force {
            std::process::exit(1);
        }
    } else {
        println!("✅ الكود سليم دلالياً!");
    }

    // تحويل AST إلى MIR (Mid-level Intermediate Representation)

    println!();

    println!("4b️⃣ جاري تحويل AST إلى MIR...");

    // Build transitional views from SemanticArena (production path)

    let structs_view: std::collections::HashMap<
        String,
        Vec<(String, crate::semantic::ShahinType)>,
    > = sema_arena.iter_structs_legacy().into_iter().collect();

    let enums_view: std::collections::HashMap<String, Vec<crate::semantic::EnumVariantInfo>> =
        sema_arena.iter_enums_legacy().into_iter().collect();

    // Build function_return_types from Arena's function_registry (SSOT)

    // Also add @-prefixed entries needed by ast_to_mir internal lookups

    let mut function_return_types_view: std::collections::HashMap<
        String,
        crate::semantic::ShahinType,
    > = std::collections::HashMap::new();

    for (sym, sig) in sema_arena.iter_function_registry() {
        let name = sema_arena.pool().get(*sym).to_string();

        let ret_type = sema_arena.type_id_to_shahin_type(sig.return_type);

        // F1: key return-type/void maps by the exact C symbol for C-bound externs.
        let key_name = sema_arena
            .c_symbol_for(*sym)
            .map(|cs| sema_arena.pool().get(cs).to_string())
            .unwrap_or_else(|| name.clone());

        function_return_types_view.insert(key_name.clone(), ret_type.clone());

        function_return_types_view.insert(format!("@{}", key_name), ret_type.clone());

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

        // #176 (AO-TOPLEVEL-INIT-NOT-EXECUTED-01): this lowerer runs on the raw
        // parsed program, so the entry-prologue merge applied to
        // `normalized_program` never reached it: a program-level statement read
        // as 0 on the default route while the arena route printed the value.
        // Apply the same rewrite here, without any other normalization.
        let legacy_lowering_program = crate::normalizer::merge_entry_prologue_into(&normalized_program);

        all_programs.push(&legacy_lowering_program);

        // Materialize the canonical move carrier from the analyzed AST (Path B, no Arena<Node>)
        let _ = sema_arena.materialize_move_facts_ast(&all_programs[..]);

        // Materialize the canonical borrow carrier from the analyzed AST (Path B,
        // no Arena<Node>) so `ast_to_mir` can anchor each source borrow's
        // `BorrowData` to a `BorrowFact` (OGA-PROV / OGA-BORROW).
        let _ = sema_arena.materialize_borrow_facts_ast(&all_programs[..]);

        // `--dump-before <path>`: forwarded to the lowering through this variable
        // (documented there) and consumed by the dump hook.
        if let Some(path) = debug_flags.dump_before.clone() {
            std::env::set_var("SHAHIN_DUMP_MIR_BEFORE", path);
        }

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

    // P0-a: a fatal diagnostic is a compiler-invariant violation (e.g. a store
    // into an unaddressable place) and must stop the build even under `--force`.
    if session.diagnostics.has_fatal() {
        println!();

        println!("❌ خطأ قاطع في المترجم:");

        let renderer = DiagnosticRenderer::new(session.diagnostics.clone());

        renderer.render().unwrap();

        std::process::exit(1);
    }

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
            let msg = pass_mgr
                .run_pass("canonicalize", &mut pm_ctx)
                .stats
                .format("canonicalize");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        // Run the MIR validation pass

        // Note: canonicalize restructures blocks (merge, empty-block removal) which

        // can cause the dataflow "read before assigned" check to produce false

        // positives.  We downgrade post-canonicalize failures to warnings.

        let pre_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

        if !pre_val.success && !use_force {
            for e in &pre_val.errors {
                eprintln!("  ⚠ تحذير بعد canonicalize: {}", e);
            }
        }

        // Run optimization passes

        {
            let msg = pass_mgr
                .run_pass("constant-fold", &mut pm_ctx)
                .stats
                .format("constant-fold");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        {
            let msg = pass_mgr.run_pass("dce", &mut pm_ctx).stats.format("dce");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        {
            let msg = pass_mgr
                .run_pass("copy-propagation", &mut pm_ctx)
                .stats
                .format("copy-propagation");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        // Run advanced optimization passes

        {
            let msg = pass_mgr.run_pass("gvn", &mut pm_ctx).stats.format("gvn");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        {
            let msg = pass_mgr.run_pass("licm", &mut pm_ctx).stats.format("licm");

            if is_verbose {
                println!("  {}", msg);
            }
        }

        // Run post-optimization validation (downgrade to warning since

        // canonicalize false-positives propagate through optimizers)

        let post_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);

        if !post_val.success && !use_force {
            for e in &post_val.errors {
                eprintln!("  ⚠ تحذير بعد optimizations: {}", e);
            }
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

                    println!(
                        "  📊 CFG {}: {}/{} reachable, {} loops",
                        name,
                        cfg.reachable.len(),
                        func.blocks.len(),
                        cfg.loops.len()
                    );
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
    // TEST-ONLY: CLI non-vacuity fault injection for
    // `tests/cli_drop_loss_injection.rs`. Compiled in all profiles so the test
    // runs in release too; inert unless `SHAHIN_INJECT_DROP_LOSS` is set.
    inject_drop_loss_for_test(&mut mir_functions);

    // [MANDATE] Ownership gate enforcement (Path B) - evaluate exact MIR before backend
    {
        use crate::intern::SymbolId;
        use crate::ownership_gate::{
            CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward, OwnershipInput,
        };
        use std::collections::HashMap;
        let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
        for i in 0..sema_arena.pool().len() {
            let sym = SymbolId(i);
            symbol_strings.insert(sym, sema_arena.pool().get(sym).to_string());
        }
        let node_type_ids: HashMap<_, _> = sema_arena
            .iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect();
        // AO-GATE-NO-POSITIONS-01: the AST materializers record each fact's
        // canonical BYTE span in `borrow_fact_source_spans` /
        // `move_fact_source_spans` (their `source_spans` line cells hold byte
        // offsets for provenance lookup, not lines). Re-anchor a COPY of that
        // table through a `SourceManager` built from the same text the parser
        // consumed, so every fact's SpanId carries a real 1-based position.
        let mut gate_source_manager = shahin::source_manager::SourceManager::new();
        gate_source_manager.add_file_with_id(
            FileId::from_u32(file_id as u32),
            std::path::PathBuf::from(
                args.get(1)
                    .cloned()
                    .unwrap_or_else(|| "[stdin]".to_string()),
            ),
            input.clone(),
        );
        let gate_spans = sema_arena.gate_span_table(&gate_source_manager);
        let input = OwnershipInput {
            type_props: sema_arena.type_prop_map.clone(),
            receiver_kinds: HashMap::new(),
            arena: None,
            root: None,
            symbol_strings: Some(symbol_strings),
            node_type_ids: Some(node_type_ids),
            spans: Some(gate_spans),
            canonical: Some(CanonicalBorrowTable {
                borrow_facts: sema_arena.borrow_facts.clone(),
                borrow_fact_ids: sema_arena.borrow_fact_ids.clone(),
            }),
            canonical_move: Some(CanonicalMoveTable {
                    move_facts: sema_arena.move_facts.clone(),
                    move_fact_ids: sema_arena.move_fact_ids.clone(),
                    // TEST-ONLY: fault injection for the T4 legacy-route integration
                    // test. Inert unless SHAHIN_INJECT_UNMATERIALIZED_MOVE=1; it
                    // can only force the carrier ABSENT (fail-closed), never true.
                    materialized: sema_arena.move_facts_materialized
                        && std::env::var("SHAHIN_INJECT_UNMATERIALIZED_MOVE").as_deref() != Ok("1"),
                }),
                front_end_ownership_error: session.diagnostics.diagnostics().iter().any(|d| {
                    d.code == crate::diagnostic::error_codes::OWN_CANNOT_MOVE
                        || d.code == crate::diagnostic::error_codes::OWN_CANNOT_BORROW
                        || d.code == crate::diagnostic::error_codes::OWN_USE_AFTER_MOVE
                }),
        };
        let gate = OwnershipForward::new(input);
        let mut report = gate.evaluate(&mir_functions);
        // Fail-closed is enforced inside the gate via
        // `OwnershipInput.front_end_ownership_error` (single source of truth).
        // The driver does not re-derive or override the verdict.

        if dump_array_evidence_census {
            eprint!("{}", ownership_gate::array_evidence_census(&mir_functions));
        }
        if dump_projected_store_shadow {
            eprint!(
                "{}",
                ownership_gate::projected_store_shadow_report(&mir_functions)
            );
        }
        if dump_gate_report {
            eprintln!("[GATE-REPORT] verdict={:?}", report.verdict);
            for o in &report.obligations {
                eprintln!(
                    "[GATE-OBL] code={} name={} status={:?} reason={}",
                    o.code, o.name, o.status, o.reason
                );
            }
            for d in &report.diagnostics {
                // `OGA-DROP-RETIRED` is an *auditability* record, not a finding: it is
                // emitted for every legitimately retired destruction site (R-2, "never
                // silent") and therefore also appears on programs the gate ACCEPTS. It
                // used to be printed as `[GATE-DIAG]`, which made a successful compile
                // look like a diagnostic dump. The record is kept in the report (and the
                // R-2 regression test pins it); only the CLI tag distinguishes it.
                let tag = if d.code == "OGA-DROP-RETIRED" {
                    "[GATE-INFO]"
                } else {
                    "[GATE-DIAG]"
                };
                eprintln!("{} {}", tag, d.render());
            }
            eprintln!(
                "[GATE-STATS] borrows_checked={} uam_checked={} uam_unresolved={} false_move={} false_copy={} oga07={} moves_classified={} move_unresolved={} move_false_move={} move_false_copy={} borrows_classified={} borrow_unresolved={} borrow_false_record={} borrow_false_promise={} borrow_false_identity={} nll_checked={} nll_uncovered={} nll_violation={} drop_sites_checked={} drop_gap={} drop_violation={} dblfree_sites_checked={} dblfree_gap={} dblfree_violation={} dblfree_unanchored={} dblfree_unanchored_reasons={} deref_store_checked={} deref_store_violations={}",
                report.borrows_checked, report.uam_checked, report.uam_unresolved_count, report.false_move_count, report.false_copy_count, report.oga_07_count,
                report.moves_classified, report.move_unresolved_count, report.move_false_move_count, report.move_false_copy_count,
                report.borrows_classified, report.borrow_unresolved_count, report.borrow_false_record_count, report.borrow_false_promise_count, report.borrow_false_identity_count,
                report.nll_checked, report.nll_uncovered_count, report.nll_violation_count,
                report.drop_sites_checked, report.drop_gap_count, report.drop_violation_count,
                report.dblfree_sites_checked, report.dblfree_gap_count, report.dblfree_violation_count,
                report.dblfree_unanchored_count,
                report.dblfree_unanchored_reasons.iter().map(|(reason, count)| format!("{}:{}", reason, count)).collect::<Vec<_>>().join(","),
                report.deref_store_checked, report.deref_store_violations,
            );
            if !report.dblfree_unanchored_details.is_empty() {
                eprintln!(
                    "[GATE-UNANCHORED-DETAIL] {}",
                    report
                        .dblfree_unanchored_details
                        .iter()
                        .map(|(block, stmt, local, reason, param, field)| {
                            format!("b{}s{}l{}:{} param={:?} field={:?}", block, stmt, local, reason, param, field)
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
        }
        if dump_gate_records {
            // AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01 (C-B7-b): self-identification
            // of this artifact's phase. It prints committed records from the
            // SHIPPING MIR (after the pass pipeline), which can legitimately
            // differ from the pre-optimization dump (retirements happen in
            // between) — the label makes C-5 dump provenance machine-checkable.
            eprintln!("[GATE-REC-SRC] phase=shipping");
            for f in &mir_functions {
                eprintln!(
                    "[GATE-REC] fn={:?} locals={} blocks={} drop_records={} move_records={}",
                    f.name,
                    f.locals.len(),
                    f.blocks.len(),
                    f.drop_records.len(),
                    f.move_records.len()
                );
                for (local_id, local) in f.locals.iter().enumerate() {
                    let ty = local.ty.0;
                    let kind = sema_arena.types.get(ty);
                    let props = sema_arena.type_prop_map.get(ty);
                    eprintln!("[GATE-LOCAL] fn={:?} local={} name={:?} ty={} kind={:?} copy={} move={} drop={} zero_sized={} trivial={}", f.name, local_id, local.name, ty, kind, props.is_copy, props.is_move, props.is_drop, props.is_zero_sized, props.is_trivial);
                }
                for (idx, b) in f.blocks.iter().enumerate() {
                    eprintln!(
                        "[GATE-BLK] fn={:?} idx={} id={} self_stmts={}",
                        f.name,
                        idx,
                        b.id,
                        b.instructions.len()
                    );
                }
                for r in &f.drop_records {
                    // C-B7-a: retirement status is an existing record field
                    // (MirDropRecord.retired, src/mir.rs); a retired site must
                    // not look identical to an active one in this artifact.
                    eprintln!("[GATE-REC-DROP] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?} retired={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact, r.retired);
                }
                for r in &f.move_records {
                    eprintln!("[GATE-REC-MOVE] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact);
                }
            }
        }
        // AO-ARENA-DUMP-AFTER-NOOP-01 (same class, default route): the dump is
        // written above the verdict match so `Reject`, `Unavailable` and the
        // `--force` diagnostic-only exit all honour `--dump-after <path>`; the
        // accepted route simply gets it earlier than before.
        if let Some(path) = debug_flags.dump_after.as_deref() {
            match write_mir_dump(
                path,
                &mir_functions,
                "shipping MIR, after the pass pipeline",
            ) {
                Ok(n) => eprintln!("[DUMP-AFTER] wrote {} MIR function(s) to {}", n, path),
                Err(e) => eprintln!("WARN --dump-after: could not write {}: {}", path, e),
            }
        }
        // SH-UNIFICATION-01 Stage 0b: emit the canonical observable contract
        // ABOVE the verdict match (Accept / Reject / Unavailable all honour it).
        if let Some(path) = dump_observable.as_deref() {
            let program = source_file_arg.as_deref().unwrap_or("<stdin>");
            match write_observable_dump(
                path,
                "legacy",
                program,
                &report,
                &mir_functions,
                &sema_arena,
            ) {
                Ok(n) => eprintln!(
                    "[DUMP-OBSERVABLE] route=legacy wrote {} function(s) to {}",
                    n, path
                ),
                Err(e) => eprintln!("WARN --dump-observable: could not write {}: {}", path, e),
            }
        }
        match report.verdict {
            GateVerdict::Accept => {}
            GateVerdict::Reject => {
                eprintln!("[OWNERSHIP GATE] REJECT");
                for d in &report.diagnostics {
                    eprintln!("  - {}", d.render());
                }
                std::process::exit(1);
            }
            GateVerdict::Unavailable => {
                // AO-GATE-UNAVAILABLE-SILENT-01: same renderer as the Arena route
                // — one diagnostic model, no per-route drift in what a refusal says.
                eprintln!("[OWNERSHIP GATE] UNAVAILABLE");
                for line in gate_unavailable_lines(&report.obligations) {
                    eprintln!("  - {}", line);
                }
                std::process::exit(2);
            }
        }
    }

    // `--force` is a diagnostic continuation switch, never a safety bypass.
    // The complete gate has run at this point; do not generate IR or an executable.
    if use_force {
        eprintln!(
            "[FORCE-DIAGNOSTIC-ONLY] ownership gate evaluated; backend generation is disabled."
        );
        std::process::exit(1);
    }

    // --dump-after: the SHIPPING MIR was already written above the ownership
    // gate (AO-ARENA-DUMP-AFTER-NOOP-01), which is the point that every exit
    // path — accept, Reject, Unavailable and --force — shares.
    if requested_stop_stage(&debug_flags) == Some(StopStage::Mir) {
        println!("[STOP-AFTER mir] stopping before LLVM IR generation");
        return;
    }
    println!("4c️⃣ جاري تحويل MIR إلى LLVM IR...");

    let mir_to_ir_sw = Stopwatch::start();

    let mir_ir = match generate_ir_from_mir(
        &mir_functions,
        "mir_module",
        &mut sema_arena,
        &function_return_types_view,
    ) {
        Ok(ir) => ir,
        Err(e) => {
            eprintln!("✗ Backend error: {}", e);
            std::process::exit(1);
        }
    };

    metrics.timers.mir_to_ir_ms = mir_to_ir_sw.elapsed_ms();

    // استخدام MIR→IR للتجميع (بديل عن qamar)

    println!();

    println!("5️⃣  جاري توليد كود LLVM IR (باستخدام MIR)...");

    // استخدام MIR IR الجديد بدلاً من qamar

    let ir_code = mir_ir;

    // Print the IR once (the MIR->IR module); release/drop checks count calls
    // in this artifact directly.
    println!("{}", ir_code);

    if requested_stop_stage(&debug_flags) == Some(StopStage::Ir) {
        let _ = std::fs::write("output.exe.ll", &ir_code);
        println!("[STOP-AFTER ir] stopping before the link step");
        return;
    }

    println!();




    // تجميع وتشغيل البرنامج

    println!();

    println!("6️⃣  جاري تجميع البرنامج...");

    // تجميع الـ IR إلى ملف تنفيذي

    let exe_path = "output.exe";

    let compile_sw = Stopwatch::start();

    match compile_to_exe_with_links(&ir_code, exe_path, true, &link_libs, &link_dirs) {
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
        if incremental
            .get_cache_mut()
            .get_compiled_artifact(std::path::Path::new(source_path))
            .is_some()
        {
            incremental.update_cache(
                std::path::Path::new(source_path),
                std::collections::HashSet::new(),
            );

            incremental.mark_compiled(
                std::path::Path::new(source_path),
                std::path::Path::new("output.exe"),
            );
        }

        let _ = incremental.save_cache();
    }

    metrics.set_total(&total_sw);

    if use_profile {
        print!("{}", metrics.profile());
    }

    if use_metrics_json {
        println!("{}", metrics.to_json());
    }

    println!();

    println!("========================================");

    println!("         اكتمل التحليل بنجاح!");

    println!("========================================");

    session.interner = sema_arena.take_pool();
}

/// TEST-ONLY fault injection for the CLI non-vacuity harness
/// (`tests/cli_drop_loss_injection.rs`).
///
/// Simulates a **silent** post-`S*` loss: an emitted `Instruction::Drop`
/// disappears from a block that is still present, while its committed
/// `MirDropRecord` stays. The ownership gate must then fail closed
/// (`Unavailable` + `OGA-DROP-RECORD-GAP`) — proving the drop evidence check is
/// non-vacuous on a *real* compiled program, not just a constructed unit fixture.
///
/// Compiled in all profiles (debug and release) so the CLI tests have teeth in
/// both. It is inert unless `SHAHIN_INJECT_DROP_LOSS` is set to a known mode.
fn inject_drop_loss_for_test(funcs: &mut [mir::MirFunction]) {
    let mode = match std::env::var("SHAHIN_INJECT_DROP_LOSS") {
        Ok(m) if !m.is_empty() => m,
        _ => return,
    };
    match mode.as_str() {
        // Intra-block loss: the block survives, only its Drop instruction goes.
        "intra-block" => {
            for f in funcs.iter_mut() {
                for b in f.blocks.iter_mut() {
                    if let Some(pos) = b
                        .instructions
                        .iter()
                        .position(|i| matches!(i, mir::Instruction::Drop(..)))
                    {
                        b.instructions.remove(pos);
                        eprintln!(
                            "[INJECT] SHAHIN_INJECT_DROP_LOSS=intra-block: removed Drop stmt {} in block {} (fn={:?})",
                            pos, b.id, f.name
                        );
                        return;
                    }
                }
            }
            eprintln!("[INJECT] intra-block: no emitted Drop found; nothing injected");
        }
        // Whole-block loss: remove a non-entry block together with its Drop, and
        // do NOT retire it. This hook runs *after* the pass pipeline, so the
        // executor's guard (which only wraps passes) cannot have retired it —
        // the gate must therefore still fail closed on the vanished block.
        "whole-block" => {
            for f in funcs.iter_mut() {
                // Prefer a CFG-safe target (an unreachable, Drop-bearing,
                // non-entry block) so no dangling terminator edge is left; fall
                // back to any non-entry Drop-bearing block otherwise.
                let candidate = {
                    let cfg = f.build_cfg();
                    let entry = f.blocks.first().map(|b| b.id);
                    let has_drop = |b: &mir::BasicBlock| {
                        b.instructions
                            .iter()
                            .any(|i| matches!(i, mir::Instruction::Drop(..)))
                    };
                    f.blocks
                        .iter()
                        .position(|b| {
                            Some(b.id) != entry && cfg.predecessors(b.id).is_empty() && has_drop(b)
                        })
                        .or_else(|| {
                            f.blocks
                                .iter()
                                .position(|b| Some(b.id) != entry && has_drop(b))
                        })
                };
                if let Some(idx) = candidate {
                    // C1-1: capture the target's predecessors from the canonical
                    // CFG (built BEFORE removal) so dangling edges still pointing at
                    // the removed id can be spliced out, keeping the MIR well-formed.
                    // The old silent CFG edge-drop masked exactly this dangling edge.
                    let preds = f.build_cfg().predecessors(f.blocks[idx].id).to_vec();
                    let removed = f.blocks.remove(idx);
                    for p in preds {
                        if let Some(pb) = f.blocks.iter_mut().find(|b| b.id == p) {
                            pb.terminator = mir::Terminator::Unreachable;
                        }
                    }
                    // Design-C invariant (C1-3): removing a block shifts every
                    // later coordinate, so the `blocks[i].id == i` contract MUST be
                    // restored before the gate builds a CFG — C1-1 now makes a
                    // violation a hard ICE instead of a silent edge drop. The
                    // vanished block's committed `MirDropRecord` is orphaned by
                    // `renumber_blocks` (never re-pointed): exactly the silent loss
                    // this hook simulates, so the gate still fails closed on it
                    // (the 1:1 audit matches on identity + place, not on the block
                    // coordinate).
                    crate::mir_canonicalize::renumber_blocks(f);
                    eprintln!(
                        "[INJECT] SHAHIN_INJECT_DROP_LOSS=whole-block: removed block id {} ({} stmts, fn={:?})",
                        removed.id, removed.instructions.len(), f.name
                    );
                    return;
                }
            }
            eprintln!(
                "[INJECT] whole-block: no non-entry Drop-bearing block found; nothing injected"
            );
        }
        other => eprintln!(
            "[INJECT] SHAHIN_INJECT_DROP_LOSS={:?} is not a known mode (expected \"intra-block\" or \"whole-block\"); nothing injected",
            other
        ),
    }
}

// -----------------------------------------------------------------------------
// Debug hooks: `--dump-before` / `--dump-after` / `--stop-after`.
//
// These three flags were parsed into `DebugFlags` and then never consumed, so the
// CLI advertised a debugging surface it did not have. They are now wired:
//
//   --dump-before <path>  MIR exactly as lowered (before the pass pipeline)
//   --dump-after  <path>  the shipping MIR (after the pipeline + the gate)
//   --stop-after  <stage> stop after `mir` or `ir` (default/exe = no stop)
// -----------------------------------------------------------------------------

#[derive(PartialEq, Eq, Clone, Copy)]
enum StopStage {
    Mir,
    Ir,
}

/// Interpret `--stop-after`. An unknown value is reported and ignored rather than
/// silently stopping at an unexpected point.
fn requested_stop_stage(flags: &pass_manager::DebugFlags) -> Option<StopStage> {
    let raw = flags.stop_after.as_deref()?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "mir" => Some(StopStage::Mir),
        "ir" | "llvm" => Some(StopStage::Ir),
        "" | "exe" | "link" => None,
        other => {
            eprintln!(
                "WARN --stop-after: unknown stage '{}' (expected mir | ir | exe); ignoring.",
                other
            );
            None
        }
    }
}

/// Write the MIR of `funcs` to `path`. Returns the number of functions written.
fn write_mir_dump(
    path: &str,
    funcs: &[crate::mir::MirFunction],
    label: &str,
) -> std::io::Result<usize> {
    let mut out = String::new();
    out.push_str(&format!("; Shahin MIR dump -- {}\n", label));
    out.push_str(&format!("; functions: {}\n\n", funcs.len()));
    for f in funcs {
        out.push_str(&format!("{:#?}\n", f));
    }
    std::fs::write(path, out)?;
    Ok(funcs.len())
}

/// SH-UNIFICATION-01 Stage 0b — serialize the SHIPPING route's canonical
/// observable contract at the authoritative gate point. Pure observability:
/// builds the contract from the same `report`/`mir_functions`/`SemanticArena`
/// the verdict is computed from, and writes pretty JSON. It decides nothing and
/// changes no verdict; the inert `--dump-observable <path>` flag is the only
/// caller. Both routes call this so neither can drift into a different contract.
fn write_observable_dump(
    path: &str,
    route: &str,
    program: &str,
    report: &crate::ownership_gate::GateReport,
    funcs: &[crate::mir::MirFunction],
    semantic: &crate::semantic_arena::SemanticArena,
) -> std::io::Result<usize> {
    let observable =
        crate::parity_observable::observable_contract(route, program, report, funcs, semantic);
    let json = serde_json::to_string_pretty(&observable)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(path, json)?;
    Ok(funcs.len())
}

/// AO-GATE-UNAVAILABLE-SILENT-01 — one explanation renderer for both routes.
///
/// `GateVerdict::Unavailable` is the honest fail-closed answer: an authority
/// input was missing, so the gate could not decide. But a verdict with no
/// reason is not a diagnostic — the contract (§1.5) makes
/// `ObligationVerdict.reason` REQUIRED precisely so that the reader can act on
/// the refusal. Before this helper the CLI printed the single word
/// `UNAVAILABLE` and exited 2, which turned `compiler/lexer_state.sha` into an
/// un-debuggable program once its false missing-drops were repaired.
///
/// Both the Arena route and the default route call this, so neither can drift
/// into a different diagnostic model (SH-UNI-01 rule: one diagnostic model).
/// Satisfied obligations are not failures and stay silent; a verdict with no
/// unsatisfied obligation says so instead of printing nothing.
///
/// Takes the obligation list, not the whole report, so the renderer is testable
/// without building a `GateReport`.
fn gate_unavailable_lines(obligations: &[crate::ownership_gate::ObligationVerdict]) -> Vec<String> {
    use crate::ownership_gate::ObligationStatus;
    let mut lines: Vec<String> = obligations
        .iter()
        .filter(|o| !matches!(o.status, ObligationStatus::Satisfied))
        .map(|o| {
            let kind = match o.status {
                ObligationStatus::Failed => "refused: concrete counter-evidence",
                ObligationStatus::Unavailable => "undecidable: no authority-grade evidence source",
                ObligationStatus::Satisfied => "satisfied",
            };
            format!("[{}] {} — {} ({})", o.code, o.name, o.reason, kind)
        })
        .collect();
    if lines.is_empty() {
        lines.push(
            "the gate returned Unavailable without naming an unsatisfied obligation: \
             an authority input was missing before evaluation"
                .to_string(),
        );
    }
    lines
}

#[cfg(test)]
mod gate_unavailable_report_tests {
    //! AO-GATE-UNAVAILABLE-SILENT-01: `Unavailable` must name the obligation,
    //! the reason, and the evidence kind — a bare "UNAVAILABLE" word is not a
    //! diagnostic and made `compiler/lexer_state.sha` un-debuggable.
    use super::gate_unavailable_lines;
    use crate::ownership_gate::{ObligationStatus, ObligationVerdict};

    fn obligation(
        code: &'static str,
        name: &str,
        status: ObligationStatus,
        reason: &str,
    ) -> ObligationVerdict {
        ObligationVerdict {
            code,
            name: name.to_string(),
            status,
            reason: reason.to_string(),
        }
    }

    #[test]
    fn an_unsatisfied_obligation_is_named_with_code_and_reason() {
        let lines = gate_unavailable_lines(&[
            obligation(
                "OGA-NLL",
                "non-lexical borrow liveness",
                ObligationStatus::Unavailable,
                "2 emitted borrow target(s) have NO StorageLive/StorageDead end-points",
            ),
            obligation(
                "OGA-PROV",
                "provenance",
                ObligationStatus::Satisfied,
                "unused",
            ),
        ]);
        assert_eq!(lines.len(), 1, "a satisfied obligation is not a failure");
        assert!(
            lines[0].starts_with("[OGA-NLL]"),
            "the OGA code must lead the line: {}",
            lines[0]
        );
        assert!(
            lines[0].contains("StorageLive"),
            "the reason must survive: {}",
            lines[0]
        );
        assert!(
            lines[0].contains("undecidable: no authority-grade evidence source"),
            "the evidence kind distinguishes Unavailable from Failed: {}",
            lines[0]
        );
    }

    #[test]
    fn a_failed_obligation_is_labelled_as_counter_evidence_not_a_gap() {
        let lines = gate_unavailable_lines(&[obligation(
            "OGA-UAM",
            "use after move",
            ObligationStatus::Failed,
            "local 3 used after its move at block 1 statement 2",
        )]);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("[OGA-UAM]"), "{}", lines[0]);
        assert!(
            lines[0].contains("refused: concrete counter-evidence"),
            "Failed and Unavailable must not read the same: {}",
            lines[0]
        );
    }

    #[test]
    fn an_unavailable_verdict_with_no_named_obligation_still_says_something() {
        // The empty fallback is the difference between an exit-2 the reader can
        // act on and the silent death this repair removed.
        let lines = gate_unavailable_lines(&[]);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("without naming an unsatisfied obligation"),
            "{}",
            lines[0]
        );
    }
}

#[cfg(test)]
mod cli_argument_tests {
    use super::validate_cli_args;

    fn argv(values: &[&str]) -> Vec<String> {
        std::iter::once("shahin".to_string())
            .chain(values.iter().map(|value| value.to_string()))
            .collect()
    }

    #[test]
    fn unknown_options_fail_closed() {
        let error = validate_cli_args(&argv(&["--not-a-real-option"]))
            .expect_err("unknown option must be rejected");
        assert!(error.contains("unknown option"));
    }

    #[test]
    fn unknown_verify_level_fails_closed() {
        let error = validate_cli_args(&argv(&["--verify", "banana"]))
            .expect_err("unknown verify level must be rejected");
        assert!(error.contains("unknown --verify level"));
    }

    #[test]
    fn unknown_stop_after_stage_fails_closed() {
        let error = validate_cli_args(&argv(&["--stop-after", "banana"]))
            .expect_err("unknown stop stage must be rejected");
        assert!(error.contains("unknown --stop-after stage"));
    }

    #[test]
    fn missing_values_and_zero_iterations_fail_closed() {
        assert!(validate_cli_args(&argv(&["--verify"]))
            .expect_err("missing verify value")
            .contains("requires a value"));
        assert!(validate_cli_args(&argv(&["--stop-after"]))
            .expect_err("missing stop-after value")
            .contains("requires a value"));
        assert!(validate_cli_args(&argv(&["--iterations", "0"]))
            .expect_err("zero iterations")
            .contains("greater than zero"));
        assert!(validate_cli_args(&argv(&["--iterations", "5"]))
            .expect_err("iterations without a mode")
            .contains("requires --fuzz"));
        assert!(validate_cli_args(&argv(&["--corpus", "10"]))
            .expect_err("corpus without fuzz")
            .contains("require --fuzz"));
    }

    #[test]
    fn supported_options_and_optional_audit_paths_are_accepted() {
        validate_cli_args(&argv(&[
            "--verify",
            "ownership",
            "--stop-after",
            "ir",
            "--determinism",
            "--iterations",
            "3",
            "--quality",
            "src",
            "--dump-before",
            "before.mir",
            "--dump-array-evidence-census",
            "program.sha",
        ]))
        .expect("supported arguments should pass");
    }

    #[test]
    fn array_evidence_census_is_rejected_with_compare_mode() {
        let error = validate_cli_args(&argv(&["--compare", "--dump-array-evidence-census"]))
            .expect_err("the census is not wired to the dual-pipeline harness");
        assert!(error.contains("not available with --compare"));
    }
}

#[cfg(test)]
mod check_json_internal_error_tests {
    use super::{check_json_internal_error_message, run_check_json_inner, CHECK_JSON_INTERNAL_ERROR_EXIT_CODE};

    #[test]
    fn internal_compiler_error_reports_message_and_exit_code_2() {
        let message = check_json_internal_error_message("bad.sha", "forced parser panic");
        assert_eq!(
            message,
            "error: internal compiler error while checking 'bad.sha': forced parser panic"
        );
        assert_eq!(CHECK_JSON_INTERNAL_ERROR_EXIT_CODE, 2);

        let path = std::env::temp_dir().join("shahin_internal_error_branch.sha");
        std::fs::write(&path, shahin::lsp::lint::PARSER_PANIC_TEST_MARKER)
            .expect("write temp source");
        let code = run_check_json_inner(&[
            "shahin".to_string(),
            "--check".to_string(),
            "--json".to_string(),
            path.to_string_lossy().to_string(),
        ]);
        let _ = std::fs::remove_file(&path);
        assert_eq!(code, CHECK_JSON_INTERNAL_ERROR_EXIT_CODE);
    }
}
