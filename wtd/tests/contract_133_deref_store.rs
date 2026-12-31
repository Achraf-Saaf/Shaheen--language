// Acceptance + regression tests for CONTRACT-133 (#133 / #88).
//
// Decision context (SH-UNIFICATION-01 phase 4, 2026-11-06):
//   D-6 — `OwnershipForward` is the terminal authority for ownership verdicts.
//   D-8 — lowering collects and converts facts; it does not create a competing
//         ownership verdict authority.
//
// What used to happen (measured, .temp/slice138/baseline.tsv):
//   `دالة عدّل(س: &عدد) { *س = 9 }` on the arena route was refused by LOWERING
//   (`AO-ARENA-REF-STORE-NEEDS-MUTABLE-01`, arena_to_mir.rs:5255), while the
//   legacy route compiled the same program and ran it (rc=2). One program, two
//   answers, and neither answer came from the ownership authority.
//
// What must happen now:
//   1. Lowering records `MirDerefStoreFact` for every store through a reference.
//   2. `OwnershipForward` evaluates `OGA-DEREF-STORE` and rejects shared / raw.
//   3. Both routes reach the same verdict through the same authority.
//
// Cells run the CURRENT binary on isolated fixtures — a shared fixture raced
// under parallel execution and produced spurious failures (measured 2026-11-06
// on tests/arena_unannotated_return.rs), so each cell owns its directory.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

struct Run {
    exit: i32,
    log: String,
    artifact: bool,
    artifact_path: PathBuf,
}

fn run(cell: &str, code: &str, arena: bool) -> Run {
    let dir = std::env::temp_dir().join("contract_133").join(cell);
    let dir = dir.to_string_lossy().to_string();
    fs::create_dir_all(&dir).expect("create fixture dir");
    let src = format!("{}/input.sha", dir);
    fs::write(&src, code).expect("write fixture");

    let exe = shahin_exe();
    let mut cmd = Command::new(&exe);
    cmd.arg("--dump-gate-report");
    if arena {
        cmd.arg("--arena");
    }
    // The compiler writes its temporary artifacts under TEMP/TMP. The machine
    // default (`the system temp dir`) is not writable for this user, which made every cell
    // fail with "Cannot create temporary file" instead of the behaviour under
    // test (measured 2026-11-06). Pin both to the cell's own directory.
    let output = cmd
        .current_dir(&dir)
        .env("TEMP", &dir)
        .env("TMP", &dir)
        .arg("input.sha")
        .output()
        .expect("run shahin");

    let log = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Run {
        exit: output.status.code().unwrap_or(-1),
        log,
        artifact: PathBuf::from(format!("{}/output.exe", dir)).exists(),
        artifact_path: PathBuf::from(format!("{}/output.exe", dir)),
    }
}

const SHARED_REF_STORE: &str = "دالة عدّل(س: &عدد) {\n    *س = 9\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = 5\n    عدّل(&ج)\n    أرجع ج\n}\n";

const MUTABLE_REF_STORE: &str = "دالة عدّل(س: &متحرك عدد) {\n    *س = 9\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = 5\n    عدّل(&متحرك ج)\n    أرجع ج\n}\n";

// ── (1) the gate names the refusal on BOTH routes ────────────────────────

#[test]
fn a1_arena_gate_refuses_a_write_through_a_shared_reference() {
    let r = run("a1_arena", SHARED_REF_STORE, true);
    assert!(
        r.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "the gate must name the shared-reference store (CONTRACT-133):\n{}",
        r.log
    );
    assert!(!r.artifact, "no artifact may survive a refused store");
    assert_ne!(r.exit, 0, "a refused program must not exit 0");
}

#[test]
fn a2_legacy_reports_the_same_obligation_as_arena() {
    let arena = run("a2_arena", SHARED_REF_STORE, true);
    let legacy = run("a2_legacy", SHARED_REF_STORE, false);
    assert!(
        arena.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "arena route must name the obligation:\n{}",
        arena.log
    );
    assert!(
        legacy.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "the legacy route must reach the same authority, not a different one:\n{}",
        legacy.log
    );
    assert_eq!(
        arena.artifact, legacy.artifact,
        "one program may not produce an artifact on one route and not the other"
    );
}

