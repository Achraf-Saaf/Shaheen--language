//! E4 (#164) — the nine G2 rows with a shared verdict and divergent diagnostic
//! sets, pinned as a measurement rather than described in prose.
//!
//! `docs/compiler/AO-E4-DIAGNOSTIC-DIFF-10-ROWS.md` classifies each of the nine
//! programs in the G2 corpus (146 programs) whose two routes both reach
//! `invalid` but report different error sets. (`src/stdlib/عمليات.sha` was the
//! tenth before E2/#68 closed the legacy `نجاح`/`فشل` signature gap: its two
//! routes now AGREE, so it left this bucket.) The E4 decision is that this is
//! **diagnostic debt, not a ratification condition** — which is only honest if
//! the safety property underneath it is itself pinned: on every one of the nine,
//! *both* routes must stay `invalid`, and the bucket must stay
//! `SAME_VERDICT_DIFF_SET` (a shared verdict). If any row ever becomes a split
//! verdict (`old valid => new invalid` or the reverse), that is a new defect and
//! this cell must go red, not be silently re-waived.
//!
//! The cell does not pin the diagnostic *text* or the error counts: those are
//! the debt itself, and pinning them would freeze the divergence rather than
//! disclose it. It pins the machine lines (`[COMPARE] semantic`, `[COMPARE]
//! outcome`) and the positive-evidence declaration (`ownership: RUN`), the
//! same signals the G2 harness requires (#86).
//!
//! Working directory: the corpus programs import repository-wide modules
//! (`استورد "compiler/ast"`) which the shared resolver finds through its CWD
//! fallback, so the child runs in the crate root. Running from a scratch
//! directory adds spurious `تعذر إيجاد الملف` diagnostics (the E4 instrument
//! correction in `.temp/uni_parity/run_g2.sh`); the verdicts were measured
//! identical from both cwds, but this cell wants the program's own diagnostics.

use std::path::PathBuf;
use std::process::Command;

const NINE_ROWS: &[&str] = &[
    "compiler/ast_printer.sha",
    "compiler/ast_validator.sha",
    // `compiler/combined_self_host.sha` left this bucket when the arena route
    // started reaching `valid` (front-end type resolution + backend fixes);
    // it is no longer a shared-verdict row, so it is no longer pinned here.
    "compiler/lexer.sha",
    // `compiler/self_host.sha` left this bucket the same way: both routes now
    // reach `valid` with 0 errors (`same=true`); its `EVIDENCE-DRIFT` is the
    // evidence axis (AST/MIR/LLVM IR differ by design in this harness), not a
    // verdict split. It is pinned as agreeing-valid in the second test below.
    "src/stdlib/قوائم.sha",
    "src/stdlib/متجهات.sha",
    "src/stdlib/مزامنة.sha",
    "src/stdlib/مفاتيح.sha",
];

fn run_compare(rel: &str) -> (String, Option<i32>) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source = root.join(rel);
    assert!(source.is_file(), "corpus program missing: {}", rel);
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--compare")
        .arg(&source)
        .current_dir(&root)
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run shahin --compare");
    (
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
        out.status.code(),
    )
}

#[test]
fn every_same_verdict_diff_set_row_stays_invalid_on_both_routes() {
    let mut failures = Vec::new();
    for rel in NINE_ROWS {
        let (out, code) = run_compare(rel);
        let semantic = out
            .lines()
            .find(|l| l.starts_with("[COMPARE] semantic old="))
            .unwrap_or("<missing semantic line>");
        let outcome = out
            .lines()
            .find(|l| l.starts_with("[COMPARE] outcome="))
            .unwrap_or("<missing outcome line>");

        // `same=false` is the harness's full semantic equality (verdict AND error
        // set). Paired with `old=new=invalid` it is exactly the G2 bucket
        // SAME_VERDICT_DIFF_SET: one verdict, two diagnostic sets.
        let both_invalid = semantic.contains("old=invalid") && semantic.contains("new=invalid");
        let error_sets_differ = semantic.ends_with("same=false");
        let both_failed = outcome.starts_with("[COMPARE] outcome=BOTH-FAILED");
        let ownership_run = out.contains("ownership: RUN");
        let refused = code.is_some_and(|c| c != 0);

        if !(both_invalid && error_sets_differ && both_failed && ownership_run && refused) {
            failures.push(format!(
                "{rel}: both_invalid={both_invalid} error_sets_differ={error_sets_differ} \
                 both_failed={both_failed} ownership_run={ownership_run} refused={refused} \
                 rc={code:?}\n  {semantic}\n  {outcome}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "the E4 nine-row verdict-parity pin drifted (a shared verdict must not \
         become a split one):\n{}",
        failures.join("\n")
    );
}

/// Rows that left the `SAME_VERDICT_DIFF_SET` bucket by reaching full semantic
/// agreement on BOTH routes must not silently drift back to a split verdict or
/// to differing diagnostic sets. `EVIDENCE-DRIFT` (AST/MIR/LLVM IR evidence
/// differs by design) is the expected outcome for an accepted program; only
/// the verdict axis is pinned here.
#[test]
fn moved_rows_agree_valid_on_both_routes() {
    let mut failures = Vec::new();
    for rel in &["compiler/self_host.sha"] {
        let (out, _code) = run_compare(rel);
        let semantic = out
            .lines()
            .find(|l| l.starts_with("[COMPARE] semantic old="))
            .unwrap_or("<missing semantic line>");
        let outcome = out
            .lines()
            .find(|l| l.starts_with("[COMPARE] outcome="))
            .unwrap_or("<missing outcome line>");
        let both_valid_zero = semantic.contains("old=valid errors=0 new=valid errors=0 same=true");
        let agreeing_outcome =
            outcome.starts_with("[COMPARE] outcome=EVIDENCE-DRIFT")
                || outcome.starts_with("[COMPARE] outcome=MATCH");
        let ownership_run = out.contains("ownership: RUN");
        if !(both_valid_zero && agreeing_outcome && ownership_run) {
            failures.push(format!(
                "{rel}: both_valid_zero={both_valid_zero} agreeing_outcome={agreeing_outcome} \
                 ownership_run={ownership_run}\n  {semantic}\n  {outcome}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "a moved-to-agree row drifted off the verdict axis:\n{}",
        failures.join("\n")
    );
}
