use shahin::ast::Program;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use std::collections::HashMap;
use std::panic::catch_unwind;

pub const STAGES: &[&str] = &["Parse", "Semantic", "Normalize", "MIR", "LLVM_IR"];

#[derive(Clone)]
pub struct FeatureResult {
    pub category: String,
    pub name: String,
    pub spec: &'static str,
    pub stages: HashMap<&'static str, StageStatus>,
    pub note: String,
}

#[derive(Clone, PartialEq)]
pub enum StageStatus {
    Pass,
    Fail(String),
    Skip(&'static str),
}

impl FeatureResult {
    pub fn new(category: impl Into<String>, name: impl Into<String>) -> Self {
        let mut stages = HashMap::new();
        for s in STAGES {
            stages.insert(*s, StageStatus::Skip("not run yet"));
        }
        FeatureResult {
            category: category.into(),
            name: name.into(),
            spec: "",
            stages,
            note: String::new(),
        }
    }

    pub fn new_with_spec(
        category: impl Into<String>,
        name: impl Into<String>,
        spec: &'static str,
    ) -> Self {
        let mut r = Self::new(category, name);
        r.spec = spec;
        r
    }

    pub fn with_spec(mut self, spec: &'static str) -> Self {
        self.spec = spec;
        self
    }

    pub fn set(&mut self, stage: &'static str, status: StageStatus) {
        self.stages.insert(stage, status);
    }

    pub fn is_all_pass(&self) -> bool {
        self.stages.values().all(|s| matches!(s, StageStatus::Pass))
    }

    pub fn has_stage_failed(&self, stage: &str) -> bool {
        self.stages
            .get(stage)
            .map_or(true, |s| matches!(s, StageStatus::Fail(_)))
    }
}

pub struct ValidationRunner {
    results: Vec<FeatureResult>,
}

impl ValidationRunner {
    pub fn new() -> Self {
        ValidationRunner {
            results: Vec::new(),
        }
    }

    pub fn add(&mut self, result: FeatureResult) {
        self.results.push(result);
    }

    pub fn results(&self) -> &[FeatureResult] {
        &self.results
    }

    pub fn print_matrix(&self) {
        println!("\n{}", "=".repeat(120));
        println!("  CERTIFICATION COMPATIBILITY MATRIX — Shahin Language Validation Suite");
        println!("{}", "=".repeat(120));
        println!();

        print!("  {:<25}", "Feature");
        for s in STAGES {
            print!("  {:<14}", s);
        }
        println!();
        println!(
            "  {:-<25}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}",
            "", "", "", "", "", "", "", ""
        );

        let mut current_category = String::new();
        for r in &self.results {
            if r.category != current_category {
                current_category = r.category.clone();
                println!();
                println!("  ── {} ──", r.category);
            }

            print!("  {:<25}", r.name);
            for s in STAGES {
                let status = r.stages.get(s).unwrap_or(&StageStatus::Skip(""));
                let icon = match status {
                    StageStatus::Pass => "✅",
                    StageStatus::Fail(_) => "❌",
                    StageStatus::Skip(_) => "⬜",
                };
                print!("  {:<14}", icon);
            }
            if !r.note.is_empty() {
                print!("  ⚠ {}", r.note);
            }

            println!();
        }

        println!();
        println!(
            "  {:-<25}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}  {:-<14}",
            "", "", "", "", "", "", "", ""
        );

        let total = self.results.len();
        let all_pass = self.results.iter().filter(|r| r.is_all_pass()).count();
        let partial = self
            .results
            .iter()
            .filter(|r| {
                !r.is_all_pass() && r.stages.values().any(|s| matches!(s, StageStatus::Pass))
            })
            .count();
        let failed = self
            .results
            .iter()
            .filter(|r| r.stages.values().all(|s| matches!(s, StageStatus::Fail(_))))
            .count();

        println!();
        println!("  Summary:");
        println!("    ✅ Fully passing:   {}/{}", all_pass, total);
        println!("    ⚠ Partially passing: {}/{}", partial, total);
        println!("    ❌ Fully failing:    {}/{}", failed, total);
        println!();
    }

    pub fn print_certification_matrix(&self) {
        use std::collections::BTreeMap;
        let mut matrix: BTreeMap<&str, BTreeMap<&str, (usize, usize)>> = BTreeMap::new();

        for r in &self.results {
            let spec = if r.spec.is_empty() {
                "UNSPECIFIED"
            } else {
                r.spec
            };
            let row = matrix.entry(spec).or_default();
            for (stage, status) in &r.stages {
                let entry = row.entry(stage).or_insert((0, 0));
                entry.0 += 1;
                if matches!(status, StageStatus::Pass) {
                    entry.1 += 1;
                }
            }
        }

        println!("\n  ── Certification Matrix ──");
        print!("  {:<12}", "SPEC");
        for s in STAGES {
            print!("  {:<10}", s);
        }
        println!();
        println!(
            "  {:-<12}  {:-<10}  {:-<10}  {:-<10}  {:-<10}  {:-<10}",
            "", "", "", "", "", ""
        );

        for (spec, stages) in &matrix {
            let all_pass = stages.values().all(|(t, p)| t == p);
            print!("  {}{:<10}", if all_pass { "✅" } else { "⚠" }, spec);
            for s in STAGES {
                let (total, passed) = stages.get(s).copied().unwrap_or((0, 0));
                let icon = if passed == total && total > 0 {
                    "✅"
                } else if total == 0 {
                    "⬜"
                } else {
                    "⚠"
                };
                print!("  {:<10}", format!("{} {}/{}", icon, passed, total));
            }
            println!();
        }
        println!();
    }

