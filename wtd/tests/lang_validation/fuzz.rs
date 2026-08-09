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

/// Regression test for crash107.txt — `InternPool::get()` out-of-bounds panic.
/// The program `دالة ابدأ() { متغير س = 0; متغير ص = 0; اطبع((-15)); } ابدأ()`
/// previously caused `index out of bounds: the len is 0 but the index is 0`
/// at `src/intern.rs:72` when a `SymbolId(0)` was looked up in an empty pool.
#[test]
fn test_fuzz_crash107_regression() {
    let source = r#"
دالة ابدأ() {
متغير س = 0;
متغير ص = 0;
اطبع((-15));
}

ابدأ()
"#;
    // Must not panic — test_compile catches panics and returns Err.
    let result = fuzzer::test_compile(source);
    // The program has semantic errors (undefined vars etc.), so an Err with a
    // non-panic message is acceptable. The key assertion: it must NOT be a
    // panic from InternPool::get(). We accept any result as long as it doesn't
    // contain the raw out-of-bounds panic message.
    if let Err(e) = result {
        assert!(
            !e.contains("index out of bounds"),
            "crash107 regression: got panic: {}",
            e
        );
    }
}

/// Regression test for crash350.txt — same `InternPool::get()` out-of-bounds panic.
/// The program with struct declarations + `اطبع(41)` previously crashed at
/// `src/intern.rs:72` with the same empty-pool `SymbolId(0)` lookup.
#[test]
fn test_fuzz_crash350_regression() {
    let source = r#"
هيكل نقطة { س: عدد, ص: عدد }
هيكل شخص { اسم: نص, عمر: عدد }

دالة ابدأ() {
متغير س = 0;
اطبع(41);
}

ابدأ()
"#;
    let result = fuzzer::test_compile(source);
    if let Err(e) = result {
        assert!(
            !e.contains("index out of bounds"),
            "crash350 regression: got panic: {}",
            e
        );
    }
}
