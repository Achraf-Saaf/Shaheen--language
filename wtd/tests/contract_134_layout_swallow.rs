// Acceptance + regression tests for CONTRACT-134 (#134) — the layout swallow.
//
// Decision context (SH-UNIFICATION-01 phase 4, 2026-11-06):
//   D-2 — a diagnostic identity is STRUCTURAL and stable (`E10005` +
//         `missing-statement-separator`); the Arabic text may change, the
//         identity may not.
//   D-3 — positions are REAL source positions from the lexer; a fabricated
//         `(line, 1)` is a defect, not a behaviour.
//
// What used to happen (witness .temp/slice138/w4.sha, measured 2026-11-06):
//
//     دالة عدّل(س: &متحرك عدد) {
//         *س = 3
//         *س = 4
//     }
//
//   `parse_expression` read the second `*` as a MULTIPLICATION continuation of
//   `*س = 3`, so the two stores became one expression and the second store
//   vanished with no diagnostic at all.
//
// What must happen now: `E10005` at the start of the swallowed statement.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

struct Run {
    log: String,
    artifact: bool,
}

fn run(cell: &str, code: &str) -> Run {
    let dir = std::env::temp_dir().join("contract_134").join(cell);
    let dir = dir.to_string_lossy().to_string();
    fs::create_dir_all(&dir).expect("create fixture dir");
    let src = format!("{}/input.sha", dir);
    fs::write(&src, code).expect("write fixture");

    // The compiler writes its temporary artifacts under TEMP/TMP. The machine
    // default (`the system temp dir`) is not writable for this user, which made every cell
    // fail with "Cannot create temporary file" instead of the behaviour under
    // test (measured 2026-11-06). Pin both to the cell's own directory.
    let output = Command::new(shahin_exe())
        .arg("--dump-gate-report")
        .arg("--arena")
        .current_dir(&dir)
        .env("TEMP", &dir)
        .env("TMP", &dir)
        .arg("input.sha")
        .output()
        .expect("run shahin");

    Run {
        log: format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
        artifact: PathBuf::from(format!("{}/output.exe", dir)).exists(),
    }
}

/// The measured witness: two deref stores, no separators.
const TWO_STORES_NO_SEPARATOR: &str = "دالة عدّل(س: &متحرك عدد) {\n    *س = 3\n    *س = 4\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = 0\n    عدّل(&متحرك ج)\n    أرجع ج\n}\n";

/// The control: the same program WITH the explicit separator.
const TWO_STORES_WITH_SEPARATOR: &str =
    "دالة عدّل(س: &متحرك عدد) {\n    *س = 3;\n    *س = 4;\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = 0\n    عدّل(&متحرك ج)\n    أرجع ج\n}\n";

// ── (1) the swallowed statement is reported ──────────────────────────────

#[test]
fn a1_two_stores_without_a_separator_are_reported_as_e10005() {
    let r = run("a1_swallow", TWO_STORES_NO_SEPARATOR);
    assert!(
        r.log.contains("E10005"),
        "the swallowed second store must be reported (CONTRACT-134):\n{}",
        r.log
    );
    assert!(
        !r.artifact,
        "a program with a missing separator must not be compiled"
    );
}

#[test]
fn a2_the_identity_is_structural_not_textual() {
    let r = run("a2_identity", TWO_STORES_NO_SEPARATOR);
    // D-2: assert on the stable identity. The Arabic wording may be edited at
    // any time; this assertion must keep holding.
    assert!(
        r.log.contains("E10005"),
        "the stable code is the identity:\n{}",
        r.log
    );
}

#[test]
fn a3_the_position_is_a_real_source_position() {
    let r = run("a3_position", TWO_STORES_NO_SEPARATOR);
    // D-3: the second store sits on line 3, column 5 of the fixture.
    assert!(
        r.log.contains("E10005"),
        "diagnostic must be present to carry a position:\n{}",
        r.log
    );
    let has_real_position = r
        .log
        .lines()
        .any(|l| l.contains("E10005") && l.contains("3:5"))
        || r.log.lines().any(|l| l.contains(":3:5"));
    assert!(
        has_real_position,
        "the diagnostic must carry the REAL (line, column) of the swallowed \
         statement (D-3), not a fabricated one:\n{}",
        r.log
    );
}

// ── (2) the control still compiles ───────────────────────────────────────

#[test]
fn a4_explicit_separators_are_accepted() {
    let r = run("a4_control", TWO_STORES_WITH_SEPARATOR);
    assert!(
        !r.log.contains("E10005"),
        "an explicit `;` must not be reported:\n{}",
        r.log
    );
    assert!(
        r.artifact,
        "the control program must still compile:\n{}",
        r.log
    );
}

// ── (3) regression guards: legal layouts stay legal ──────────────────────

#[test]
fn r1_block_end_is_not_a_missing_separator() {
    let code = "دالة رئيسية() -> عدد {\n    متغير أ = 5\n    أرجع أ\n}\n";
    let r = run("r1_block_end", code);
    assert!(
        !r.log.contains("E10005"),
        "a statement terminated by `}}` is complete:\n{}",
        r.log
    );
    assert!(r.artifact, "the program must compile:\n{}", r.log);
}

#[test]
fn r2_function_after_statement_is_not_a_missing_separator() {
    let code = "دالة رئيسية() -> عدد {\n    متغير أ = 5\n    أرجع أ\n}\n\
دالة أخرى() -> عدد {\n    أرجع 1\n}\n";
    let r = run("r2_next_def", code);
    assert!(
        !r.log.contains("E10005"),
        "a following definition is a terminator:\n{}",
        r.log
    );
}

#[test]
fn r3_multiplication_inside_one_expression_is_untouched() {
    // `2 * 3` on the SAME line must still be a multiplication.
    let code = "دالة رئيسية() -> عدد {\n    متغير أ = 2 * 3\n    أرجع أ\n}\n";
    let r = run("r3_product", code);
    assert!(
        !r.log.contains("E10005"),
        "a same-line `*` is a product, not a new statement:\n{}",
        r.log
    );
    assert!(r.artifact, "the program must compile:\n{}", r.log);
}

#[test]
fn r4_unrelated_syntax_identities_are_intact() {
    // D-2 regression: E10001/E10003 keep their identity.
    let code = "دالة رئيسية() -> عدد {\n    متغير أ = 5\n";
    let r = run("r4_unclosed", code);
    assert!(
        r.log.contains("E10003"),
        "the unclosed-block identity (D-1) must not change:\n{}",
        r.log
    );
    assert!(
        !r.log.contains("E10005"),
        "an unclosed block is not a missing separator:\n{}",
        r.log
    );
}
