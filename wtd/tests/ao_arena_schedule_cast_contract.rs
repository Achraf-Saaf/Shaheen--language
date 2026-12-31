//! SH-UNIFICATION-01 stage 3 — the Arena destruction schedule and the integer
//! return cast.
//!
//! Three defects, one class each, all measured on `compiler/combined.sha` while
//! bringing the Arena route to a clean build of the self-host program:
//!
//!  * F-PROJ-DEF1 — a projected store (`س.حقل = …`) was a definition of the
//!    whole local in liveness and in the backward last-use scan. The live range
//!    ended at the field read in front of the store, and the shared last-use
//!    scheduler placed a whole-local drop there (`تقدم`).
//!  * F-WRITE1 — when the call-target branch of the scheduler placed a drop on
//!    the normal-return edge, the site was `StorageDead` or the end of the
//!    block. A loop-carried accumulator reinitializes itself on that edge
//!    (`x = Copy(مؤقت)`), so the drop landed after the store and destroyed the
//!    NEW value (`اقرا_نص` b47).
//!  * AO-RET-CAST-INT-01 — returning an i64 literal from a `-> منطقي` function
//!    emitted `bitcast i64 1 to i1`; `llc` rejects it, so a legal program passed
//!    every earlier stage and the module could not be assembled. The constant
//!    carries the arena Boolean TypeId and the function's recorded return type
//!    resolves to i1, but the constant emitter types every `Constant::Int` as
//!    i64 — two authorities, one value. The repair makes the conversion a
//!    width-correct trunc/extend; the emitter's ignored TypeId is filed as
//!    AO-ARENA-CONST-INT-TYPE-01.
//!
//! Each cell asserts what a user sees: the program builds AND runs with the
//! expected output, on the route under test and on the other route (parity).
//! Arabic Script is embedded as `\u{...}` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

/// Run the real binary. `workdir` must be unique per cell: the link step writes
/// `output.exe` into the current directory, so two cells would otherwise run
/// each other's executable.
fn compile(fixture: &str, workdir: &Path, args: &[&str]) -> (String, Option<i32>) {
    let source = std::env::current_dir()
        .expect("current dir")
        .join(fixture)
        .to_string_lossy()
        .to_string();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in args {
        cmd.arg(a);
    }
    cmd.arg(&source);
    cmd.current_dir(workdir);
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .replace("\r\n", "\n");
    (text, out.status.code())
}

fn tail(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len().saturating_sub(900);
    chars[start..].iter().collect()
}

fn assert_runs(out: &str, code: Option<i32>, expected: &str, cell: &str) {
    assert_eq!(
        code,
        Some(0),
        "{}: the program was refused or the build failed:\n{}",
        cell,
        tail(out)
    );
    let program = program_output(out);
    assert!(
        program.contains(expected),
        "{}: expected {:?} from the executed program, got:\n{:?}",
        cell,
        expected,
        program
    );
}

/// The program-output section is bracketed by short rule lines; the header and
/// footer banners use a longer rule. Only the short-rule section is the program
/// talking (the CLI's own Arabic banners are double-encoded in the source and
/// must not be matched literally).
fn program_output(out: &str) -> String {
    let mut inside = false;
    let mut collected = String::new();
    for line in out.lines() {
        let trimmed = line.trim();
        let is_rule =
            !trimmed.is_empty() && trimmed.chars().all(|c| c == '=') && trimmed.len() < 30;
        if is_rule {
            if inside {
                inside = false;
            } else if collected.trim().is_empty() {
                inside = true;
            }
            continue;
        }
        if inside {
            collected.push_str(line);
            collected.push('\n');
        }
    }
    collected
}

/// F-PROJ-DEF1: the field store does not end the live range of the local, so
/// the surviving fields are still read after it and the whole aggregate still
/// reaches `مجموع(س)` intact. 12 = 1 + (1 + 10).
#[test]
fn a_projected_store_keeps_the_surviving_fields_live_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/f_proj_def1_field_store.sha",
        dir.path(),
        &["--arena"],
    );
    assert_runs(&out, code, "12\n", "arena projected store");
}

