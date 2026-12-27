//! P4/S2 — CLI diagnostics truth controls.
//!
//! Spawns the real `shahin` binary against frozen probe programs and pins:
//! real (non-`1:1`) positions on both run routes, stable `[E20001]`-class
//! codes on arena semantic bullets, mojibake-free `src/main.rs` templates,
//! the `--check --json` machine channel, and unchanged `--force` gating.
//! Frozen contract: docs/compiler/AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01.md.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Frozen probe from prereg §0: two undefined names at 1-based lines 2 and 3.
const PROBE: &str = "دالة الرئيسي() {\nاطبع(كلب)\nاطبع(كلب2)\nأرجع 0\n}\n";

/// Three undefined names at 1-based lines 2, 4 and 6 (control 8).
const MULTI: &str = "دالة الرئيسي() {\nاطبع(كلب)\nاطبع(\"مرحبا\")\nاطبع(كلب2)\nاطبع(\"عالم\")\nاطبع(قطة)\nأرجع 0\n}\n";

const OK: &str = "دالة main() -> عدد {\n    ارجع 0\n}\n";

fn case_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("p4s2_{}_{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, content).unwrap();
    p
}

fn run_shahin(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn shahin");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn combined(out: &str, err: &str) -> String {
    format!("{out}\n{err}")
}

/// Mojibake signature: the lead chars produced when UTF-8 Arabic/emoji bytes
/// are mis-decoded as cp1252 (`â`=E2, `Ø`=D8, `Ù`=D9) plus C1 controls
/// U+0080..=U+009F which can never appear in legitimate source.
fn has_mojibake(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, 'â' | 'Ø' | 'Ù') || ('\u{0080}'..='\u{009F}').contains(&c))
}

fn check_json(dir: &Path, file: &str, arena: bool) -> (i32, Value) {
    let mut args: Vec<&str> = Vec::new();
    if arena {
        args.push("--arena");
    }
    args.extend(["--check", "--json", file]);
    let (rc, out, err) = run_shahin(dir, &args);
    assert!(
        !err.contains("error:"),
        "--check --json arena={arena} stderr: {err}"
    );
    let start = out.find('{').expect("JSON object in stdout");
    let v: Value = serde_json::from_str(&out[start..])
        .unwrap_or_else(|e| panic!("--check --json arena={arena} parse: {e}\n{out}"));
    (rc, v)
}

// ── controls ─────────────────────────────────────────────────────────────

#[test]
fn p4_s2_legacy_positions_are_real() {
    let dir = case_dir("legacy_pos");
    write(&dir, "probe.sha", PROBE);
    let (rc, out, err) = run_shahin(&dir, &["probe.sha"]);
    assert_eq!(rc, 1, "probe must fail compilation");
    let all = combined(&out, &err);
    assert!(
        all.contains("--> probe.sha:2:10"),
        "missing real position line 2:\n{all}"
    );
    assert!(
        all.contains("--> probe.sha:3:10"),
        "missing real position line 3:\n{all}"
    );
    assert!(
        !all.contains("--> probe.sha:1:1"),
        "fabricated 1:1 position leaked:\n{all}"
    );
    assert!(
        all.matches("errorE20001").count() >= 2,
        "expected >=2 errorE20001 diagnostics:\n{all}"
    );
}

#[test]
fn p4_s2_arena_bullets_carry_code_and_position() {
    let dir = case_dir("arena_code");
    write(&dir, "probe.sha", PROBE);
    let (rc, out, err) = run_shahin(&dir, &["--arena", "probe.sha"]);
    assert_eq!(rc, 1);
    let all = combined(&out, &err);
    assert!(
        all.matches("[E20001]").count() >= 2,
        "arena bullets must carry [E20001]:\n{all}"
    );
    assert!(
        all.contains("(السطر 2، العمود 10)"),
        "missing real arena position line 2:\n{all}"
    );
    assert!(
        all.contains("(السطر 3، العمود 10)"),
        "missing real arena position line 3:\n{all}"
    );
}