// ── (2) the gate does not fire on a legal mutable store ──────────────────

#[test]
fn a3_mutable_reference_store_is_accepted() {
    let r = run("a3_arena", MUTABLE_REF_STORE, true);
    assert!(
        !r.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "a `&متحرك` store is legal and must not be refused:\n{}",
        r.log
    );
    assert!(
        r.log.contains("deref_store_checked=1"),
        "the gate must have inspected the store (checked=N):\n{}",
        r.log
    );
    assert!(
        r.log.contains("deref_store_violations=0"),
        "a legal store has no violation:\n{}",
        r.log
    );
}

#[test]
fn a4_mutable_reference_store_agrees_across_routes() {
    let arena = run("a4_arena", MUTABLE_REF_STORE, true);
    let legacy = run("a4_legacy", MUTABLE_REF_STORE, false);
    assert_eq!(
        arena.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        legacy.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "both routes must agree on a legal store"
    );
    assert!(
        !arena.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "the legal store must be accepted:\n{}",
        arena.log
    );
}

// ── (3) lowering no longer issues a competing verdict ────────────────────

#[test]
fn a5_lowering_does_not_issue_a_second_verdict_on_the_gate_route() {
    let r = run("a5_arena", SHARED_REF_STORE, true);
    assert!(
        !r.log.contains("AO-ARENA-REF-STORE-NEEDS-MUTABLE-01"),
        "D-8: lowering must collect the fact, not rule on it:\n{}",
        r.log
    );
}

// ── (3b) the referent owns the value it is given ─────────────────────────
//
// A store through a reference installs a VALUE into the referent's storage.
// When that storage owns its value (`نص`), the store has to supply a heap
// string: the pre-fix backend wrote the literal's static pointer into the
// slot, the slot's destructor free()d a program-image address, and the
// process died at teardown with STATUS_HEAP_CORRUPTION (0xc0000374) — after
// printing the right text, so only the exit status exposed it.

const MUTABLE_STRING_REF_STORE: &str = "دالة رئيسية() -> عدد {\n    متغير ن = \"أ\"\n    \
متغير س = &متحرك (ن)\n    *س = \"ت\"\n    اطبع(ن)\n    أرجع 0\n}\n";

#[test]
fn a6_a_string_store_through_a_reference_is_owned_by_the_referent() {
    let r = run("a6_string_store", MUTABLE_STRING_REF_STORE, false);
    assert!(
        r.artifact,
        "the program is legal; the string value is the object under test:\n{}",
        r.log
    );
    let out = Command::new(&r.artifact_path)
        .current_dir(r.artifact_path.parent().expect("cell dir"))
        .output()
        .expect("run artifact");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the referent must own the replacement and release it exactly once: {stdout} {stderr}"
    );
    assert!(
        stdout.contains('ت'),
        "the store must change the referent's value: {stdout}"
    );
}

// ── (4) regression guards: the obligation never blocks a legal program ───

#[test]
fn r1_plain_scalar_program_still_compiles() {
    // The obligation must never fire on a program that has no store through a
    // reference: that is the whole point of moving the authority to the gate
    // (a fact that does not exist can not be graded).
    let code = "دالة رئيسية() -> عدد {\n    متغير ج = 5\n    أرجع ج\n}\n";
    let r = run("r1_plain", code, true);
    assert!(
        !r.log.contains("OGA-DEREF-STORE-SHARED-REF"),
        "the new obligation must not fire without a store:\n{}",
        r.log
    );
    assert!(
        r.log.contains("deref_store_checked=0"),
        "a program with no deref store checks nothing (gate metrics must be \
         observability, not decoration):\n{}",
        r.log
    );
}

#[test]
fn r2_unannotated_return_fix_is_still_intact() {
    // #139 must not regress: an unannotated function returning a value keeps a
    // value return type, not Void.
    let code = "داله main() {\n    أرجع 7\n}\n";
    let r = run("r2_unannotated", code, true);
    assert!(
        !r.log.contains("define void @shahin_main()"),
        "#139 must not regress:\n{}",
        r.log
    );
}

