//! PHASE4 / T9 / D-5 / #85 — AO-IMPORT-CWD-01: an import must mean the same
//! thing from every working directory.
//!
//! Before this repair the shared resolver searched the *process* CWD, so the
//! same project accepted an import when the compiler was invoked from the file's
//! directory and refused it from anywhere else. The import is part of the
//! program's meaning, so that difference was a semantic verdict change caused by
//! an invocation detail — the exact class of divergence SH-UNIFICATION-01
//! forbids.
//!
//! D-5 ruling: the importing file's directory is the explicit root, and it wins
//! over every CWD candidate. A sibling module therefore resolves identically from
//! any CWD, while a genuinely missing module is still refused from any CWD.
//!
//! Sources are Arabic-script and embedded as `\u{...}` escapes so this file stays
//! ASCII-only (same convention as `tests/sh_uni01_import_parity.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MISSING: &str = "\u{62a}\u{639}\u{630}\u{631} \u{625}\u{64a}\u{62c}\u{627}\u{62f} \u{627}\u{644}\u{645}\u{644}\u{641}"; // "تعذر إيجاد الملف"

/// `استورد "<module>"` + a minimal `main` body.
fn program(module: &str) -> String {
    format!(
        "\u{627}\u{633}\u{62a}\u{648}\u{631}\u{62f} \"{}\"\n\
         \u{62f}\u{627}\u{644}\u{629} \u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {{\n\
         \x20   \u{627}\u{637}\u{628}\u{639}(5)\n\
         \x20   \u{631}\u{62c}\u{639} 0\n\
         }}\n",
        module
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("shahin-import-cwd-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run the shipped compiler with `cwd` as the working directory.
fn compile(cwd: &Path, source_arg: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let mut cmd = Command::new(exe);
    cmd.args(extra)
        .arg(source_arg)
        .current_dir(cwd)
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("spawn compiler");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code(), text)
}

/// One cell per route: the same project, invoked from its own directory and from
/// an unrelated directory through an absolute source path.
fn assert_cwd_independent(route: &[&str], label: &str) {
    let project = scratch(&format!("{label}-project"));
    let elsewhere = scratch(&format!("{label}-elsewhere"));
    let main = project.join("main.sha");
    fs::write(&main, program("lib")).expect("write main");
    fs::write(
        project.join("lib.sha"),
        "\u{62f}\u{627}\u{644}\u{629} \u{645}\u{633}\u{627}\u{639}\u{62f}\u{629}() -> \u{639}\u{62f}\u{62f} {\n    \u{631}\u{62c}\u{639} 1\n}\n",
    )
    .expect("write lib");

    let (code_here, text_here) = compile(&project, Path::new("main.sha"), route);
    assert_eq!(
        code_here,
        Some(0),
        "[{label}] the sibling import must compile from the file's directory:\n{text_here}"
    );
    assert!(
        !text_here.contains(MISSING),
        "[{label}] false missing-module from the file's directory:\n{text_here}"
    );

    let (code_elsewhere, text_elsewhere) = compile(&elsewhere, &main, route);
    assert_eq!(
        code_elsewhere,
        Some(0),
        "[{label}] the same source from an unrelated CWD must compile identically:\n{text_elsewhere}"
    );
    assert!(
        !text_elsewhere.contains(MISSING),
        "[{label}] the verdict still depends on CWD:\n{text_elsewhere}"
    );

    let _ = fs::remove_dir_all(&project);
    let _ = fs::remove_dir_all(&elsewhere);
}

#[test]
fn sibling_import_resolves_from_any_cwd_on_the_default_route() {
    assert_cwd_independent(&["--stop-after", "mir"], "default");
}

#[test]
fn sibling_import_resolves_from_any_cwd_on_the_arena_route() {
    assert_cwd_independent(&["--arena", "--stop-after", "mir"], "arena");
}

/// The negative direction: an unresolvable import must stay a hard error from
/// every directory — the file root may not turn a miss into an accidental hit.
#[test]
fn missing_import_is_still_refused_from_any_cwd() {
    let project = scratch("missing-project");
    let elsewhere = scratch("missing-elsewhere");
    let main = project.join("main.sha");
    fs::write(&main, program("nope_xyz_module_under_no_base")).expect("write main");

    for route in [
        &["--stop-after", "mir"][..],
        &["--arena", "--stop-after", "mir"][..],
    ] {
        let (_, here) = compile(&project, Path::new("main.sha"), route);
        let (_, there) = compile(&elsewhere, &main, route);
        assert!(
            here.contains(MISSING),
            "route {route:?} accepted a dead import:\n{here}"
        );
        assert!(
            there.contains(MISSING),
            "route {route:?} accepted a dead import from another CWD:\n{there}"
        );
    }

    let _ = fs::remove_dir_all(&project);
    let _ = fs::remove_dir_all(&elsewhere);
}

/// Nested imports follow the same rule: `main` imports `sub/outer`, and the
/// import inside `outer` (`inner`) resolves relative to `outer`'s own directory.
/// Only the legacy analyzer loads imported files recursively today; the arena
/// core checks the top-level path and is not pinned here (residual recorded in
/// the #85 report).
#[test]
fn nested_import_resolves_relative_to_the_importing_file() {
    let project = scratch("nested-project");
    let elsewhere = scratch("nested-elsewhere");
    let sub = project.join("sub");
    fs::create_dir_all(&sub).expect("create sub");

    fs::write(project.join("main.sha"), program("sub/outer")).expect("write main");
    fs::write(
        sub.join("outer.sha"),
        format!(
            "\u{627}\u{633}\u{62a}\u{648}\u{631}\u{62f} \"inner\"\n\
             \u{62f}\u{627}\u{644}\u{629} \u{62e}\u{627}\u{631}\u{62c}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {{\n\
             \x20   \u{631}\u{62c}\u{639} 2\n\
             }}\n"
        ),
    )
    .expect("write outer");
    fs::write(
        sub.join("inner.sha"),
        "\u{62f}\u{627}\u{644}\u{629} \u{62f}\u{627}\u{62e}\u{644}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n    \u{631}\u{62c}\u{639} 3\n}\n",
    )
    .expect("write inner");

    let (code, text) = compile(
        &elsewhere,
        &project.join("main.sha"),
        &["--stop-after", "mir"],
    );
    assert_eq!(
        code,
        Some(0),
        "nested import must resolve relative to `sub/outer.sha`:\n{text}"
    );
    assert!(
        !text.contains(MISSING),
        "nested import was reported missing:\n{text}"
    );

    let _ = fs::remove_dir_all(&project);
    let _ = fs::remove_dir_all(&elsewhere);
}