#[test]
fn p4_s2_arena_banner_is_readable_arabic() {
    let dir = case_dir("arena_banner");
    write(&dir, "probe.sha", PROBE);
    let (rc, out, err) = run_shahin(&dir, &["--arena", "probe.sha"]);
    assert_eq!(rc, 1);
    let all = combined(&out, &err);
    assert!(
        all.contains("أخطاء التحليل الدلالي"),
        "readable Arabic banner missing:\n{all}"
    );
    assert!(all.contains('❌'), "banner glyph missing:\n{all}");
    assert!(
        !has_mojibake(&all),
        "mojibake signature still present in arena output:\n{all}"
    );
}

#[test]
fn p4_s2_main_rs_has_no_double_encoded_literals() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
        .expect("read src/main.rs");
    assert!(
        src.contains("أخطاء التحليل الدلالي"),
        "sanity: scanned file must contain the repaired banner"
    );
    let hits: Vec<usize> = src
        .lines()
        .enumerate()
        .filter(|(_, l)| has_mojibake(l))
        .map(|(i, _)| i + 1)
        .collect();
    assert!(
        hits.is_empty(),
        "double-encoded literals remain in src/main.rs at lines {hits:?}"
    );
}

#[test]
fn p4_s2_check_json_codes_and_utf16_ranges() {
    let dir = case_dir("check_json");
    write(&dir, "probe.sha", PROBE);
    let (rc, v) = check_json(&dir, "probe.sha", false);
    assert_eq!(rc, 1);
    let diags = v["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diags.len(), 2, "{v}");
    // Frozen expectations from prereg §0/B4: E-UNKNOWN-NAME, 0-based lines
    // 1 and 2, UTF-16 char ranges covering the identifier only.
    let expected = [(1u64, 5u64, 8u64, "كلب"), (2u64, 5u64, 9u64, "كلب2")];
    for (d, (line, sc, ec, name)) in diags.iter().zip(expected.iter()) {
        assert_eq!(d["code"], "E-UNKNOWN-NAME", "{d}");
        assert_eq!(d["severity"], "error", "{d}");
        assert_eq!(d["source"], "probe.sha", "{d}");
        assert_eq!(d["range"]["start"]["line"], *line, "{d}");
        assert_eq!(d["range"]["start"]["character"], *sc, "{d}");
        assert_eq!(d["range"]["end"]["line"], *line, "{d}");
        assert_eq!(d["range"]["end"]["character"], *ec, "{d}");
        assert!(
            d["message"].as_str().unwrap().contains(*name),
            "message must name the identifier: {d}"
        );
    }
}

#[test]
fn p4_s2_check_json_route_parity() {
    let dir = case_dir("route_parity");
    write(&dir, "probe.sha", PROBE);
    write(&dir, "multi.sha", MULTI);
    write(&dir, "ok.sha", OK);
    for file in ["probe.sha", "multi.sha", "ok.sha"] {
        let (rc_a, va) = check_json(&dir, file, false);
        let (rc_b, vb) = check_json(&dir, file, true);
        assert_eq!(rc_a, rc_b, "exit code parity {file}");
        assert_eq!(
            va["diagnostics"], vb["diagnostics"],
            "diagnostics must be identical across routes for {file}"
        );
        assert_eq!(va["summary"], vb["summary"], "summary parity {file}");
    }
}

#[test]
fn p4_s2_clean_program_exit0_both_routes() {
    let dir = case_dir("clean");
    write(&dir, "ok.sha", OK);
    for args in [&["ok.sha"][..], &["--arena", "ok.sha"][..]] {
        let (rc, out, err) = run_shahin(&dir, args);
        let all = combined(&out, &err);
        assert_eq!(rc, 0, "clean program must compile for {args:?}:\n{all}");
        assert!(!all.contains("errorE"), "unexpected error code:\n{all}");
        assert!(
            !all.contains("أخطاء التحليل"),
            "unexpected error block:\n{all}"
        );
    }
    let (rc, v) = check_json(&dir, "ok.sha", false);
    assert_eq!(rc, 0);
    assert_eq!(v["diagnostics"], serde_json::json!([]));
}

#[test]
fn p4_s2_multi_error_positions_distinct() {
    let dir = case_dir("multi");
    write(&dir, "multi.sha", MULTI);
    let (rc, out, err) = run_shahin(&dir, &["multi.sha"]);
    assert_eq!(rc, 1);
    let all = combined(&out, &err);
    for line in [2, 4, 6] {
        assert!(
            all.contains(&format!("--> multi.sha:{line}:")),
            "missing real position at line {line}:\n{all}"
        );
    }
    assert!(
        !all.contains("--> multi.sha:1:1"),
        "fabricated 1:1 position:\n{all}"
    );
    assert_eq!(
        all.matches("errorE20001").count(),
        3,
        "expected exactly 3 undefined-name errors:\n{all}"
    );

    let (rc, out, err) = run_shahin(&dir, &["--arena", "multi.sha"]);
    assert_eq!(rc, 1);
    let all = combined(&out, &err);
    assert_eq!(all.matches("[E20001]").count(), 3, "{all}");
    for line in [2, 4, 6] {
        assert!(
            all.contains(&format!("(السطر {line}،")),
            "missing arena position at line {line}:\n{all}"
        );
    }
}

#[test]
fn p4_s2_imported_file_position_attribution() {
    let dir = case_dir("import");
    write(
        &dir,
        "helper.sha",
        "عام دالة معرّفة() -> عدد {\nاطبع(مجهول)\nأرجع 0\n}\n",
    );
    write(
        &dir,
        "imp2.sha",
        "استورد \"helper\"\nدالة main() -> عدد {\n    معرّفة()\n    ارجع 0\n}\n",
    );

    // Arena route must attribute the imported-file error to helper.sha with a
    // real position — never a fabricated main-file position.
    let (rc, out, err) = run_shahin(&dir, &["--arena", "imp2.sha"]);
    let all = combined(&out, &err);
    assert!(
        all.contains("helper.sha:2:"),
        "arena must attribute the error inside helper.sha:\n{all}"
    );
    assert!(
        all.contains("(السطر 2، العمود 10)"),
        "arena position inside helper.sha must be real:\n{all}"
    );
    assert!(
        !all.contains("imp2.sha:2:10"),
        "error must not be fabricated at the call site:\n{all}"
    );
    let _ = rc;

    // Legacy route: honest absence is allowed (it does not descend into the
    // imported body) but a fabricated imp2.sha position is not.
    let (rc, out, err) = run_shahin(&dir, &["imp2.sha"]);
    let all = combined(&out, &err);
    assert!(
        !all.contains("مجهول") || all.contains("helper.sha"),
        "legacy must not fabricate an imported-body diagnostic:\n{all}"
    );
    let _ = rc;
}

#[test]
fn p4_s2_force_flag_still_gated() {
    let dir = case_dir("force");
    write(&dir, "probe.sha", PROBE);

    // Without --force the arena route stops at the semantic-error gate.
    let (rc, out, err) = run_shahin(&dir, &["--arena", "probe.sha"]);
    assert_eq!(rc, 1);
    let all = combined(&out, &err);
    assert!(
        all.contains("استخدم --force"),
        "semantic gate must point at --force:\n{all}"
    );
    assert!(
        !all.contains("[FORCE-DIAGNOSTIC-ONLY]"),
        "diagnostic-only marker must not appear without --force:\n{all}"
    );

    // With --force it passes the semantic gate, continues diagnostics-only,
    // and still exits non-zero at the ownership gate.
    let (rc, out, err) = run_shahin(&dir, &["--arena", "--force", "probe.sha"]);
    assert_eq!(rc, 1, "--force is diagnostic-only; exit must stay 1");
    let all = combined(&out, &err);
    assert!(
        all.contains("[FORCE-DIAGNOSTIC-ONLY]"),
        "--force must reach the ownership gate marker:\n{all}"
    );
    assert!(
        all.contains("[E20001]"),
        "semantic bullets must still print under --force:\n{all}"
    );
}
