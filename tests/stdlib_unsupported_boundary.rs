//! AO-STDLIB-UNSUPPORTED-BOUNDARY-01 — when a stdlib declaration has no backend,
//! say so; do not blame the ownership signature table or an undefined variable.
//!
//! Measured on the current tree: `مصفوفة_كبر` is declared in `مصفوفة.sha`
//! but has no supported lowering/runtime route. Both compiler paths must reject
//! it as an unsupported stdlib operation (not as an ownership-table gap or an
//! undefined name).
//!
//! The authority for the supported half is `builtin_registry::is_builtin`
//! itself, so the two halves cannot drift apart: registering a name moves it to
//! the supported side in the same edit that gives it a lowering.
//!
//! The last two cells hold the boundary the other way: importing a module must
//! not hand the main unit the stdlib's *authority* (`.temp/probe58/no_runtime/
//! capacity_after_import.sha` previously measured a call to an undefined
//! symbol), and an unsupported name must still be rejected after an import.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const UNSUPPORTED_FRAGMENT: &str = "غير مدعومة في هذه النسخة";
const SIGNATURE_GAP: &str = "توقيع الملكية مفقود";
const UNDEFINED: &str = "متغير غير معرّف";

/// Hermetic prelude: supported text builtins, one runtime-less array
/// declaration, and one release entry point (no front-end release model).
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shahin-stdlib-unsupported-{}-{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("stdlib")).expect("create scratch dir");
    fs::write(
        dir.join("stdlib").join("نصوص.sha"),
        "خارجي دالة نص_ابحث(النص: نص, الجزء: نص) -> عدد\n\
         خارجي دالة نص_كرر(النص: نص, العدد: عدد) -> نص\n\
         خارجي دالة نص_تقسيم(النص: نص, الفاصل: نص) -> مصفوفة<نص>\n\
         خارجي دالة نص_حرر(النص: نص)\n",
    )
    .unwrap();
    fs::write(
        dir.join("stdlib").join("مصفوفة.sha"),
        "خارجي دالة مصفوفة_كبر(م: مصفوفة, سعة_جديد: عدد)\n",
    )
    .unwrap();
    dir
}

