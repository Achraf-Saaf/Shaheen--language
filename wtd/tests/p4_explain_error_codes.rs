//! P4 — Error explainer coverage for registered diagnostic codes.
//!
//! Verifies that `--explain` works for every registered code (including those
//! without a markdown file) and that `--list-errors` advertises them, even when
//! the compiler is invoked from a directory that does not contain docs/errors.

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn shahin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shahin"))
}

fn listed_error_codes() -> Vec<String> {
    let dir = tempdir().expect("tempdir");
    let out = shahin()
        .arg("--list-errors")
        .current_dir(dir.path())
        .output()
        .expect("spawn shahin");
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let text = String::from_utf8_lossy(&out.stdout);
    let codes: Vec<String> = text
        .lines()
        .filter_map(|line| line.strip_prefix("  - "))
        .map(|code| code.trim().to_string())
        .filter(|code| !code.is_empty())
        .collect();
    assert!(!codes.is_empty(), "--list-errors listed no codes:\n{text}");
    codes
}

#[test]
fn explain_registered_code_works_outside_repo() {
    let dir = tempdir().expect("tempdir");
    let out = shahin()
        .args(["--explain", "E30001"])
        .current_dir(dir.path())
        .output()
        .expect("spawn shahin");
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("E30001"), "{text}");
    assert!(text.contains("OWN_CANNOT_MOVE"), "{text}");
}

#[test]
fn list_errors_includes_registered_codes() {
    let dir = tempdir().expect("tempdir");
    let out = shahin()
        .arg("--list-errors")
        .current_dir(dir.path())
        .output()
        .expect("spawn shahin");
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("E30001"), "{text}");
}

#[test]
fn explain_detailed_codes_works_outside_repo() {
    let cases = [
        ("E20001", "SEM_UNDEFINED_VARIABLE"),
        ("E20002", "SEM_ALREADY_DEFINED"),
        ("E20003", "SEM_TYPE_INFERENCE_FAILED"),
        ("E20013", "SEM_CONST_NOT_CONST_EXPR"),
        ("E20014", "SEM_CONST_OVERFLOW"),
        ("E20015", "SEM_CONST_DIVISION_BY_ZERO"),
        ("E20016", "SEM_CONST_UNKNOWN_NAME"),
        ("E20017", "SEM_CONST_INVALID_OPERATION"),
        ("E30002", "OWN_CANNOT_BORROW"),
        ("E30003", "OWN_USE_AFTER_MOVE"),
        ("E40001", "MIR_INVALID_BLOCK"),
        ("E40002", "MIR_INVALID_TERMINATOR"),
    ];

    for (code, constant_name) in cases {
        let dir = tempdir().expect("tempdir");
        let out = shahin()
            .args(["--explain", code])
            .current_dir(dir.path())
            .output()
            .expect("spawn shahin");
        assert_eq!(
            out.status.code(),
            Some(0),
            "--explain {code} failed: {:?}",
            out
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(code), "{code}: missing code in output\n{text}");
        assert!(
            text.contains(constant_name),
            "{code}: missing constant name {constant_name} in output\n{text}"
        );
        assert!(
            text.contains("▶ Description"),
            "{code}: missing description section\n{text}"
        );
        assert!(text.contains("▶ Fix"), "{code}: missing fix section\n{text}");
        assert!(
            text.contains("▶ الاسم الثابت"),
            "{code}: missing constant-name section\n{text}"
        );
    }
}

#[test]
fn explain_unknown_code_fails() {
    let dir = tempdir().expect("tempdir");
    let out = shahin()
        .args(["--explain", "E99999"])
        .current_dir(dir.path())
        .output()
        .expect("spawn shahin");
    assert_ne!(out.status.code(), Some(0));
}

#[test]
fn explain_fallback_code_works_outside_repo() {
    let dir = tempdir().expect("tempdir");
    let out = shahin()
        .args(["--explain", "E10001"])
        .current_dir(dir.path())
        .output()
        .expect("spawn shahin");
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("E10001"), "{text}");
    assert!(text.contains("▶ Description"), "{text}");
    assert!(text.contains("▶ Fix"), "{text}");
}

#[test]
fn every_listed_code_can_be_explained() {
    let dir = tempdir().expect("tempdir");
    for code in listed_error_codes() {
        let out = shahin()
            .args(["--explain", &code])
            .current_dir(dir.path())
            .output()
            .expect("spawn shahin");
        assert_eq!(
            out.status.code(),
            Some(0),
            "--list-errors lists {code}, but --explain {code} failed: {:?}",
            out
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains(&code),
            "--explain {code} output does not name the code:\n{text}"
        );
    }
}

#[test]
fn every_explained_code_is_listed() {
    let listed = listed_error_codes();

    for code in shahin::diagnostic::error_codes::ALL {
        let code = code.as_str();
        assert!(
            listed.iter().any(|c| c.as_str() == code),
            "registered code {code} is explainable but missing from --list-errors"
        );
    }

    let docs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/errors");
    for entry in std::fs::read_dir(&docs_dir).expect("read docs/errors") {
        let path = entry.expect("read docs/errors entry").path();
        if path.extension().map_or(false, |ext| ext == "md") {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .expect("doc file name");
            if stem.eq_ignore_ascii_case("README") {
                continue;
            }
            let code = stem.to_uppercase();
            assert!(
                listed.iter().any(|c| c == &code),
                "doc docs/errors/{stem}.md is explainable but {code} is missing from --list-errors"
            );
        }
    }
}

#[test]
fn explain_detailed_code_message_and_fix() {
    let cases = [
        ("E20001", "المترجم لم يتمكن من العثور على متغير", "عرّف المتغير"),
        ("E20002", "المترجم وجد تعريفًا مكررًا", "غيّر اسم"),
        ("E20003", "المترجم لم يتمكن من استنتاج نوع", "أضف تلميح نوع"),
        ("E20013", "يظهر بناء لا يمكن تقييمه وقت الترجمة", "استبدل البناء المخالف"),
        ("E20014", "تعبير ثابت يتجاوز نطاق", "اختر قيمة أصغر"),
        ("E20015", "تعبير ثابت يجري قسمة", "تأكد من أن المقسوم عليه"),
        ("E20016", "تعبير ثابت يشير إلى اسم", "عرّف الاسم كـ"),
        ("E20017", "معامل binary ثابت يُطبّق", "استخدم معاملًا مدعومًا"),
        ("E30001", "المترجم منع نقل قيمة", "استخدم نوعًا قابلاً للنسخ"),
        ("E30002", "المترجم منع استعارة", "أعد هيكلة الكود"),
        ("E30003", "المترجم اكتشف استخدام قيمة بعد نقلها", "استخدم نوعًا قابلاً للنسخ"),
        ("E40001", "المترجم اكتشف كتلة MIR (MIR block) غير صالحة", "تأكد من أن كل مسار"),
        ("E40002", "المترجم اكتشف كتلة MIR بدون terminator", "تأكد من أن كل مسار"),
    ];

    for (code, message_snippet, fix_snippet) in cases {
        let dir = tempdir().expect("tempdir");
        let out = shahin()
            .args(["--explain", code])
            .current_dir(dir.path())
            .output()
            .expect("spawn shahin");
        assert_eq!(out.status.code(), Some(0), "--explain {code} failed: {:?}", out);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains(message_snippet),
            "{code}: missing message snippet {message_snippet:?}\n{text}"
        );
        assert!(
            text.contains(fix_snippet),
            "{code}: missing fix snippet {fix_snippet:?}\n{text}"
        );
    }
}
