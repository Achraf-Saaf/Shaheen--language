use std::fs;
use std::path::Path;

use shahin::ast::Program;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::serializer::program_to_json;
use shahin::source_manager::FileId;

/// Golden test entry point
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn golden_regression_parser_tests() {
    let root = Path::new("tests/golden/parser");
    if !root.exists() {
        eprintln!("Skipping parser golden tests: directory not found");
        return;
    }
    run_golden_tests(root, Phase::Parser);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn golden_regression_mir_tests() {
    let root = Path::new("tests/golden/mir");
    if !root.exists() {
        eprintln!("Skipping MIR golden tests: directory not found");
        return;
    }
    run_golden_tests(root, Phase::Mir);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn golden_regression_llvm_tests() {
    let root = Path::new("tests/golden/llvm");
    if !root.exists() {
        eprintln!("Skipping LLVM golden tests: directory not found");
        return;
    }
    run_golden_tests(root, Phase::Llvm);
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Parser,
    Mir,
    Llvm,
}

fn run_golden_tests(root: &Path, phase: Phase) {
    let regenerate = std::env::var("REGENERATE_GOLDEN").as_deref() == Ok("1");
    let entries = fs::read_dir(root).expect("Cannot read golden test directory");
    let mut failures = Vec::new();
    let mut passed = 0u32;
    let mut skipped = 0u32;

    for entry in entries {
        let entry = entry.expect("Cannot read directory entry");
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }

        let source_path = dir.join("source.sha");
        if !source_path.exists() {
            skipped += 1;
            continue;
        }

        let test_name = dir.file_name().unwrap().to_string_lossy().to_string();
        let source = fs::read_to_string(&source_path)
            .unwrap_or_else(|e| panic!("Cannot read {}: {}", source_path.display(), e));

        match phase {
            Phase::Parser => {
                if let Err(e) = run_parser_golden(&dir, &test_name, &source, regenerate) {
                    failures.push((test_name, e));
                } else {
                    passed += 1;
                }
            }
            Phase::Mir => {
                if let Err(e) = run_mir_golden(&dir, &test_name, &source, regenerate) {
                    failures.push((test_name, e));
                } else {
                    passed += 1;
                }
            }
            Phase::Llvm => {
                if let Err(e) = run_llvm_golden(&dir, &test_name, &source, regenerate) {
                    failures.push((test_name, e));
                } else {
                    passed += 1;
                }
            }
        }
    }

    if regenerate {
        eprintln!(
            "REGENERATE_GOLDEN: {} passed, {} skipped, {} regenerated",
            passed,
            skipped,
            failures.len()
        );
        return;
    }

    if !failures.is_empty() {
        let mut msg = format!(
            "\nGolden regression FAILURES ({}/{} failed):\n",
            failures.len(),
            failures.len() + passed as usize
        );
        for (name, err) in &failures {
            msg.push_str(&format!(
                "  ❌ {}/{}.sha: {}\n",
                root.file_name().unwrap().to_string_lossy(),
                name,
                err
            ));
        }
        panic!("{}", msg);
    }

    eprintln!(
        "Golden regression {}: {} passed, {} skipped",
        root.file_name().unwrap().to_string_lossy(),
        passed,
        skipped
    );
}

fn run_parser_golden(
    dir: &Path,
    test_name: &str,
    source: &str,
    regenerate: bool,
) -> Result<(), String> {
    let expected_path = dir.join("expected.ast.json");

    // Parse
    let lexer = Lexer::new(source);
    let mut _session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let errors = parser.errors();
    if !errors.is_empty() {
        return Err(format!("Parse errors: {:?}", errors));
    }

    // Normalize
    let normalized = normalizer::normalize_program(&program);

    // Serialize to JSON
    let ast_json = program_to_json(&normalized);
    let normalized_actual = normalize_json_lines(&ast_json);

    if regenerate {
        fs::write(&expected_path, &normalized_actual)
            .map_err(|e| format!("Cannot write {}: {}", expected_path.display(), e))?;
        return Ok(());
    }

    if !expected_path.exists() {
        return Err(format!(
            "Expected file {} not found (run with REGENERATE_GOLDEN=1 to create)",
            expected_path.display()
        ));
    }

    let expected_raw = fs::read_to_string(&expected_path)
        .map_err(|e| format!("Cannot read {}: {}", expected_path.display(), e))?;
    let expected_normalized = normalize_json_lines(&expected_raw);

    if normalized_actual != expected_normalized {
        let diff = simple_diff(&expected_normalized, &normalized_actual);
        return Err(format!("AST JSON mismatch for {}:\n{}", test_name, diff));
    }

    Ok(())
}

fn run_mir_golden(
    dir: &Path,
    test_name: &str,
    source: &str,
    regenerate: bool,
) -> Result<(), String> {
    let expected_path = dir.join("expected.mir.json");

    // Parse
    let lexer = Lexer::new(source);
    let mut _session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let errors = parser.errors();
    if !errors.is_empty() {
        return Err(format!("Parse errors: {:?}", errors));
    }

    // Normalize + Semantic
    let normalized = normalizer::normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    if !analyzer.errors().is_empty() {
        return Err(format!("Semantic errors: {:?}", analyzer.errors()));
    }

    // Production lowers the PARSER AST (with the entry prologue merged), never
    // the normalized one: `normalizer::normalize_program` rewrites `بينما`
    // into `LoopExpression`, and the legacy lowering has no loop carrier for
    // that node — it fails loudly. Mirror the shipping path here.
    let lowering_program = normalizer::merge_entry_prologue_into(&program);
    let all_programs: Vec<&Program> = vec![&lowering_program];
    let mut sema = shahin::semantic_arena::SemanticArena::new();
    let _ = sema.materialize_move_facts_ast(&all_programs[..]);
    let _ = sema.materialize_borrow_facts_ast(&all_programs[..]);
    let (mir_functions, mir_errors) = generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    if !mir_errors.is_empty() {
        return Err(format!("MIR errors: {:?}", mir_errors));
    }

    // Serialize MIR to JSON array
    let mut mir_json = String::from("[\n");
    for (i, func) in mir_functions.iter().enumerate() {
        if i > 0 {
            mir_json.push_str(",\n");
        }
        mir_json.push_str(&indent_json(&func.to_json(), 2));
        mir_json.push('\n');
    }
    mir_json.push_str("]");

    let actual_normalized = normalize_json_lines(&mir_json);

    if regenerate {
        fs::write(&expected_path, &actual_normalized)
            .map_err(|e| format!("Cannot write {}: {}", expected_path.display(), e))?;
        return Ok(());
    }

    if !expected_path.exists() {
        return Err(format!(
            "Expected file {} not found (run with REGENERATE_GOLDEN=1 to create)",
            expected_path.display()
        ));
    }

    let expected_raw = fs::read_to_string(&expected_path)
        .map_err(|e| format!("Cannot read {}: {}", expected_path.display(), e))?;
    let expected_normalized = normalize_json_lines(&expected_raw);

    if actual_normalized != expected_normalized {
        let diff = simple_diff(&expected_normalized, &actual_normalized);
        return Err(format!("MIR JSON mismatch for {}:\n{}", test_name, diff));
    }

    Ok(())
}

fn run_llvm_golden(
    dir: &Path,
    test_name: &str,
    source: &str,
    regenerate: bool,
) -> Result<(), String> {
    let expected_ll_path = dir.join("expected.ll");
    let _expected_output_path = dir.join("expected.output");

    // Full pipeline up to LLVM IR
    let lexer = Lexer::new(source);
    let mut _session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let errors = parser.errors();
    if !errors.is_empty() {
        return Err(format!("Parse errors: {:?}", errors));
    }

    let normalized = normalizer::normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    if !analyzer.errors().is_empty() {
        return Err(format!("Semantic errors: {:?}", analyzer.errors()));
    }

    // Same rule as `run_mir_golden`: the shipping lowerer consumes the parser
    // AST, so the LLVM golden must be produced from that tree too.
    let lowering_program = normalizer::merge_entry_prologue_into(&program);
    let all_programs: Vec<&Program> = vec![&lowering_program];
    let mut golden_arena = shahin::semantic_arena::SemanticArena::new();
    let mut golden_pool = shahin::intern::InternPool::new();
    let _ = golden_arena.materialize_move_facts_ast(&all_programs[..]);
    let _ = golden_arena.materialize_borrow_facts_ast(&all_programs[..]);
    let (mir_functions, mir_errors) = generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut golden_arena,
    );
    if !mir_errors.is_empty() {
        return Err(format!("MIR errors for {}: {:?}", test_name, mir_errors));
    }

    let llvm_ir = generate_ir_from_mir(
        &mir_functions,
        test_name,
        &mut golden_arena,
        &analyzer.get_instantiated_struct_types_snapshot(),
        &analyzer.get_function_return_types_snapshot(),
    )
    .map_err(|error| format!("LLVM IR generation failed for {}: {}", test_name, error))?;

    if regenerate {
        fs::write(&expected_ll_path, &llvm_ir)
            .map_err(|e| format!("Cannot write {}: {}", expected_ll_path.display(), e))?;
        return Ok(());
    }

    if expected_ll_path.exists() {
        let expected_ll = fs::read_to_string(&expected_ll_path)
            .map_err(|e| format!("Cannot read {}: {}", expected_ll_path.display(), e))?;
        let actual_normalized = normalize_json_lines(&llvm_ir);
        let expected_normalized = normalize_json_lines(&expected_ll);

        if actual_normalized != expected_normalized {
            let diff = simple_diff(&expected_normalized, &actual_normalized);
            return Err(format!("LLVM IR mismatch for {}:\n{}", test_name, diff));
        }
    } else {
        // LLVM expected file missing — skip LLVM comparison, OK for non-LLVM builds
    }

    Ok(())
}

