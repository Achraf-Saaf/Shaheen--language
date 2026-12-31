//! B28 — controls for the four ownership defects found by B27.
//!
//! Frozen preregistration: `.temp/regress/w21_option_b/PREREGISTRATION_B28.md`
//! (`071476fc34777c984a7c8a873b55b849bb56a23321782858791f9d8cff90ca33`).
//! Reference pair: `.temp/regress/w21_option_b/freeze/b28_pre/`.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.
//!
//! Every cell runs the real compiler twice (legacy and `--arena`). The controls
//! pin the fixed behaviour, not the defect: B27's "findings still reproduce"
//! witness is replaced here by "the findings are closed".

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// F1 — the census shape: a mutable borrow, a store through it, a read of the
/// owner. Printed `5` on both routes before B28.
const F1_MUTABLE_STORE: &str = r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ر = &متحرك س
    *ر = 7
    اطبع(س)
    أرجع 0
}
"#;

/// F1 — a copy taken before the store must keep the old value; the owner must
/// observe the store. The sum is computed in the same block as the store, so
/// a constant map that survives the deref folds it to `5 + 5`; the copy read
/// then proves the copy itself was not retargeted.
const F1_COPY_BEFORE_STORE: &str = r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ص = س
    متغير ر = &متحرك س
    *ر = 7
    متغير مجموع = ص + س
    اطبع(مجموع)
    اطبع(ص)
    أرجع 0
}
"#;

/// F2 — a legal raw-pointer local and a legal extern signature. Arena refused
/// it with `OGA-DROP-MISSING-DROP` (type id 11, `registered is_drop`).
const F2_POINTER_EXTERN: &str = r#"خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

دالة رئيسية() -> عدد {
    متغير ع: مؤشر
    غير_آمن {
        ع = ذاكرة_احصل(16)
    }
    غير_آمن {
        ذاكرة_أرجع(ع)
    }
    أرجع 0
}
"#;

/// F2 — the local annotation alone must be Copy/no-Drop: the pointer is
/// acquired but never passed anywhere, so acceptance depends on the annotated
/// local, not on the extern parameter resolution exercised above.
const F2_POINTER_ANNOTATION: &str = r#"خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر

دالة رئيسية() -> عدد {
    متغير ع: مؤشر
    غير_آمن {
        ع = ذاكرة_احصل(8)
    }
    أرجع 0
}
"#;

/// F3 — use after a move into `مصفوفة_أضف_نقل`. Arena refused with no code.
const F3_USE_AFTER_MOVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ق = 30
    مصفوفة_أضف_نقل(م, ق)
    اطبع(ق)
    أرجع 0
}
"#;

/// F4a — the append result aliases its target and is used as a later append
/// destination. Both routes reported the structural `errorE40001`.
const F4_ALIAS_DESTINATION: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ن = مصفوفة_أضف(م, 30)
    متغير ق = 40
    مصفوفة_أضف_نقل(ن, ق)
    أرجع 0
}
"#;

/// F4b — a reference to a function-local escapes through `return`. Legacy
/// reported `errorE40001` twice.
const F4_DANGLING_RETURN: &str = r#"دالة مرجع() -> &عدد {
    متغير س = 5
    أرجع &س
}
دالة رئيسية() -> عدد {
    اطبع(*مرجع())
    أرجع 0
}
"#;

/// F4c — a move while a shared borrow is live. This stays on the MIR/NLL
/// channel (`errorE40001`): it is a structural MIR ownership condition, and
/// the frozen `ownsec_copy_move_authority` contract pins that code.
const F4_BORROW_CONFLICT: &str = r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير ر = &اصل
    متغير م = اصل
    اطبع(م)
    أرجع 0
}
"#;

#[derive(Debug)]
struct Outcome {
    rc: i32,
    verdict: String,
    codes: Vec<String>,
    artifact: bool,
    stdout: Vec<String>,
    text: String,
}

fn is_code_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'
}

fn is_boundary(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => !(c.is_ascii_alphanumeric() || c == '-' || c == '_'),
    }
}

