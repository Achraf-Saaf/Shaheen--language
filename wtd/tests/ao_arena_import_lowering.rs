//! AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 (#19) — the Arena route must lower the
//! functions of every reachable imported module, exactly like the legacy route.
//!
//! Measured before the repair (`compiler/ast.sha`, which imports `compiler/span`):
//! legacy lowered 4 module functions, Arena lowered only a synthesised
//! `shahin_main` — the imported module was never read, parsed, analyzed, or
//! lowered, so part of the program was silently unanalyzed. The repair
//! (`src/arena_imports.rs`) inlines each module's OWN declarations into the arena
//! root (imported first, dependency order, deduped, cycle-guarded), reusing the
//! one shared import resolver. The stdlib prelude is NOT re-prepended: it already
//! lives in the main arena program, so prepending it leaked the whole prelude into
//! the root (measured: spurious extern-unsafe diagnostics + stdlib symbols).
//!
//! These cells pin the repaired behavior at both levels the contract requires:
//! the producer (`expand_program_imports`) directly, and the shipped binary on
//! each route, because a private harness passing while the public driver
//! disagrees is not parity. Sources are Arabic-script, embedded as `\u{...}`
//! escapes so this file stays ASCII-only (same convention as
//! `tests/ao_arena_dump_after.rs`).

use shahin::arena_imports::expand_program_imports;
use shahin::ast::{FunctionStatement, ImportStatement, Statement};
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::source_manager::{FileId, SourceManager};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// Arabic keywords (ASCII-only file convention).
const DALA: &str = "\u{62f}\u{627}\u{644}\u{629}"; // دالة
const ADAD: &str = "\u{639}\u{62f}\u{62f}"; // عدد
const RAJA: &str = "\u{631}\u{62c}\u{639}"; // رجع
const ISTAWRAD: &str = "\u{627}\u{633}\u{62a}\u{648}\u{631}\u{62f}"; // استورد
const HAYKAL: &str = "\u{647}\u{64a}\u{643}\u{644}"; // هيكل

const CIRCULAR_SENTENCE: &str =
    "\u{627}\u{633}\u{62a}\u{64a}\u{631}\u{627}\u{62f} \u{62f}\u{627}\u{626}\u{631}\u{64a}"; // استيراد دائري

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("shahin-ao19-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run the shipped compiler on `main.sha` inside `dir`, dumping the shipping MIR.
/// Returns the parsed function-name set and the reported function count.
fn lowered_functions(dir: &Path, arena: bool) -> (Vec<String>, usize) {
    let dump = dir.join(if arena { "a.mir" } else { "l.mir" });
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg("--stop-after")
        .arg("mir")
        .arg("--dump-after")
        .arg(&dump)
        .arg("main.sha")
        .current_dir(dir)
        .env("TEMP", "A:\\wtd\\test-tmp")
        .env("TMP", "A:\\wtd\\test-tmp");
    let out = cmd.output().expect("spawn compiler");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "route arena={arena} must stop cleanly at mir, output:\n{}",
        &text[text.len().saturating_sub(800)..]
    );
    let body = fs::read_to_string(&dump)
        .unwrap_or_else(|e| panic!("dump artifact missing (arena={arena}): {e}"));
    let count: usize = body
        .lines()
        .find(|l| l.starts_with("; functions: "))
        .expect("dump lacks function count line")
        .trim_start_matches("; functions: ")
        .trim()
        .parse()
        .expect("function count is a number");
    // Each lowered function opens `MirFunction {` then `name: Some(\n "…",`.
    let mut names = Vec::new();
    let mut rest = body.as_str();
    while let Some(pos) = rest.find("MirFunction {") {
        rest = &rest[pos + "MirFunction {".len()..];
        if let Some(np) = rest.find("name: Some(") {
            let after = &rest[np + "name: Some(".len()..];
            if let Some(q1) = after.find('"') {
                let after_q = &after[q1 + 1..];
                if let Some(q2) = after_q.find('"') {
                    names.push(after_q[..q2].to_string());
                }
            }
        }
    }
    names.sort();
    (names, count)
}

// ── 1: both shipped routes lower the same imported function symbols ─────

