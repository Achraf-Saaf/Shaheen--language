//! SH-UNIFICATION-01 stage 3, task #93 — AO-ARENA-DUMP-AFTER-NOOP-01.
//!
//! Contract: a debug flag that is accepted, advertised, and then dropped is worse
//! than an absent flag, because the reader of the run believes the artifact exists.
//! On the Arena route both `--dump-before` and `--dump-after` were exactly that: the
//! hooks live on the default route, and the Arena branch reached IR generation (or
//! `--stop-after mir`, or a gate Reject) through its own early returns, so no dump
//! file and no `[DUMP-*]` line ever appeared.
//!
//! Evidence for the defect: `shahin src/stdlib/شبكة.sha --arena --stop-after mir
//! --dump-after <path>` exited 0, printed `[STOP-AFTER mir]`, wrote nothing, and
//! printed neither `[DUMP-AFTER] wrote …` nor `WARN --dump-after: …`
//! (.temp/uni_parity/stage3_shabaka_stopmir.log).
//!
//! Each cell fails closed: the file must exist, must carry the dump header, must
//! report at least one function, and the run must say so on its own output.
//!
//! Sources are Arabic-script, embedded as `\u{...}` escapes so this file stays
//! ASCII-only (same convention as `tests/b6_arena_gate_report.rs`).

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

/// `دالة بار() -> نص { أرجع "د" }` + `دالة foo() { متغير س = بار(); أطبع_نص(س) }`
/// — the arena-accepted shape used by the B6 gate-report family.
const ACCEPT_SRC: &str = "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{627}\u{631}() -> \u{646}\u{635} {\n    \u{627}\u{631}\u{62c}\u{639} \"\u{62f}\"\n}\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \u{628}\u{627}\u{631}()\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n}\n";

/// Run the real binary over `src` with `extra` flags; `dump` is the path handed to
/// `--dump-after`/`--dump-before` (added for you).
fn run(
    dir: &Path,
    file: &str,
    src: &str,
    dump_flag: &str,
    dump_path: &str,
    extra: &[&str],
) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg(dump_flag).arg(dump_path);
    cmd.arg(&path);
    // Keep the toolchain's temporary files off the sandbox-denied ambient TEMP.
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

/// The dump artifact, if it exists, must be a real MIR dump — never an empty file.
fn assert_real_dump(dump_path: &str, label_hint: &str) {
    let body = std::fs::read_to_string(dump_path)
        .unwrap_or_else(|e| panic!("dump artifact {} was not written ({e})", dump_path));
    assert!(
        body.contains("; Shahin MIR dump -- "),
        "dump artifact lacks the MIR dump header:\n{}",
        &body[..body.len().min(400)]
    );
    assert!(
        body.contains(label_hint),
        "dump artifact lacks its stage label {:?}",
        label_hint
    );
    let fn_line = body
        .lines()
        .find(|l| l.starts_with("; functions: "))
        .expect("dump artifact lacks the function count line");
    let n: usize = fn_line
        .trim_start_matches("; functions: ")
        .trim()
        .parse()
        .expect("function count is a number");
    assert!(n >= 1, "dump artifact reports {} function(s)", n);
}

#[test]
fn arena_dump_after_writes_the_shipping_mir() {
    let dir = tempdir().expect("tempdir");
    let dump = dir.path().join("after.mir").to_string_lossy().to_string();
    let (out, _code) = run(
        dir.path(),
        "cell.sha",
        ACCEPT_SRC,
        "--dump-after",
        &dump,
        &["--arena"],
    );
    assert!(
        out.contains("[DUMP-AFTER] wrote"),
        "the Arena route accepted --dump-after and said nothing:\n{}",
        &out[out.len().saturating_sub(600)..]
    );
    assert_real_dump(&dump, "(Arena route)");
}

#[test]
fn arena_dump_before_writes_the_lowered_mir() {
    let dir = tempdir().expect("tempdir");
    let dump = dir.path().join("before.mir").to_string_lossy().to_string();
    let (out, _code) = run(
        dir.path(),
        "cell.sha",
        ACCEPT_SRC,
        "--dump-before",
        &dump,
        &["--arena"],
    );
    assert!(
        out.contains("[DUMP-BEFORE] wrote"),
        "the Arena route accepted --dump-before and said nothing:\n{}",
        &out[out.len().saturating_sub(600)..]
    );
    assert_real_dump(&dump, "before the pass pipeline (Arena route)");
}

/// The regression itself: `--stop-after mir` returns early on the Arena route, and
/// that return used to swallow the dump request along with everything after it.
#[test]
fn arena_stop_after_mir_still_honours_dump_after() {
    let dir = tempdir().expect("tempdir");
    let dump = dir.path().join("stopped.mir").to_string_lossy().to_string();
    let (out, code) = run(
        dir.path(),
        "cell.sha",
        ACCEPT_SRC,
        "--dump-after",
        &dump,
        &["--arena", "--stop-after", "mir"],
    );
    assert_eq!(code, Some(0), "expected a clean stop, output:\n{}", out);
    assert!(
        out.contains("[STOP-AFTER mir]"),
        "the stop marker disappeared:\n{}",
        &out[out.len().saturating_sub(600)..]
    );
    assert!(
        out.contains("[DUMP-AFTER] wrote"),
        "`--stop-after mir` swallowed `--dump-after` (AO-ARENA-DUMP-AFTER-NOOP-01):\n{}",
        &out[out.len().saturating_sub(600)..]
    );
    assert_real_dump(&dump, "(Arena route)");
    // Stopping before IR must still mean no IR was generated: the stage-5 marker
    // ("5… جارٍ توليد كود LLVM IR") may not appear. The 4c banner is printed
    // earlier on this route (a cosmetic mislabel filed separately), so matching the
    // bare substring "LLVM IR" would be a false positive — match the stage number.
    let reached_ir_generation = out
        .lines()
        .any(|l| l.trim_start().starts_with('5') && l.contains("LLVM IR"));
    assert!(
        !reached_ir_generation,
        "`--stop-after mir` continued into IR generation:\n{}",
        &out[out.len().saturating_sub(600)..]
    );
    assert!(
        !out.contains("[STOP-AFTER ir]") && !out.contains("--emit-ll"),
        "the stopped run went past the MIR stage:\n{}",
        &out[out.len().saturating_sub(600)..]
    );
}

/// Both hooks on one run: the two artifacts are the two different stages, and the
/// dump-after file is the one the gate ruled on.
#[test]
fn arena_before_and_after_are_both_written_in_one_run() {
    let dir = tempdir().expect("tempdir");
    let before = dir.path().join("b.mir").to_string_lossy().to_string();
    let after = dir.path().join("a.mir").to_string_lossy().to_string();
    let path = dir.path().join("cell.sha");
    std::fs::write(&path, ACCEPT_SRC).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--arena")
        .arg("--dump-before")
        .arg(&before)
        .arg("--dump-after")
        .arg(&after)
        .arg("--stop-after")
        .arg("mir")
        .arg(&path)
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("[DUMP-BEFORE] wrote") && text.contains("[DUMP-AFTER] wrote"),
        "one of the two dumps was dropped:\n{}",
        &text[text.len().saturating_sub(600)..]
    );
    assert_real_dump(&before, "before the pass pipeline (Arena route)");
    assert_real_dump(&after, "after the pass pipeline (Arena route)");
}