fn collect_codes(line: &str, out: &mut Vec<String>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !is_boundary(if i == 0 { None } else { Some(chars[i - 1]) }) {
            i += 1;
            continue;
        }
        let rest: String = chars[i..].iter().collect();
        if let Some(tail) = rest.strip_prefix("errorE") {
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 5 {
                out.push(format!("errorE{digits}"));
                i += 6 + digits.len();
                continue;
            }
        }
        if let Some(tail) = rest.strip_prefix('E') {
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 5 {
                let after = tail.chars().nth(5);
                if after.map_or(true, |c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
                    out.push(format!("E{digits}"));
                    i += 1 + digits.len();
                    continue;
                }
            }
        }
        let mut matched = None;
        for prefix in ["OGA-", "AO-ARENA-", "E-"] {
            if rest.starts_with(prefix) {
                let tail: String = rest[prefix.len()..]
                    .chars()
                    .take_while(|c| is_code_char(*c))
                    .collect();
                if !tail.is_empty() && tail.chars().any(|c| c.is_ascii_uppercase()) {
                    matched = Some(format!("{prefix}{tail}"));
                }
                break;
            }
        }
        if let Some(code) = matched {
            out.push(code);
            i += 1;
            continue;
        }
        i += 1;
    }
}

fn program_stdout(text: &str) -> Vec<String> {
    let rule = "=".repeat(18);
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line == rule {
            if inside {
                break;
            }
            inside = true;
            continue;
        }
        if inside && !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn run_case(name: &str, source: &str, arena: bool) -> Outcome {
    let dir = tempfile::tempdir().expect("B28 workspace");
    let path = dir.path().join(format!("{name}.sha"));
    fs::write(&path, source).expect("write B28 source");

    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env(
            "SHAHIN_STDLIB_DIR",
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/stdlib"),
        );
    if arena {
        command.arg("--arena");
    }
    let output = command.output().expect("run Shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let verdict = text
        .lines()
        .find_map(|line| line.split("[GATE-REPORT] verdict=").nth(1))
        .map(|rest| rest.split_whitespace().next().unwrap_or("").to_string())
        .unwrap_or_default();

    let mut codes = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("[GATE-OBL]") || trimmed.starts_with("[GATE-STATS]") {
            continue;
        }
        collect_codes(line, &mut codes);
    }
    codes.sort();
    codes.dedup();

    Outcome {
        rc: output.status.code().unwrap_or(-99),
        verdict,
        codes,
        artifact: dir.path().join("output.exe").exists(),
        stdout: program_stdout(&text),
        text,
    }
}

const ROUTES: [(&str, bool); 2] = [("legacy", false), ("arena", true)];

fn assert_accept(outcome: &Outcome, route: &str, case: &str, stdout: &[&str]) {
    assert_eq!(
        outcome.rc, 0,
        "{case} / {route} must be accepted:\n{}",
        outcome.text
    );
    assert_eq!(outcome.verdict, "Accept", "{case} / {route} gate verdict");
    assert!(outcome.artifact, "{case} / {route} must emit output.exe");
    assert!(
        outcome.codes.is_empty(),
        "{case} / {route} accepted but emitted codes {:?}:\n{}",
        outcome.codes,
        outcome.text
    );
    let want: Vec<String> = stdout.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        outcome.stdout, want,
        "{case} / {route} program stdout drifted:\n{}",
        outcome.text
    );
}

fn assert_refused(outcome: &Outcome, route: &str, case: &str, codes: &[&str]) {
    assert_ne!(
        outcome.rc, 0,
        "{case} / {route} must be refused:\n{}",
        outcome.text
    );
    assert!(
        !outcome.artifact,
        "{case} / {route} must not emit output.exe"
    );
    let want: Vec<String> = codes.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        outcome.codes, want,
        "{case} / {route} diagnostic codes drifted:\n{}",
        outcome.text
    );
    assert!(
        outcome.stdout.is_empty(),
        "{case} / {route} refused but ran:\n{}",
        outcome.text
    );
}

#[test]
fn b28_f1_mutable_borrow_store_is_observed_on_both_routes() {
    for (route, arena) in ROUTES {
        let outcome = run_case("f1_store", F1_MUTABLE_STORE, arena);
        assert_accept(&outcome, route, "F1 mutable store", &["7"]);
    }
}

#[test]
fn b28_f1_deref_store_does_not_fold_a_prior_copy() {
    for (route, arena) in ROUTES {
        let outcome = run_case("f1_copy", F1_COPY_BEFORE_STORE, arena);
        assert_accept(&outcome, route, "F1 copy before store", &["12", "5"]);
    }
}

#[test]
fn b28_f2_pointer_annotation_is_copy_and_drop_free() {
    let outcome = run_case("f2_annot", F2_POINTER_ANNOTATION, true);
    assert_accept(&outcome, "arena", "F2 pointer annotation", &[]);
}