#[test]
fn ao19_01_cli_routes_lower_the_same_imported_functions() {
    let dir = scratch("cli-parity");
    fs::write(
        dir.join("mod.sha"),
        format!("{DALA} imported_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        format!("{ISTAWRAD} \"mod\"\n{DALA} main_fn() -> {ADAD} {{\n    {RAJA} 0\n}}\n"),
    )
    .unwrap();

    let (legacy, lc) = lowered_functions(&dir, false);
    let (arena, ac) = lowered_functions(&dir, true);

    assert_eq!(
        lc, 2,
        "legacy must lower imported_fn + main_fn, got {legacy:?}"
    );
    assert_eq!(
        ac, 2,
        "arena must lower imported_fn + main_fn, got {arena:?}"
    );
    assert_eq!(
        arena, legacy,
        "arena and legacy must lower the identical function-name set"
    );
    assert!(
        arena.iter().any(|n| n == "w_imported_fn"),
        "the imported module function must be lowered on the arena route, got {arena:?}"
    );
    assert!(
        !arena.iter().any(|n| n == "shahin_main"),
        "a program with real functions must not synthesise a spurious entry, got {arena:?}"
    );
}

// ── 2: declarations-only main (the ast.sha witness shape) ───────────────

#[test]
fn ao19_02_declarations_only_main_lowers_imports_without_spurious_entry() {
    let dir = scratch("decl-only");
    fs::write(
        dir.join("mod.sha"),
        format!("{DALA} imported_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    // Main is a struct + an import: no executable top-level statement. The import
    // alone must NOT synthesise `shahin_main` (Phase-4 exclusion), and the imported
    // function must still be lowered.
    fs::write(
        dir.join("main.sha"),
        format!("{ISTAWRAD} \"mod\"\n{HAYKAL} farigh {{\n    s: {ADAD},\n}}\n"),
    )
    .unwrap();

    let (legacy, lc) = lowered_functions(&dir, false);
    let (arena, ac) = lowered_functions(&dir, true);

    assert_eq!(
        lc, 1,
        "legacy lowers only the imported function, got {legacy:?}"
    );
    assert_eq!(
        ac, 1,
        "arena lowers only the imported function, got {arena:?}"
    );
    assert_eq!(arena, legacy, "routes must agree on the lowered set");
    assert!(
        arena.iter().any(|n| n == "w_imported_fn"),
        "imported function must be lowered, got {arena:?}"
    );
    assert!(
        !arena.iter().any(|n| n == "shahin_main"),
        "an import + struct must not synthesise a spurious entry, got {arena:?}"
    );
}

// ── 3: nested imports lower transitively on the Arena route ─────────────
//
// MEASURED divergence (not a regression): the Arena route lowers the full
// transitive closure of imported modules (b_fn + a_fn + main_fn), while the
// legacy route lowers only the DIRECT import's own functions (a_fn + main_fn).
// Legacy's `analyze_import_statement` pushes only the directly-imported file's
// parse into `imported_programs` and never propagates the sub-analyzer's nested
// `imported_programs`, so a nested module's functions are silently unlowered on
// the default route. The Arena engine is the complete authority here; the legacy
// nested gap is recorded as a separate observation, NOT closed by weakening
// Arena. Both routes still reach the same Accept verdict (no verdict split).

#[test]
fn ao19_03_nested_imports_lower_transitively_on_arena() {
    let dir = scratch("nested");
    fs::write(
        dir.join("b.sha"),
        format!("{DALA} b_fn() -> {ADAD} {{\n    {RAJA} 2\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("a.sha"),
        format!("{ISTAWRAD} \"b\"\n{DALA} a_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        format!("{ISTAWRAD} \"a\"\n{DALA} main_fn() -> {ADAD} {{\n    {RAJA} 0\n}}\n"),
    )
    .unwrap();

    let (legacy, lc) = lowered_functions(&dir, false);
    let (arena, ac) = lowered_functions(&dir, true);

    // Arena: the complete transitive closure.
    assert_eq!(ac, 3, "arena lowers b_fn + a_fn + main_fn, got {arena:?}");
    for n in ["w_b_fn", "w_a_fn", "w_main_fn"] {
        assert!(arena.iter().any(|x| x == n), "missing {n} in {arena:?}");
    }
    // Legacy: direct import only (nested b_fn is unlowered — the recorded gap).
    assert_eq!(
        lc, 2,
        "legacy lowers a_fn + main_fn (direct only), got {legacy:?}"
    );
    assert!(
        !legacy.iter().any(|x| x == "w_b_fn"),
        "legacy nested gap: b_fn must be absent on the default route, got {legacy:?}"
    );
}

// ── 4: producer — diamond imports are deduped by canonical path ─────────

fn parse_main(source: &str) -> shahin::ast::Program {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "probe must parse: {:?}",
        parser.errors()
    );
    normalize_program(&program)
}

fn count_fn(program: &shahin::ast::Program, name: &str) -> usize {
    program
        .statements
        .iter()
        .filter(|s| {
            s.as_any()
                .downcast_ref::<FunctionStatement>()
                .map(|f| f.name.value == name)
                .unwrap_or(false)
        })
        .count()
}

#[test]
fn ao19_04_producer_dedups_diamond_imports() {
    let dir = scratch("diamond");
    fs::write(
        dir.join("c.sha"),
        format!("{DALA} c_fn() -> {ADAD} {{\n    {RAJA} 3\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("a.sha"),
        format!("{ISTAWRAD} \"c\"\n{DALA} a_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("b.sha"),
        format!("{ISTAWRAD} \"c\"\n{DALA} b_fn() -> {ADAD} {{\n    {RAJA} 2\n}}\n"),
    )
    .unwrap();
    let main_src = format!(
        "{ISTAWRAD} \"a\"\n{ISTAWRAD} \"b\"\n{DALA} main_fn() -> {ADAD} {{\n    {RAJA} 0\n}}\n"
    );
    fs::write(dir.join("main.sha"), &main_src).unwrap();
    let program = parse_main(&main_src);

    let (expanded, errors) =
        expand_program_imports(&program, Some(&dir), &mut SourceManager::new());
    assert!(
        errors.is_empty(),
        "diamond import must load cleanly: {errors:?}"
    );
    assert_eq!(
        count_fn(&expanded, "c_fn"),
        1,
        "the shared module c must be inlined exactly once (dedup by canonical path)"
    );
    assert_eq!(count_fn(&expanded, "a_fn"), 1);
    assert_eq!(count_fn(&expanded, "b_fn"), 1);
    assert_eq!(count_fn(&expanded, "main_fn"), 1);
    // The main program keeps its own ImportStatement nodes for the verdict.
    let kept_imports = expanded
        .statements
        .iter()
        .filter(|s| s.as_any().downcast_ref::<ImportStatement>().is_some())
        .count();
    assert_eq!(
        kept_imports, 2,
        "main's two imports are preserved for the verdict"
    );
}

// ── 5: producer — a genuine cycle is a fail-closed loading error ────────

#[test]
fn ao19_05_producer_reports_circular_import() {
    let dir = scratch("cycle");
    fs::write(
        dir.join("a.sha"),
        format!("{ISTAWRAD} \"b\"\n{DALA} a_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("b.sha"),
        format!("{ISTAWRAD} \"a\"\n{DALA} b_fn() -> {ADAD} {{\n    {RAJA} 2\n}}\n"),
    )
    .unwrap();
    let main_src = format!("{ISTAWRAD} \"a\"\n{DALA} main_fn() -> {ADAD} {{\n    {RAJA} 0\n}}\n");
    fs::write(dir.join("main.sha"), &main_src).unwrap();
    let program = parse_main(&main_src);

    let (_expanded, errors) =
        expand_program_imports(&program, Some(&dir), &mut SourceManager::new());
    assert!(
        errors.iter().any(|e| e.contains(CIRCULAR_SENTENCE)),
        "a genuine import cycle must be reported fail-closed, got {errors:?}"
    );
}

#[test]
fn ao19_06_imported_sources_keep_distinct_resolvable_spans_through_conversion() {
    use shahin::ast_arena::Node;
    use shahin::convert::SourceSpanResolver;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::source_manager::SourceSpan;

    struct Resolver<'a>(&'a SourceManager);
    impl SourceSpanResolver for Resolver<'_> {
        fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
            let file = self.0.get(span.file)?;
            let start = file.line_col(span.start)?;
            let end = file.line_col(span.end)?;
            Some((
                start.line as usize,
                start.column as usize,
                end.line as usize,
                end.column as usize,
            ))
        }
    }

    let dir = scratch("source-provenance");
    fs::write(
        dir.join("b.sha"),
        format!("// b\n{DALA} b_fn() -> {ADAD} {{\n    {RAJA} 2\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("a.sha"),
        format!("{ISTAWRAD} \"b\"\n{DALA} a_fn() -> {ADAD} {{\n    {RAJA} 1\n}}\n"),
    )
    .unwrap();
    let source = format!(
        "{ISTAWRAD} \"a\"\n{ISTAWRAD} \"b\"\n{DALA} main_fn() -> {ADAD} {{\n    {RAJA} 0\n}}\n"
    );
    let mut sources = SourceManager::new();
    let main_id = sources.add_file(dir.join("main.sha"), source.clone());
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(Lexer::new(&source), &mut session, main_id);
    let program = parser.parse_program();
    assert!(parser.errors().is_empty());
    let (expanded, errors) =
        expand_program_imports(&normalize_program(&program), Some(&dir), &mut sources);
    assert!(errors.is_empty(), "{errors:?}");
    let mut identities = std::collections::HashSet::new();
    let mut expected = std::collections::HashMap::new();
    for stmt in &expanded.statements {
        if let Some(f) = stmt.as_any().downcast_ref::<FunctionStatement>() {
            let source = sources
                .get(f.name.span.file)
                .expect("every function's source must be registered");
            assert_eq!(sources.snippet(f.name.span), Some(f.name.value.as_str()));
            assert!(
                identities.insert(f.name.span.file),
                "different modules must not share a FileId"
            );
            let filename = match f.name.value.as_str() {
                "b_fn" => "b.sha",
                "a_fn" => "a.sha",
                "main_fn" => "main.sha",
                other => panic!("unexpected function {other}"),
            };
            assert_eq!(source.path.file_name().unwrap(), filename);
            let pos = sources
                .line_col(f.span)
                .expect("function span must resolve");
            assert_eq!(pos.line, if filename == "main.sha" { 3 } else { 2 });
            expected.insert(f.name.value.clone(), (f.span.file, pos));
        }
    }
    assert_eq!(identities.len(), 3);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program_with_resolver(
        &expanded,
        &mut pool,
        &mut spans,
        &Resolver(&sources),
    );
    let Node::Program { statements, .. } = arena.get(root) else {
        panic!("missing root")
    };
    let mut checked = 0;
    for id in statements {
        if let Node::FunctionDeclaration { name, span, .. } = arena.get(*id) {
            let (file, pos) = expected.get(pool.get(*name)).unwrap();
            let actual = spans.get(*span);
            assert_eq!(actual.file_id.0, file.as_u32() as usize);
            assert_eq!(
                (actual.start_line, actual.start_column),
                (pos.line as usize, pos.column as usize)
            );
            checked += 1;
        }
    }
    assert_eq!(
        checked, 3,
        "all imported and main functions must retain positions"
    );
}

#[test]
fn ao19_07_cli_nested_import_diagnostic_names_real_file_and_position() {
    let dir = scratch("cli-source-position");
    fs::create_dir(dir.join("sub")).unwrap();
    let module = dir.join("sub/module.sha");
    fs::write(
        &module,
        format!("{DALA} imported_probe() -> {ADAD} {{\n    {RAJA} absent_imported_symbol\n}}\n"),
    )
    .unwrap();
    fs::write(dir.join("a.sha"), format!("{ISTAWRAD} \"sub/module\"\n")).unwrap();
    fs::write(
        dir.join("main.sha"),
        format!("// different entry source\n{ISTAWRAD} \"a\"\n"),
    )
    .unwrap();
    let expected_suffix = "(\u{627}\u{644}\u{633}\u{637}\u{631} 2\u{60c} \u{627}\u{644}\u{639}\u{645}\u{648}\u{62f} 12)";
    for (input, imported) in [(module.clone(), false), (dir.join("main.sha"), true)] {
        let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
            .args(["--arena", "--stop-after", "mir"])
            .arg(input)
            .current_dir(&dir)
            .output()
            .expect("run compiler");
        assert_eq!(output.status.code(), Some(1));
        let text = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<_> = text.lines().collect();
        let row = lines
            .iter()
            .position(|l| l.starts_with("  - ") && l.contains("absent_imported_symbol"))
            .unwrap_or_else(|| panic!("missing undefined-symbol diagnostic: {text}"));
        assert!(
            lines[row].ends_with(expected_suffix),
            "real module position lost: {}",
            lines[row]
        );
        if imported {
            let expected = format!("{}:2:12", fs::canonicalize(&module).unwrap().display());
            assert!(
                lines.get(row + 1).is_some_and(|l| l.contains(&expected)),
                "import diagnostic must identify {expected}: {text}"
            );
        }
    }
}
