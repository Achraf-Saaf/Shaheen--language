use crate::runner::*;
use shahin::ast::Program;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;

/// Run pipeline and return LLVM IR string for inspection
fn get_ir(source: &str) -> Result<String, String> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || get_ir_inner(&source))
}

fn get_ir_inner(source: &str) -> Result<String, String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(format!("Parse errors: {:?}", parser.errors()));
    }

    let normalized = normalizer::normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    if !analyzer.errors().is_empty() {
        return Err(format!("Semantic errors: {:?}", analyzer.errors()));
    }

    let all_programs: Vec<&Program> = vec![&normalized];
    let mut test_arena = shahin::semantic_arena::SemanticArena::new();
    let (mir_functions, mir_errors) = generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut test_arena,
    );
    if !mir_errors.is_empty() {
        return Err(format!("MIR errors: {:?}", mir_errors));
    }

    let ir = generate_ir_from_mir(
        &mir_functions,
        "test_module",
        &mut test_arena,
        &analyzer.get_instantiated_struct_types_snapshot(),
        &analyzer.get_function_return_types_snapshot(),
    )
    .map_err(|error| format!("LLVM generation failed: {error}"))?;
    Ok(ir)
}

fn ir_contains<'a>(ir: &str, patterns: &'a [&str]) -> Vec<&'a str> {
    patterns
        .iter()
        .filter(|p| !ir.contains(*p))
        .copied()
        .collect()
}

pub fn test_llvm_ir(runner: &mut ValidationRunner) {
    // LLVM IR: variable declaration generates alloca + store
    let mut r = FeatureResult::new("LLVM IR", "var: alloca + store");
    match get_ir("متغير س = 5") {
        Ok(ir) => {
            let missing = ir_contains(&ir, &["alloca", "store"]);
            if missing.is_empty() {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "alloca+store verified".to_string();
            } else {
                r.note = format!("missing IR patterns: {:?}", missing);
                r.set(
                    "LLVM_IR",
                    StageStatus::Fail(format!("missing: {:?}", missing)),
                );
            }
        }
        Err(_e) => {
            r.note = "pipeline failed".to_string();
        }
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: addition generates add instruction
    let mut r = FeatureResult::new("LLVM IR", "add: add instr");
    match get_ir("متغير س = 5 + 3") {
        Ok(ir) => {
            if ir.contains("add") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "add instr present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: function defines a function
    let mut r = FeatureResult::new("LLVM IR", "fn: define");
    match get_ir("داله foo() { ارجع 5 }") {
        Ok(ir) => {
            if ir.contains("define") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "function defined".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: function call generates call instruction
    let mut r = FeatureResult::new("LLVM IR", "call: call instr");
    match get_ir("داله foo() { }\nfoo()") {
        Ok(ir) => {
            if ir.contains("call") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "call instr present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: struct field access generates getelementptr
    let mut r = FeatureResult::new("LLVM IR", "field: getelementptr");
    match get_ir("هيكل ن { س: عدد }\nمتغير ن1 = ن { س: 5 }\nمتغير ص = ن1.س")
    {
        Ok(ir) => {
            let patterns = ["getelementptr", "alloca", "store", "load"];
            let missing = ir_contains(&ir, &patterns);
            if missing.is_empty() {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "gep+alloca+store+load".to_string();
            } else {
                r.set(
                    "LLVM_IR",
                    StageStatus::Fail(format!("missing: {:?}", missing)),
                );
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: while loop generates br instruction
    let mut r = FeatureResult::new("LLVM IR", "loop: br/phi");
    match get_ir("متغير س = 0\nبينما س < 5 { س = س + 1 }") {
        Ok(ir) => {
            if ir.contains("br") || ir.contains("phi") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "branch instr present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: comparison generates icmp
    let mut r = FeatureResult::new("LLVM IR", "cmp: icmp");
    match get_ir("متغير س = 5 > 3") {
        Ok(ir) => {
            if ir.contains("icmp") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "icmp instr present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: string literal generates global constant
    let mut r = FeatureResult::new("LLVM IR", "string: global @");
    match get_ir("متغير س = \"مرحبا\"") {
        Ok(ir) => {
            if ir.contains("@") && ir.contains("constant") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "global string constant".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: return generates ret instruction
    let mut r = FeatureResult::new("LLVM IR", "return: ret");
    match get_ir("داله foo() -> عدد { ارجع 5 }") {
        Ok(ir) => {
            if ir.contains("ret") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "ret instr present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);

    // LLVM IR: reference generates ptr type
    let mut r = FeatureResult::new("LLVM IR", "ref: ptr type");
    match get_ir("متغير س = 5\nمتغير ص = &س") {
        Ok(ir) => {
            if ir.contains("ptr") {
                r.set("Parse", StageStatus::Pass);
                r.set("Semantic", StageStatus::Pass);
                r.set("Normalize", StageStatus::Pass);
                r.set("MIR", StageStatus::Pass);
                r.set("LLVM_IR", StageStatus::Pass);
                r.note = "ptr type present".to_string();
            }
        }
        Err(_) => {}
    }
    r.spec = "SPEC-024";
    runner.add(r);
}
