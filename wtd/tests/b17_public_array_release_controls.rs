// B17 (#68) -- the PUBLIC ownership signature of `مصفوفة_حرر`.
//
// PREREGISTRATION_B17 (sha 10c34ece…), its pin addendum (2eae82cd…), the
// implementation addendum (3c03a5cf…) and A3 (f4fb0a61…) are the frozen basis.
// Before B17 the name was deliberately unregistered, so every public release
// died as E20024 ("declared but unsupported") BEFORE the artifact. These ten
// controls pin the contract that replaces it, on the SINGLE terminal authority:
//
//   * a canonical release (one `Copy` of an owned whole local) is accepted, the
//     artifact runs, and the IR carries exactly ONE `shahin_array_free`;
//   * the released place is DEAD afterwards: a read, a second release or an
//     element write on a path the release reaches is a proven use-after-free;
//   * an element borrow still live at the release is a dangling element view;
//   * control flow is followed, not assumed (branch join, loop back edge);
//   * every non-canonical shape — projected place, `Move` operand, a borrowed
//     parameter — is an EVIDENCE GAP (Unavailable), never a silent pass;
//   * the counters are honest and the shadow stays non-authoritative.
//
// The two the language cannot express (re-binding an existing array and an
// array-typed struct field are refused by the Arena lowering, addendum A2) are
// replaced by the loop and gate-level shapes, not dropped.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use shahin::mir::{Constant, MirFunction, Mutability, Operand, Place, Projection, Terminator};
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateReport, ObligationStatus, OwnershipForward,
    OwnershipInput, OGA_ELEMENT_BORROW_CONFLICT,
};
use shahin::type_id::{make_compiler_type_id, CompilerTypeId};
use shahin::type_properties::TypePropertyMap;

const UAM_USE: &str = "OGA-UAM-USE";
const ELEMENT_USE_AFTER_FREE: &str = "OGA-ELEMENT-USE-AFTER-FREE";
const RELEASE_UNMODELED: &str = "OGA-RELEASE-UNMODELED";

// ── CLI harness ────────────────────────────────────────────────────────────

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// Compile on one route and return (report text, artifact path).
fn compile(exe: &str, source: &Path, dir: &Path, arena: bool) -> (String, PathBuf) {
    let mut command = Command::new(exe);
    if arena {
        command.arg("--arena");
    }
    let out = command
        .arg("--dump-gate-report")
        .arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (text, dir.join("output.exe"))
}

fn run_code(artifact: &Path, dir: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .expect("run artifact")
        .status
        .code()
}

/// Assert a program is refused on BOTH routes with `code` and no artifact.
fn refused_on_both_routes(name: &str, source: &str, code: &str) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("refusal workspace");
        let src = workspace(dir.path(), &format!("{name}_{}.sha", route(arena)), source);
        let (report, artifact) = compile(exe, &src, dir.path(), arena);
        let route_name = route(arena);
        assert!(
            !artifact.exists(),
            "B17: {route_name} must not emit an artifact for {name}: {report}"
        );
        assert!(
            report.contains(code),
            "B17: {route_name} must diagnose {name} as {code}: {report}"
        );
    }
}

fn route(arena: bool) -> &'static str {
    if arena {
        "arena"
    } else {
        "legacy"
    }
}

// ── 1. the canonical release is accepted and runs ──────────────────────────

const WHOLE_LOCAL_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    أرجع 0
}
"#;

#[test]
fn b17_01_a_whole_local_release_is_accepted_and_runs() {
    let exe = env!("CARGO_BIN_EXE_shahin");
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("accept workspace");
        let src = workspace(
            dir.path(),
            &format!("accept_{}.sha", route(arena)),
            WHOLE_LOCAL_RELEASE,
        );
        let (report, artifact) = compile(exe, &src, dir.path(), arena);
        assert!(
            artifact.exists(),
            "B17: {} must accept a canonical whole-local release: {report}",
            route(arena)
        );
        assert_eq!(
            run_code(&artifact, dir.path()),
            Some(0),
            "B17: the released program must run: {report}"
        );
    }
}

// ── 2. the released place is dead: a read is use-after-free ───────────────

#[test]
fn b17_02_reading_the_released_place_is_rejected() {
    refused_on_both_routes(
        "read_after_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    متغير ن = مصفوفة_طول(أرقام)
    أرجع ن
}
"#,
        UAM_USE,
    );
}

// ── 3. a second release is a double release ───────────────────────────────

#[test]
fn b17_03_a_second_release_is_rejected() {
    refused_on_both_routes(
        "double_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    مصفوفة_حرر(أرقام)
    أرجع 0
}
"#,
        UAM_USE,
    );
}

// ── 4. an element borrow live at the release dangles ──────────────────────

#[test]
fn b17_04_a_live_element_borrow_makes_the_release_fail() {
    refused_on_both_routes(
        "borrow_live_at_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    متغير س = &أرقام[0]
    مصفوفة_حرر(أرقام)
    أرجع *س
}
"#,
        ELEMENT_USE_AFTER_FREE,
    );
}

// ── 5. an element write after the release is use-after-free ───────────────

