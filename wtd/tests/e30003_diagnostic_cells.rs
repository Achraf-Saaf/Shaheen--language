//! T1-T8 cells for `AO-E30003-DIAGNOSTIC-CONTRACT-01` (shipped behaviour).
//!
//! The contract proposed a per-call "unknown function" diagnostic. Measurement disproved
//! it: at that site the name may belong to a function that exists but is invisible there
//! (a declaration broken by a parse error, a prelude module analyzed before the discovery
//! pass, an extern whose signature pre-registration could not build). The claim that
//! shipped is the one that is true unconditionally: **the ownership signature table has no
//! entry for this name** -> `E30010` (`OWN_MISSING_SIGNATURE`), while `E30003` goes
//! back to meaning "use after move".
//!
//! `T1`/`T3`/`T4`/`T6`/`T7` therefore assert the *negative*: no diagnostic may
//! claim the function is unknown. `T8` asserts `E30003` still fires for a real
//! use-after-move, so the code was not repurposed to silence noise.
//!
//! Arabic Script is embedded as `esc` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;

const T1_UNKNOWN_NAME: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{62f}\u{627}\u{644}\u{629}_\u{63a}\u{64a}\u{631}_\u{645}\u{648}\u{62c}\u{648}\u{62f}\u{629}()\n    \u{627}\u{637}\u{628}\u{639}(\u{639})\n}\n";
const T3_DECLARED_EXTERN: &str = "\u{62e}\u{627}\u{631}\u{62c}\u{64a} \u{62f}\u{627}\u{644}\u{629} \u{62e}\u{64a}\u{637}_\u{639}\u{62f}\u{62f}() -> \u{639}\u{62f}\u{62f}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{62e}\u{64a}\u{637}_\u{639}\u{62f}\u{62f}()\n    \u{627}\u{637}\u{628}\u{639}(\u{639})\n}\n";
const T4_SUFFIX_VARIANT: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = \u{645}\u{635}\u{641}\u{648}\u{641}\u{647}_\u{62c}\u{62f}\u{64a}\u{62f}(3)\n    \u{627}\u{637}\u{628}\u{639}(\u{645})\n}\n";
const T6_PARSE_BROKEN: &str = "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{62d}\u{62b}_ \u{62e}\u{637}\u{64a}(\u{645}: \u{639}\u{62f}\u{62f}) -> \u{639}\u{62f}\u{62f} {\n    \u{627}\u{631}\u{62c}\u{639} \u{645}\n}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{627}\u{637}\u{628}\u{639}(\u{62e}\u{637}\u{64a}(1))\n}\n";
const T7_NORMAL_BINDING: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n}\n";
const T8_USE_AFTER_MOVE: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = \u{645}\u{635}\u{641}\u{648}\u{641}\u{647}_\u{62c}\u{62f}\u{64a}\u{62f}\u{647}(3)\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{645}\n    \u{645}\u{635}\u{641}\u{648}\u{641}\u{647}_\u{639}\u{64a}\u{646}(\u{646}, 0, 7)\n    \u{627}\u{637}\u{628}\u{639}(\u{645}\u{635}\u{641}\u{648}\u{641}\u{647}_\u{627}\u{62d}\u{635}\u{644}(\u{645}, 0))\n}\n";

fn run(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(&path)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

fn run_cell(label: &str, src: &str) -> (String, Option<i32>) {
    let dir = tempfile::tempdir().expect("tempdir");
    run(dir.path(), &format!("{label}.sha"), src)
}

fn assert_no_unknown_claim(label: &str, out: &str) {
    assert!(
        !out.contains("unknown function")
            && !out.contains(
                "\u{063a}\u{064a}\u{0631} \u{0645}\u{0639}\u{0631}\u{0648}\u{0641}\u{0629}"
            ),
        "{label}: nothing may claim the callee is unknown -- the phase cannot prove \
         it, and a declared function must never be reported that way:\n{out}"
    );
}

#[test]
fn t1_unknown_name_reports_missing_signature_and_stays_rejected() {
    let (out, code) = run_cell("t1_unknown", T1_UNKNOWN_NAME);
    assert_no_unknown_claim("T1", &out);
    assert!(
        out.contains("E30010"),
        "must report the missing signature:\n{out}"
    );
    assert_ne!(
        code,
        Some(0),
        "an unregistered call must not be accepted:\n{out}"
    );
}

#[test]
fn t3_declared_but_unregistered_function_is_not_called_unknown() {
    // Measured: a well-formed extern DOES get its signature (pre-registration handles
    // `ExternStatement`), so the correct expectation is "no claim at all" -- certainly no
    // "unknown function". It must still not become an accepted program (the extern has no
    // C body, so the link fails).
    let (out, code) = run_cell("t3_extern", T3_DECLARED_EXTERN);
    assert_no_unknown_claim("T3", &out);
    assert_ne!(
        code,
        Some(0),
        "behaviour must not change to accepting:\n{out}"
    );
}

#[test]
fn t4_suffix_variant_does_not_borrow_the_longer_signature() {
    let (out, code) = run_cell("t4_suffix", T4_SUFFIX_VARIANT);
    assert_no_unknown_claim("T4", &out);
    assert!(out.contains("E30010"), "no signature for this name:\n{out}");
    assert_ne!(code, Some(0), "must not compile:\n{out}");
}

#[test]
fn t6_parse_broken_definition_adds_no_conflicting_claim() {
    let (out, _code) = run_cell("t6_broken", T6_PARSE_BROKEN);
    assert_no_unknown_claim("T6", &out);
    assert!(
        out.contains("[PARSE]") || out.contains("parsing continued"),
        "the parse diagnostic must be the one reported:\n{out}"
    );
}

#[test]
fn t2_t7_normal_binding_is_clean() {
    let (out, _code) = run_cell("t2_normal", T7_NORMAL_BINDING);
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "a correct program must stay accepted:\n{out}"
    );
    for code in ["E30010", "E30003", "E20014"] {
        assert!(!out.contains(code), "no {code} expected:\n{out}");
    }
}

#[test]
fn t8_use_after_move_still_reports_e30003() {
    let (out, code) = run_cell("t8_moved", T8_USE_AFTER_MOVE);
    assert!(
        out.contains("E30003"),
        "a genuine use-after-move must still report E30003:\n{out}"
    );
    assert!(
        !out.contains("E30010"),
        "it must not be reclassified as a signature gap:\n{out}"
    );
    assert_ne!(code, Some(0), "it must stay rejected:\n{out}");
}