    pub fn print_coverage_by_spec(&self) {
        let mut spec_map: std::collections::BTreeMap<&str, (usize, usize, Vec<&str>)> =
            std::collections::BTreeMap::new();
        for r in &self.results {
            let spec = if r.spec.is_empty() {
                "UNSPECIFIED"
            } else {
                r.spec
            };
            let entry = spec_map.entry(spec).or_insert((0, 0, Vec::new()));
            entry.0 += 1;
            if r.is_all_pass() {
                entry.1 += 1;
            } else {
                entry.2.push(&r.name);
            }
        }

        println!("\n  ── Coverage by Specification ──");
        println!(
            "  {:<10} {:<8} {:<8}  {}",
            "SPEC", "Pass", "Total", "Failing tests"
        );
        println!("  {:-<10} {:-<8} {:-<8}  {:-<20}", "", "", "", "");
        for (spec, (total, passed, failing)) in &spec_map {
            let pct = if *total > 0 {
                (*passed * 100) / *total
            } else {
                0
            };
            let status = if *passed == *total { "✅" } else { "⚠" };
            let fail_str = if failing.is_empty() {
                "—".to_string()
            } else {
                failing.join(", ")
            };
            println!(
                "  {:<10} {:<8} {:<8}  {}",
                format!("{}{}", status, spec),
                format!("{}/{}", passed, total),
                format!("{}%", pct),
                fail_str
            );
        }
        let cert_count = spec_map.values().filter(|(t, p, _)| p == t).count();
        println!("  ───────────────────────────────────────────────────");
        println!("  Certified SPECs: {}/{}", cert_count, spec_map.len());
        println!();
    }

    pub fn print_details(&self) {
        for r in &self.results {
            if !r.is_all_pass() {
                println!("  ⚠ {} [{}]", r.name, r.category);
                for (stage, status) in &r.stages {
                    match status {
                        StageStatus::Fail(msg) => println!("      ❌ {}: {}", stage, msg),
                        StageStatus::Skip(reason) => println!("      ⬜ {}: {}", stage, reason),
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Run pipeline stages on a source snippet and populate the result.
pub fn run_pipeline_stages(r: &mut FeatureResult, source: &str) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();

    if !parser.errors().is_empty() {
        let msg = format!("{:?}", parser.errors());
        r.set("Parse", StageStatus::Fail(msg));
        return;
    }
    r.set("Parse", StageStatus::Pass);

    let normalized = normalizer::normalize_program(&program);
    r.set("Normalize", StageStatus::Pass);

    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    if !analyzer.errors().is_empty() {
        r.set("Semantic", StageStatus::Fail(analyzer.errors().join("; ")));
        return;
    }
    r.set("Semantic", StageStatus::Pass);

    let mut test_arena = shahin::semantic_arena::SemanticArena::new();
    let mir_result = catch_unwind(std::panic::AssertUnwindSafe(|| {
        let all_programs: Vec<&Program> = vec![&normalized];
        generate_mir_from_program(
            &all_programs,
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut test_arena,
        )
    }));
    let (mir_functions, mir_errors) = match mir_result {
        Ok(result) => result,
        Err(panic) => {
            let msg = match panic.downcast_ref::<&str>() {
                Some(s) => s.to_string(),
                None => match panic.downcast_ref::<String>() {
                    Some(s) => s.clone(),
                    None => "panic during MIR generation".to_string(),
                },
            };
            r.set("MIR", StageStatus::Fail(msg));
            return;
        }
    };
    if !mir_errors.is_empty() {
        let msgs: Vec<String> = mir_errors
            .diagnostics()
            .iter()
            .map(|d| format!("{:?}", d))
            .collect();
        r.set("MIR", StageStatus::Fail(msgs.join("; ")));
        return;
    }
    r.set("MIR", StageStatus::Pass);

    let ir_result = catch_unwind(std::panic::AssertUnwindSafe(|| {
        generate_ir_from_mir(
            &mir_functions,
            "test_module",
            &mut test_arena,
            &analyzer.get_instantiated_struct_types_snapshot(),
            &analyzer.get_function_return_types_snapshot(),
        )
    }));
    match ir_result {
        Ok(Ok(ir)) => {
            if ir.contains("define") || ir.contains("declare") {
                r.set("LLVM_IR", StageStatus::Pass);
            } else {
                r.set(
                    "LLVM_IR",
                    StageStatus::Fail("IR generated but no function definitions".to_string()),
                );
            }
        }
        Ok(Err(error)) => {
            r.set("LLVM_IR", StageStatus::Fail(error));
        }
        Err(panic) => {
            let msg = match panic.downcast_ref::<&str>() {
                Some(s) => s.to_string(),
                None => match panic.downcast_ref::<String>() {
                    Some(s) => s.clone(),
                    None => "panic during LLVM IR generation".to_string(),
                },
            };
            r.set("LLVM_IR", StageStatus::Fail(msg));
        }
    }
}