#[test]
fn b28_f2_pointer_extern_signature_is_resolved() {
    for (route, arena) in ROUTES {
        let outcome = run_case("f2_extern", F2_POINTER_EXTERN, arena);
        assert_accept(&outcome, route, "F2 pointer extern", &[]);
    }
}

#[test]
fn b28_f3_arena_use_after_move_is_named() {
    let outcome = run_case("f3", F3_USE_AFTER_MOVE, true);
    assert_refused(
        &outcome,
        "arena",
        "F3 use after move",
        &["E30003"],
    );
    let legacy = run_case("f3_legacy", F3_USE_AFTER_MOVE, false);
    assert_refused(&legacy, "legacy", "F3 use after move", &["errorE30003"]);
}

#[test]
fn b28_f3_every_arena_nll_refusal_line_is_named() {
    let outcome = run_case("f3_lines", F3_USE_AFTER_MOVE, true);
    let mut refusal_lines = 0usize;
    for line in outcome.text.lines() {
        if !line.contains("خطأ ملكية") && !line.contains("Moved Value") {
            continue;
        }
        refusal_lines += 1;
        assert!(
            line.contains("E30003"),
            "arena refusal line has no code: {line}"
        );
    }
    assert!(
        refusal_lines > 0,
        "expected an arena refusal line:\n{}",
        outcome.text
    );
}

#[test]
fn b28_f4_push_alias_uses_its_own_code() {
    for (route, arena) in ROUTES {
        let outcome = run_case("f4_alias", F4_ALIAS_DESTINATION, arena);
        assert_refused(&outcome, route, "F4 push alias", &["errorE40012"]);
        assert!(
            !outcome.text.contains("errorE40001"),
            "{route} must not reuse the structural MIR code:\n{}",
            outcome.text
        );
    }
}

#[test]
fn b28_f4_dangling_return_uses_its_own_code() {
    let outcome = run_case("f4_dangling", F4_DANGLING_RETURN, false);
    assert_refused(&outcome, "legacy", "F4 dangling return", &["errorE30013"]);
    assert!(
        !outcome.text.contains("errorE40001"),
        "dangling return must not reuse the structural MIR code:\n{}",
        outcome.text
    );
}

#[test]
fn b28_f4_mir_channel_and_dangling_are_distinct() {
    let borrow = run_case("f4_borrow", F4_BORROW_CONFLICT, false);
    assert_refused(&borrow, "legacy", "F4 borrow conflict", &["errorE40001"]);
    let dangling = run_case("f4_dangling2", F4_DANGLING_RETURN, false);
    assert_refused(&dangling, "legacy", "F4 dangling return", &["errorE30013"]);
    assert_ne!(
        borrow.codes, dangling.codes,
        "the MIR/NLL channel and a dangling reference must not share one code"
    );
}

#[test]
fn b28_diagnostic_numbers_are_unique() {
    let source = include_str!("../src/diagnostic.rs");
    let mut mir = std::collections::BTreeMap::new();
    let mut ownership = std::collections::BTreeMap::new();
    for line in source.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("pub const ") else {
            continue;
        };
        let Some((name, declaration)) = rest.split_once(':') else {
            continue;
        };
        let name = name.trim();
        // `NAME: ErrorCode = ErrorCode::mir(N);` — the right-hand side starts
        // after the `=`, not after the type annotation.
        let Some((_, value)) = declaration.split_once('=') else {
            continue;
        };
        let value = value.trim();
        for (prefix, table) in [
            ("ErrorCode::mir(", &mut mir),
            ("ErrorCode::ownership(", &mut ownership),
        ] {
            if let Some(tail) = value.strip_prefix(prefix) {
                let number: usize = tail
                    .split(')')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("{name} has an unparsable code {value:?}"));
                if let Some(previous) = table.insert(number, name) {
                    panic!("{prefix}{number}) is defined twice: {previous} and {name}");
                }
            }
        }
    }
    assert_eq!(mir.get(&12), Some(&"MIR_ARRAY_PUSH_ALIAS"));
    assert_eq!(ownership.get(&13), Some(&"OWN_DANGLING_REFERENCE"));
    assert!(
        mir.len() >= 12 && ownership.len() >= 13,
        "expected the full ownership/MIR number tables, got {} and {}",
        ownership.len(),
        mir.len()
    );
}