// ── (5) AO-LEGACY-REF-FIELD-STORE-NO-FACT-01 (E3) ───────────────────────
//
// A projected store whose base is a reference (`ن.س = 9` where `ن: &نقطة`) is
// a store THROUGH that reference: the emitter loads the pointer out of the
// base slot and writes the pointee. Legacy lowering used to build the field
// place and call `lower_projected_field_store` WITHOUT recording a
// `MirDerefStoreFact`, so the terminal authority never saw the store and the
// route compiled and ran it (measured: program exit 9) while the arena route
// refused it. Recorded 2026-11-08; the witness lives at
// `.temp/slice138/w_fieldstore_shared.sha`.

const FIELD_STORE_THROUGH_SHARED_REF: &str = "هيكل نقطة {\n    س: عدد,\n}\n\n\
دالة اضبط(ن: &نقطة) {\n    ن.س = 9\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = نقطة { س: 1 }\n    اضبط(&ج)\n    أرجع ج.س\n}\n";

const FIELD_STORE_THROUGH_MUTABLE_REF: &str = "هيكل نقطة {\n    س: عدد,\n}\n\n\
دالة اضبط(ن: &متحرك نقطة) {\n    ن.س = 9\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = نقطة { س: 1 }\n    اضبط(&متحرك ج)\n    اطبع(ج.س)\n    أرجع 0\n}\n";

const FIELD_STORE_ON_A_VALUE_LOCAL: &str = "هيكل نقطة {\n    س: عدد,\n}\n\n\
دالة رئيسية() -> عدد {\n    متغير ج = نقطة { س: 1 }\n    ج.س = 9\n    أرجع ج.س\n}\n";

#[test]
fn e1_field_store_through_a_shared_reference_is_refused_on_both_routes() {
    let arena = run("e1_arena", FIELD_STORE_THROUGH_SHARED_REF, true);
    let legacy = run("e1_legacy", FIELD_STORE_THROUGH_SHARED_REF, false);
    for (route, r) in [("arena", &arena), ("legacy", &legacy)] {
        assert!(
            r.log.contains("OGA-DEREF-STORE-SHARED-REF"),
            "{route}: a field store through `&` must reach the terminal \
             authority (E3 — it used to be invisible on legacy):\n{}",
            r.log
        );
        assert!(
            r.log.contains("deref_store_checked=1"),
            "{route}: the gate must have counted the store:\n{}",
            r.log
        );
        assert!(
            r.log.contains("deref_store_violations=1"),
            "{route}: the shared store is one violation:\n{}",
            r.log
        );
        assert_ne!(r.exit, 0, "{route}: a refused program must not exit 0");
        assert!(!r.artifact, "{route}: no artifact may survive a refusal");
    }
    assert_eq!(
        arena.artifact, legacy.artifact,
        "one program may not produce an artifact on one route and not the other"
    );
}

#[test]
fn e2_field_store_through_a_mutable_reference_updates_the_referent() {
    let r = run("e2_legacy", FIELD_STORE_THROUGH_MUTABLE_REF, false);
    assert!(
        r.artifact,
        "a `&متحرك` field store is legal and must compile:\n{}",
        r.log
    );
    assert!(
        r.log.contains("deref_store_checked=1") && r.log.contains("deref_store_violations=0"),
        "the legal store must be inspected and cleared:\n{}",
        r.log
    );
    let out = Command::new(&r.artifact_path)
        .current_dir(r.artifact_path.parent().expect("cell dir"))
        .output()
        .expect("run artifact");
    assert_eq!(out.status.code(), Some(0), "the program must run clean");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains('9'),
        "the store must reach the referent: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn e3_a_value_field_store_records_no_deref_fact() {
    let r = run("e3_value", FIELD_STORE_ON_A_VALUE_LOCAL, false);
    assert!(
        r.artifact,
        "a field store on an owned local stays legal:\n{}",
        r.log
    );
    assert!(
        r.log.contains("deref_store_checked=0"),
        "no reference is involved, so no deref fact may be recorded:\n{}",
        r.log
    );
}
