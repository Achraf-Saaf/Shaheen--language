// D-3 / M3 (08-11-2026): regression cells for the LEGACY semantic route's
// source positions after the source-position sweep.
//
// The contract (docs/compiler/SH-UNIFICATION-01-D3-SOURCE-POSITION-CONTRACT.md
// §4): a printed position must name the real site of the offending node; an
// invented `(line, 1)` is forbidden; when no site exists, an honest absence is
// required. These cells pin four concrete facts:
//
//   1. a repeated declaration points at its own statement, not column 1;
//   2. an undefined identifier points at the identifier (this is the
//      `analyze_expression_inner` fallback fixed in this slice);
//   3. a repeated function points at its NAME (`دالة` at column 1, the name
//      at byte column 10) — proving positions are node spans, not a fixed 1;
//   4. trait coherence is a whole-program fact whose diagnostic model carries
//      no site — the row must appear with NO `-->` rather than a fabricated one.
//
// Columns are the compiler's byte columns (SourceManager::line_col), the same
// convention the arena summary prints.

use std::fs;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, source: &str) -> (String, i32) {
    let src = dir.join("program.sha");
    fs::write(&src, source).expect("write fixture");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--force")
        .arg(&src)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    (
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        out.status.code().unwrap_or(-1),
    )
}

/// The `--> file:line:col` line rendered for a coded row, if the renderer attached
/// one as the first non-blank line after it. Only `[error…]`/`[warn…]` rows count:
/// the same text also appears as a per-unit bullet with no position of its own.
fn position_after(log: &str, needle: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().collect();
    let i = lines
        .iter()
        .position(|l| (l.starts_with("[error") || l.starts_with("[warn")) && l.contains(needle))?;
    for next in &lines[i + 1..] {
        if next.trim().is_empty() {
            continue;
        }
        return next.trim().strip_prefix("--> ").map(|s| s.to_string());
    }
    None
}

#[test]
fn repeated_variable_points_at_its_own_statement() {
    let dir = tempfile::tempdir().expect("workspace");
    let (log, rc) = run(
        dir.path(),
        "دالة ف() {\n    متغير س: عدد = 1;\n    متغير س: عدد = 2;\n}\n",
    );
    assert_ne!(rc, 0, "the duplicate must still be rejected: {log}");
    let pos = position_after(&log, "معرّف مسبقاً").expect("E20002 carries a real site");
    assert!(
        pos.ends_with("program.sha:3:5"),
        "the repeated declaration's own span (line 3, byte column 5) must be \
         printed, not a fabricated column 1: {pos}"
    );
}

#[test]
fn undefined_identifier_points_at_the_identifier() {
    let dir = tempfile::tempdir().expect("workspace");
    // `    أرجع ص;` — `ص` starts at byte column 14 (4 spaces + 8 bytes + space).
    let (log, rc) = run(dir.path(), "دالة ف() {\n    أرجع ص;\n}\n");
    assert_ne!(
        rc, 0,
        "the undefined identifier must still be rejected: {log}"
    );
    let pos = position_after(&log, "المتغير 'ص' غير معرّف")
        .expect("E20001 must now name the identifier's own span");
    assert!(
        pos.ends_with("program.sha:2:14"),
        "the undefined reference's own site must be printed: {pos}"
    );
}

#[test]
fn repeated_function_points_at_the_name_not_at_column_1() {
    let dir = tempfile::tempdir().expect("workspace");
    let (log, rc) = run(dir.path(), "دالة ف() {}\nدالة ف() {}\n");
    assert_ne!(
        rc, 0,
        "the duplicate function must still be rejected: {log}"
    );
    let pos = position_after(&log, "معرّفة مسبقاً").expect("E20002 carries a real site");
    assert!(
        pos.ends_with("program.sha:2:10"),
        "the second function's NAME starts at byte column 10; `دالة` itself is \
         column 1, so a printed 1 would mean the span is the line, not the node: {pos}"
    );
}

#[test]
fn trait_coherence_keeps_an_honest_absence_instead_of_a_fabricated_site() {
    let dir = tempfile::tempdir().expect("workspace");
    let (log, _rc) = run(
        dir.path(),
        "صفة قابل_للطباعة { دالة اطبع(ذات) كـ نص }\n\
         هيكل نقطة { س: عدد }\n\
         تطبيق قابل_للطباعة لـ نقطة { دالة اطبع(ذات) كـ نص { أرجع \"أ\" } }\n\
         تطبيق قابل_للطباعة لـ نقطة { دالة اطبع(ذات) كـ نص { أرجع \"ب\" } }\n",
    );
    assert!(
        log.contains("تطبيق مكرر"),
        "the duplicate impl must still be reported: {log}"
    );
    assert!(
        position_after(&log, "تطبيق مكرر").is_none(),
        "trait coherence carries no source site in its diagnostic model; an \
         honest absence is required, and an invented position is the defect: {log}"
    );
}
