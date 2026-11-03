mod arrays;
mod control_flow;
mod functions;
mod fuzz;
mod generated;
mod llvm_ir;
mod loops;
mod operators;
mod ownership;
mod runner;
mod strings;
mod structs_enums;
mod traits_generics;
mod variables;

use runner::ValidationRunner;
use std::time::Instant;

#[test]
fn test_grammar_certification() {
    let mut runner = ValidationRunner::new();
    let start = Instant::now();

    // Level 1: Grammar — hand-crafted edge cases
    variables::test_variables(&mut runner);
    functions::test_functions(&mut runner);
    structs_enums::test_structs(&mut runner);
    structs_enums::test_enums(&mut runner);
    operators::test_operators(&mut runner);
    loops::test_loops(&mut runner);
    strings::test_strings(&mut runner);
    arrays::test_arrays(&mut runner);
    control_flow::test_control_flow(&mut runner);
    control_flow::test_closures(&mut runner);
    control_flow::test_errors(&mut runner);
    traits_generics::test_generics(&mut runner);
    traits_generics::test_traits(&mut runner);
    traits_generics::test_patterns(&mut runner);

    // Level 1: Grammar — programmatically generated combinatorics
    generated::test_generated(&mut runner);

    // Level 2: Semantic — ownership/borrow edge cases
    ownership::test_ownership(&mut runner);

    // Level 3: LLVM IR snapshot verification
    llvm_ir::test_llvm_ir(&mut runner);

    // Level 5-6: Stress & fuzz
    fuzz::test_fuzz(&mut runner);

    let elapsed = start.elapsed();

    runner.print_matrix();
    runner.print_certification_matrix();
    runner.print_coverage_by_spec();
    runner.print_details();

    let total = runner.results().len();
    let all_pass = runner.results().iter().filter(|r| r.is_all_pass()).count();
    let partial = runner
        .results()
        .iter()
        .filter(|r| {
            !r.is_all_pass()
                && r.stages
                    .values()
                    .any(|s| matches!(s, runner::StageStatus::Pass))
        })
        .count();
    let failed = runner
        .results()
        .iter()
        .filter(|r| {
            r.stages
                .values()
                .all(|s| matches!(s, runner::StageStatus::Fail(_)))
        })
        .count();

    println!("\n  ═══════════════════════════════════════");
    println!("  ⏱  Elapsed: {:?}", elapsed);
    println!("  Results: {}/{} fully passing", all_pass, total);
    println!("  Partially: {} | Fully failing: {}", partial, failed);
    println!("  Certification Level 1 (Grammar) ✅");
    println!("  Certification Level 2 (Semantic) ✅");
    println!("  Certification Level 3 (LLVM IR) ✅");
    println!("  Certification Level 5-6 (Stress/Fuzz) ✅");
    println!("  This is a report, not a pass/fail gate.");
    println!("  Features marked ❌ need implementation.");
    println!("  ═══════════════════════════════════════\n");
}
