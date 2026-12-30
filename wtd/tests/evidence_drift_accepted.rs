//! Formal acceptance of the EVIDENCE-DRIFT cases (DECISION-EVIDENCE-DRIFT-ACCEPTED-01).
//!
//! The curated compare corpus contains text-only representation differences
//! (AST / MIR / LLVM IR) that do not change the verdict axis. Those cases are
//! recorded as `EVIDENCE-DRIFT` and are accepted as non-defects. This test
//! pins two invariants:
//!
//! 1. `VERDICT-DIFF` count is 0 across the curated corpus.
//! 2. The set of `EVIDENCE-DRIFT` cases equals the frozen registry in
//!    `tests/phase4/evidence_drift_accepted.txt`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_list(name: &str) -> Vec<String> {
    let path = manifest_dir().join("tests/phase4").join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn compare(path: &PathBuf) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--compare")
        .arg(path)
        .current_dir(manifest_dir())
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run shahin --compare");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), text)
}

fn outcome(text: &str) -> String {
    let marker = "[COMPARE] outcome=";
    let start = text.find(marker).unwrap_or_else(|| panic!("no machine outcome line:\n{}", tail(text)));
    let rest = &text[start + marker.len()..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    rest[..end].to_string()
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

#[test]
fn evidence_drift_verdict_diff_is_zero() {
    let corpus = read_list("evidence_drift_corpus.txt");
    let accepted = read_list("evidence_drift_accepted.txt");
    let accepted_set: BTreeSet<String> = accepted.into_iter().collect();

    assert!(!corpus.is_empty(), "curated corpus list is empty");
    assert!(!accepted_set.is_empty(), "accepted registry is empty");

    let mut evidence_drift: BTreeSet<String> = BTreeSet::new();

    for rel in &corpus {
        let path = manifest_dir().join(rel);
        assert!(path.is_file(), "corpus fixture missing: {}", path.display());
        let (code, text) = compare(&path);
        let o = outcome(&text);
        if o == "VERDICT-DIFF" {
            panic!("VERDICT-DIFF on {}: {code:?}\n{}", rel, tail(&text));
        }
        if o == "EVIDENCE-DRIFT" {
            evidence_drift.insert(rel.clone());
        }
        // Keep the exit-code contract honest.
        if o == "MATCH" {
            assert_eq!(code, Some(0), "{rel}: MATCH must exit 0");
        } else {
            assert_ne!(code, Some(0), "{rel}: non-MATCH must not exit 0");
        }
    }

    assert_eq!(
        evidence_drift, accepted_set,
        "EVIDENCE-DRIFT set differs from the frozen registry"
    );
}