#[test]
fn b17_05_an_element_write_after_the_release_is_rejected() {
    refused_on_both_routes(
        "element_write_after_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    مصفوفة_حرر(أرقام)
    أرقام[0] = 5
    أرجع 0
}
"#,
        UAM_USE,
    );
}

// ── 6. control flow is followed: branch join ──────────────────────────────

#[test]
fn b17_06_a_release_in_a_branch_reaches_the_use_after_the_join() {
    refused_on_both_routes(
        "branch_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    متغير ع = 1
    إذا ع > 0 {
        مصفوفة_حرر(أرقام)
    }
    أرجع مصفوفة_طول(أرقام)
}
"#,
        UAM_USE,
    );
}

// ── 7. control flow is followed: loop back edge ───────────────────────────

#[test]
fn b17_07_a_release_in_a_loop_reaches_the_use_after_the_loop() {
    refused_on_both_routes(
        "loop_release",
        r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    متغير ع = 0
    بينما ع < 1 {
        مصفوفة_حرر(أرقام)
        ع = ع + 1
    }
    أرجع مصفوفة_طول(أرقام)
}
"#,
        UAM_USE,
    );
}

// ── 8. non-canonical shapes are evidence gaps (gate level) ────────────────

fn tid() -> CompilerTypeId {
    make_compiler_type_id(0)
}

fn release_only_function(argument: Operand) -> MirFunction {
    let mut mir = MirFunction::new();
    for _ in 0..2 {
        mir.add_local(tid(), Mutability::Mutable, None);
    }
    mir.add_block();
    mir.add_block();
    mir.param_count = 0;
    mir.blocks[0].terminator = Terminator::Call {
        func: Operand::Constant(tid(), Constant::String("shahin_array_free".into())),
        args: vec![argument],
        destination: None,
        target: 1,
        unwind: 1,
        return_type: Some(tid()),
    };
    mir.blocks[1].terminator = Terminator::Return { value: None };
    mir
}

fn gate_input() -> OwnershipInput {
    OwnershipInput {
        type_props: TypePropertyMap::new(),
        receiver_kinds: HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(CanonicalBorrowTable::default()),
        canonical_move: Some(CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        }),
    },
        front_end_ownership_error: false,
}

fn element_obligation(report: &GateReport) -> &shahin::ownership_gate::ObligationVerdict {
    report
        .obligations
        .iter()
        .find(|o| o.code == OGA_ELEMENT_BORROW_CONFLICT)
        .expect("the element obligation must be emitted for a release-bearing function")
}

#[test]
fn b17_08_non_canonical_release_shapes_are_evidence_gaps() {
    let projected = release_only_function(Operand::Copy(
        tid(),
        Place::Local {
            local: 0,
            projection: vec![Projection::Field(0)],
        },
    ));
    let moved = release_only_function(Operand::Move(tid(), Place::local_only(0)));

    for (label, mir) in [("projected", projected), ("move", moved)] {
        let report = OwnershipForward::new(gate_input()).evaluate(std::slice::from_ref(&mir));
        let obligation = element_obligation(&report);
        assert_eq!(
            obligation.status,
            ObligationStatus::Unavailable,
            "B17: a {label} release operand is an evidence gap, not a pass: {}",
            obligation.reason
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == RELEASE_UNMODELED),
            "B17: the {label} shape must name {RELEASE_UNMODELED}: {:?}",
            report.diagnostics
        );
        assert!(
            obligation
                .reason
                .contains("release candidates=1 validated=0 unavailable=1"),
            "B17: the {label} release must be counted honestly: {}",
            obligation.reason
        );
    }
}

// ── 9. a borrowed parameter is not an owned place ─────────────────────────

#[test]
fn b17_09_a_borrowed_parameter_cannot_be_released() {
    refused_on_both_routes(
        "parameter_release",
        r#"دالة حرر_مصفوفة(أ: مصفوفة) {
    مصفوفة_حرر(أ)
}
دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    حرر_مصفوفة(أرقام)
    أرجع 0
}
"#,
        RELEASE_UNMODELED,
    );
}

// ── 10. one release is emitted and the counters are honest ────────────────

#[test]
fn b17_10_one_release_is_emitted_and_the_counters_are_honest() {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let dir = tempfile::tempdir().expect("ir workspace");
    let src = workspace(dir.path(), "single_release.sha", WHOLE_LOCAL_RELEASE);

    // The reported reason carries the release section only when a release
    // exists, and it says exactly what was decided.
    let (report, artifact) = compile(exe, &src, dir.path(), false);
    assert!(artifact.exists(), "the accept fixture must build: {report}");
    assert!(
        report.contains("release candidates=1 validated=1 unavailable=0 violations=0"),
        "B17: the accepted release must be counted honestly: {report}"
    );

    // Exactly one `shahin_array_free` reaches the IR: the explicit release,
    // and no second scope-exit release of the same allocation.
    let out = Command::new(exe)
        .arg("--stop-after")
        .arg("ir")
        .arg(&src)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn shahin --stop-after ir");
    let ir = String::from_utf8_lossy(&out.stdout);
    let calls = ir
        .lines()
        .filter(|line| {
            line.trim_start()
                .starts_with("call void @shahin_array_free(i8*")
        })
        .count();
    assert_eq!(
        calls, 1,
        "B17: an explicit release must be the ONLY release in the IR:\n{ir}"
    );
}