fn normalize_json_lines(s: &str) -> String {
    let mut lines: Vec<&str> = s.lines().collect();
    // Trim trailing whitespace from each line
    for line in &mut lines {
        *line = line.trim_end();
    }
    // Remove trailing empty lines
    while let Some(last) = lines.last() {
        if last.trim().is_empty() {
            lines.pop();
        } else {
            break;
        }
    }
    lines.join("\n")
}

fn simple_diff(expected: &str, actual: &str) -> String {
    let exp_lines: Vec<&str> = expected.lines().collect();
    let act_lines: Vec<&str> = actual.lines().collect();
    let mut diff = String::new();
    let max = exp_lines.len().max(act_lines.len());
    for i in 0..max {
        let e = exp_lines.get(i).copied().unwrap_or("");
        let a = act_lines.get(i).copied().unwrap_or("");
        if e != a {
            diff.push_str(&format!("L{}:\n  -{}\n  +{}\n", i + 1, e, a));
            if diff.len() > 500 {
                diff.push_str("... (truncated)");
                break;
            }
        }
    }
    diff
}

fn indent_json(s: &str, spaces: usize) -> String {
    let prefix = " ".repeat(spaces);
    let mut result = String::new();
    for line in s.lines() {
        result.push_str(&prefix);
        result.push_str(line);
        result.push('\n');
    }
    if result.ends_with('\n') {
        result.truncate(result.len() - 1);
    }
    result
}