fn run(dir: &Path, arena: bool, src: &str) -> (i32, String) {
    fs::write(dir.join("main.sha"), src).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--stop-after").arg("ir");
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg("main.sha")
        .current_dir(dir)
        .output()
        .expect("spawn compiler");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn legacy_says_unsupported_not_signature_gap() {
    let dir = scratch("legacy");
    let src = "دالة رئيسية() -> عدد {\n    متغير م: مصفوفة<عدد> = [1, 2]\n    مصفوفة_كبر(م, 4)\n    رجع 0\n}\n";
    let (code, text) = run(&dir, false, src);
    assert_ne!(
        code, 0,
        "an unimplemented operation must stay rejected:\n{text}"
    );
    assert!(
        text.contains(UNSUPPORTED_FRAGMENT),
        "the declaration exists; only the backend is missing:\n{text}"
    );
    assert!(
        !text.contains(SIGNATURE_GAP),
        "this is not a compiler registration gap:\n{text}"
    );
}

#[test]
fn arena_says_unsupported_not_undefined_variable() {
    let dir = scratch("arena");
    let src = "دالة رئيسية() -> عدد {\n    متغير م: مصفوفة<عدد> = [1, 2]\n    مصفوفة_كبر(م, 4)\n    رجع 0\n}\n";
    let (code, text) = run(&dir, true, src);
    assert_ne!(
        code, 0,
        "an unimplemented operation must stay rejected:\n{text}"
    );
    assert!(
        text.contains(UNSUPPORTED_FRAGMENT),
        "the arena must give the same diagnosis as the legacy path:\n{text}"
    );
    assert!(
        !text.contains(UNDEFINED),
        "the name is declared in the prelude, not undefined:\n{text}"
    );
}

#[test]
fn registered_builtins_in_the_same_prelude_stay_accepted() {
    let dir = scratch("supported");
    let src = "دالة رئيسية() -> عدد {\n    متغير ن = نص_ابحث(\"abc\", \"b\")\n    متغير مكرر = نص_كرر(\"A\", 3)\n    متغير مقسم = نص_تقسيم(\"a,b\", \",\")\n    رجع ن\n}\n";
    for arena in [false, true] {
        let (code, text) = run(&dir, arena, src);
        assert_eq!(
            code, 0,
            "registered functions are supported (arena={arena}):\n{text}"
        );
        assert!(
            !text.contains(UNSUPPORTED_FRAGMENT),
            "unexpected rejection:\n{text}"
        );
    }
}

#[test]
fn release_entry_point_is_unsupported_not_a_signature_gap() {
    let dir = scratch("release");
    let src = "دالة رئيسية() -> عدد {\n    نص_حرر(\"س\")\n    رجع 0\n}\n";
    let (code, text) = run(&dir, false, src);
    assert_ne!(
        code, 0,
        "release without a release model must stay rejected:\n{text}"
    );
    assert!(
        text.contains(UNSUPPORTED_FRAGMENT),
        "declared but not authorized: the message must say so:\n{text}"
    );
    assert!(
        !text.contains(SIGNATURE_GAP),
        "not a registration gap:\n{text}"
    );
}

/// The AO-E30003 contract is untouched: a name that is nowhere declared still
/// reports the signature-table fact (E30010), never "unsupported stdlib".
#[test]
fn unknown_user_name_keeps_the_signature_contract() {
    let dir = scratch("unknown");
    let src = "دالة رئيسية() -> عدد {\n    متغير س = غير_موجودة(1)\n    رجع س\n}\n";
    let (code, text) = run(&dir, false, src);
    assert_ne!(code, 0, "must stay rejected:\n{text}");
    assert!(
        text.contains("E30010"),
        "an unknown name keeps the documented E30010 contract:\n{text}"
    );
    assert!(
        !text.contains(UNSUPPORTED_FRAGMENT),
        "a name that is not a stdlib declaration is not 'unsupported stdlib':\n{text}"
    );
}

/// The measured leak: the imported file is analyzed with the whole prelude
/// prepended, so its ownership-signature and return-type tables hold every
/// stdlib declaration. Copying those into the main unit gave unsupported names
/// a signature, which is exactly what the missing-signature branch tests for --
/// the call then lowered to a symbol with no runtime definition.
#[test]
fn importing_a_module_does_not_authorize_unsupported_stdlib_names() {
    let dir = scratch("import_leak");
    fs::write(
        dir.join("lib.sha"),
        "عام دالة مرحب(ن: نص) -> نص {\n    رجع ن\n}\n",
    )
    .unwrap();
    let src = "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    متغير م: مصفوفة<عدد> = [1, 2]\n    مصفوفة_كبر(م, 4)\n    رجع 0\n}\n";
    let (code, text) = run(&dir, false, src);
    assert_ne!(
        code, 0,
        "an import must not turn an unimplemented stdlib call into a valid one:\n{text}"
    );
    assert!(
        text.contains(UNSUPPORTED_FRAGMENT),
        "the honest diagnosis must survive the import:\n{text}"
    );
    assert!(
        !text.contains(SIGNATURE_GAP),
        "an unsupported stdlib call is not a registration gap, before or after an \
         import:\n{text}"
    );
    // The before-state lowered the unsupported array call to a symbol with no definition anywhere
    // (`.temp/probe59/out_before.txt`) and exited 0 with a call to the
    // sanitizer-derived symbol for `مصفوفة_كبر`. Compute that symbol from the
    // same frontend mapping so this witness stays stable.
    assert!(
        !text.contains(&format!(
            "@{}",
            shahin::ast_to_mir::get_c_runtime_name("مصفوفة_كبر")
        )),
        "a rejected call must not reach the IR as a call to an undefined symbol:\n{text}"
    );
}

/// Symmetric guard: the module's OWN public function still crosses the
/// boundary with its signature, so filtering the copy does not break imports.
#[test]
fn imported_module_function_still_callable_after_the_filter() {
    let dir = scratch("import_ok");
    fs::write(
        dir.join("lib.sha"),
        "عام دالة مرحب(ن: نص) -> نص {\n    رجع ن\n}\n",
    )
    .unwrap();
    let src = "استورد \"lib\"\nدالة رئيسية() -> عدد {\n    متغير س = مرحب(\"أ\")\n    رجع 0\n}\n";
    let (code, text) = run(&dir, false, src);
    assert_eq!(
        code, 0,
        "a module's own public function must stay callable:\n{text}"
    );
    assert!(
        !text.contains("E30010"),
        "no signature gap expected:\n{text}"
    );
}