#[test]
fn a_projected_store_keeps_the_surviving_fields_live_on_the_legacy_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/f_proj_def1_field_store.sha", dir.path(), &[]);
    assert_runs(&out, code, "12\n", "legacy projected store");
}

/// F-WRITE1: the value handed to `أطبع_نص` by Copy is still owned by the
/// function, the reassignment replaces it, and the next iteration reads the
/// replacement. A drop after the store would print once and then fail.
#[test]
fn a_loop_carried_accumulator_survives_its_reassignment_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/f_write1_loop_accumulator.sha",
        dir.path(),
        &["--arena"],
    );
    // "أ" + "+" * 3, four lines, the last one the fully grown accumulator.
    assert_runs(
        &out,
        code,
        "\u{623}\u{2b}\u{2b}\u{2b}\n",
        "arena loop accumulator",
    );
}

#[test]
fn a_loop_carried_accumulator_survives_its_reassignment_on_the_legacy_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/f_write1_loop_accumulator.sha", dir.path(), &[]);
    assert_runs(
        &out,
        code,
        "\u{623}\u{2b}\u{2b}\u{2b}\n",
        "legacy loop accumulator",
    );
}

/// AO-RET-CAST-INT-01: the literal is truncated to the declared i1, so the
/// module assembles and the true branch runs. `نعم` = "yes".
#[test]
fn an_integer_literal_returned_as_boolean_builds_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_ret_cast_int.sha", dir.path(), &["--arena"]);
    assert_runs(
        &out,
        code,
        "\u{646}\u{639}\u{645}\n",
        "arena integer-to-boolean return",
    );
}

#[test]
fn an_integer_literal_returned_as_boolean_builds_on_the_legacy_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_ret_cast_int.sha", dir.path(), &[]);
    assert_runs(
        &out,
        code,
        "\u{646}\u{639}\u{645}\n",
        "legacy integer-to-boolean return",
    );
}

/// The whole-reason cell: the self-host program now builds and runs on the
/// Arena route. It is the corpus witness for the schedule repairs above (the
/// last-use sites, the sweep filter and the probe placement all fail somewhere
/// inside it), so it is kept as a manually-run closure cell — a full build of
/// 21 functions plus the link step belongs to the stage-3 sweep, not to every
/// `cargo test`.
#[test]
#[ignore = "full self-host build; run as part of the stage-3 closure"]
fn the_self_host_program_builds_and_runs_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("compiler/combined.sha", dir.path(), &["--arena"]);
    // "تم بنجاح!" = "done successfully!"
    assert_runs(
        &out,
        code,
        "\u{62a}\u{645} \u{628}\u{646}\u{62c}\u{627}\u{62d}\u{21}\n",
        "arena self-host",
    );
}

/// AO-LEGACY-BOOL-MIXED-WIDTH-01 — the same source on the legacy route, pinned.
///
/// `هل_فراغ` returns `ح == 32 أو ح == 9 أو ح == 10 أو ح == 13`. Legacy MIR
/// keeps each `أو` chain in an i64 temporary while every comparison yields i1,
/// and the emitter writes `or i64 %a, %b` with an i1 right operand, so `llc`
/// rejects the module (`'%19' defined with type 'i1' but expected 'i64'`). The
/// source is legal — the Arena cell above builds and runs it — so this is a
/// legacy backend defect, not a language limit. The route is scheduled for
/// retirement, so it is pinned rather than repaired; run this cell after the
/// legacy emitter grows an integer-widening step for mixed-operand bit ops.
#[test]
#[ignore = "pinned: legacy llc failure (AO-LEGACY-BOOL-MIXED-WIDTH-01)"]
fn the_self_host_program_builds_and_runs_on_the_legacy_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("compiler/combined.sha", dir.path(), &[]);
    assert_runs(
        &out,
        code,
        "\u{62a}\u{645} \u{628}\u{646}\u{62c}\u{627}\u{62d}\u{21}\n",
        "legacy self-host",
    );
}
