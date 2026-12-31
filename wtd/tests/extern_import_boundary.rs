//! AO-EXTERN-AUTHORITY-ACROSS-IMPORTS-01 — the `غير_آمن` boundary survives
//! a module boundary.
//!
//! Same-unit `خارجي` calls are already gated (`Calling external function ...
//! requires an explicit unsafe block`, E20004). The import path copied only
//! `(name, params, return)` through `for_each_function` and redefined the
//! callee as a plain `Function`, so an imported extern became callable
//! WITHOUT `غير_آمن`. Measured before the fix (`.temp/probe57/imp/`): a
//! two-file program calling an imported extern compiled with exit 0.
//!
//! These cells drive the real binary, because import resolution is a property
//! of the pipeline (parser → analyzer → lowering), not of any single pass.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const UNSAFE_SENTENCE: &str = "requires an explicit unsafe block";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shahin-extern-import-{}-{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn run(dir: &Path) -> (i32, String) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let out = Command::new(exe)
        .arg("--stop-after")
        .arg("ir")
        .arg("main.sha")
        .current_dir(dir)
        .output()
        .expect("spawn compiler");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn imported_extern_call_without_unsafe_is_rejected() {
    let dir = scratch("reject");
    fs::write(
        dir.join("lib.sha"),
        "خارجي دالة خارجية_جمع(أ: عدد, ب: عدد) -> عدد\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    رجع خارجية_جمع(1, 2)\n}\n",
    )
    .unwrap();

    let (code, text) = run(&dir);
    assert_ne!(code, 0, "compiler must stop:\n{}", text);
    assert!(
        text.contains(UNSAFE_SENTENCE),
        "an imported extern is still an extern; expected the unsafe-block rejection:\n{}",
        text
    );
}

#[test]
fn imported_extern_call_inside_unsafe_is_accepted() {
    let dir = scratch("accept");
    fs::write(
        dir.join("lib.sha"),
        "خارجي دالة خارجية_جمع(أ: عدد, ب: عدد) -> عدد\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    متغير ن: عدد\n    غير_امن {\n        ن = خارجية_جمع(1, 2)\n    }\n    رجع ن\n}\n",
    )
    .unwrap();

    let (code, text) = run(&dir);
    assert_eq!(code, 0, "unsafe block must authorize the call:\n{}", text);
    assert!(
        !text.contains(UNSAFE_SENTENCE),
        "unexpected rejection:\n{}",
        text
    );
}

#[test]
fn imported_ordinary_function_stays_safe() {
    let dir = scratch("plain");
    fs::write(
        dir.join("lib.sha"),
        "عام دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    رجع جمع(1, 2)\n}\n",
    )
    .unwrap();

    let (code, text) = run(&dir);
    assert_eq!(code, 0, "a non-extern import is safe to call:\n{}", text);
    assert!(
        !text.contains(UNSAFE_SENTENCE),
        "unexpected rejection:\n{}",
        text
    );
}

/// The imported module is parsed with the stdlib header prepended, so its
/// analyzer also exports every stdlib extern. Those are shared prelude API,
/// not the module's own surface: copying them would make ANY import silently
/// require `غير_آمن` for ordinary stdlib calls (measured E20004 on `نص_ابحث`
/// after a plain import, `.temp/probe58/main_after_import.sha`).
#[test]
fn importing_a_module_does_not_make_stdlib_calls_unsafe() {
    let dir = scratch("prelude-safe");
    let stdlib = dir.join("stdlib");
    fs::create_dir_all(&stdlib).unwrap();
    fs::write(
        stdlib.join("نصوص.sha"),
        "خارجي دالة نص_ابحث(النص: نص, الجزء: نص) -> عدد\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib.sha"),
        "عام دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    متغير م = جمع(1, 2)\n    متغير ن = نص_ابحث(\"abc\", \"b\")\n    رجع ن\n}\n",
    )
    .unwrap();

    let (code, text) = run(&dir);
    assert_eq!(
        code, 0,
        "a stdlib prelude call must stay safe after an import:\n{}",
        text
    );
    assert!(
        !text.contains(UNSAFE_SENTENCE),
        "unexpected rejection:\n{}",
        text
    );
}

/// Same layout, but the extern is the module's own declaration — the boundary
/// must survive even when a stdlib prelude is also present.
#[test]
fn imported_extern_stays_unsafe_even_with_a_prelude() {
    let dir = scratch("prelude-extern");
    let stdlib = dir.join("stdlib");
    fs::create_dir_all(&stdlib).unwrap();
    fs::write(
        stdlib.join("نصوص.sha"),
        "خارجي دالة نص_ابحث(النص: نص, الجزء: نص) -> عدد\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib.sha"),
        "خارجي دالة خارجية_جمع(أ: عدد, ب: عدد) -> عدد\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.sha"),
        "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    رجع خارجية_جمع(1, 2)\n}\n",
    )
    .unwrap();

    let (code, text) = run(&dir);
    assert_ne!(code, 0, "compiler must stop:\n{}", text);
    assert!(
        text.contains(UNSAFE_SENTENCE),
        "the module's own extern is still an extern:\n{}",
        text
    );
}
