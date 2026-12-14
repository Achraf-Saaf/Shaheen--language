//! M1 — DoD-6 gate: `mir-validate` must be invoked exactly once per pipeline stage.
//!
//! Background. The MIR pipeline used to run the validation pass, test
//! `.errors.iter().any(|_| true)`, and then run the *same* pass a second time
//! inside the resulting branch — so the pre-optimization validation executed
//! twice on the error path, purely to recover a result it already had.
//!
//! The pass emits no success telemetry, so the invariant cannot be read back
//! from driver output. It is therefore asserted structurally: the source must
//! contain exactly one `run_pass("mir-validate")` per pipeline stage, and no
//! validation stage may re-invoke the pass.
//!
//! Each pipeline block is expected to look like:
//!
//! ```text
//! let pre_val  = pass_mgr.run_pass("mir-validate", &mut pm_ctx);
//! if !pre_val.success && !use_force { ... }
//! ...
//! let post_val = pass_mgr.run_pass("mir-validate", &mut pm_ctx);
//! if !post_val.success && !use_force { ... }
//! ```

use std::path::PathBuf;

fn main_rs() -> String {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("src");
    p.push("main.rs");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {}", p.display(), e))
}

fn validate_call_lines(src: &str) -> Vec<(usize, String)> {
    src.lines()
        .enumerate()
        .filter(|(_, l)| l.contains("run_pass(\"mir-validate\""))
        .map(|(i, l)| (i + 1, l.trim().to_string()))
        .collect()
}

#[test]
fn dod6_two_pipeline_blocks_have_pre_and_post_validation() {
    let src = main_rs();
    let calls = validate_call_lines(&src);
    assert_eq!(
        calls.len(),
        4,
        "expected exactly 4 mir-validate call sites (2 pipeline blocks x pre/post), got {}: {:?}",
        calls.len(),
        calls
    );

    // Each call must bind its result to a local, not be consumed inline.
    let mut bound = 0;
    for (line_no, text) in &calls {
        assert!(
            text.starts_with("let "),
            "line {}: mir-validate result must be bound once (`let ... =`), got `{}`",
            line_no,
            text
        );
        bound += 1;
    }
    assert_eq!(bound, 4, "all 4 validation stages must bind their result");

    // Exactly two `pre_` bindings and two `post_` bindings.
    let pres = calls.iter().filter(|(_, t)| t.contains("pre_val")).count();
    let posts = calls.iter().filter(|(_, t)| t.contains("post_val")).count();
    assert_eq!(pres, 2, "expected 2 pre-validation stages, got {}", pres);
    assert_eq!(posts, 2, "expected 2 post-validation stages, got {}", posts);
}

#[test]
fn dod6_no_validation_stage_reinvokes_the_pass() {
    let src = main_rs();

    // The old defect: re-invoking the pass to re-test a result already in hand.
    assert!(
        !src.contains("any(|_| true)"),
        "the re-invocation guard `.any(|_| true)` must not return; it caused double validation"
    );

    // No stage may call the pass more than once in the same statement chain.
    for (i, line) in src.lines().enumerate() {
        let n = line.matches("run_pass(\"mir-validate\"").count();
        assert!(
            n <= 1,
            "line {}: {} mir-validate calls in one statement",
            i + 1,
            n
        );
    }
}
