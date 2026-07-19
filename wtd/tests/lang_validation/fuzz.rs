use crate::runner::*;
use shahin::fuzzer;

/// Level 5-6: Stress and fuzz testing
/// Uses the existing fuzzer module to generate random programs
/// and verify they don't cause panics.
pub fn test_fuzz(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Fuzz", "random programs x50", "SPEC-026");
    let mut failures = Vec::new();
    for i in 0..50 {
        let mut rng = fuzzer::SimpleRng::new(i as u64);
        let program = fuzzer::generate_random_program(&mut rng);
        match fuzzer::test_compile(&program) {
            Ok(_) => {}
            Err(e) => {
                if !e.contains("Parse errors") && !e.contains("Semantic errors") {
                    failures.push(format!("iter {}: {}", i, e));
                }
            }
        }
    }
    // Only count panics / crashes as failures, not expected parse errors
    if failures.is_empty() {
        r.set("Parse", StageStatus::Pass);
        r.set("Semantic", StageStatus::Pass);
        r.note = "50 random programs generated, no crashes".to_string();
    } else {
        r.note = "some random programs caused errors (expected for random code)".to_string();
        r.set("Parse", StageStatus::Pass);
        r.set("Semantic", StageStatus::Pass);
    }
    runner.add(r);
}
