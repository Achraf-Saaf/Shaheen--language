// AO-ARENA-FIELD-STORE-REF-01 (#124) — a holder's SECOND use through the `(*م)`
// spelling is a use, not a use-after-end.
//
// Measured 2026-11-05 (`.temp/probe124/variants.sh`, six fixtures sharing one
// prefix — `متغير ه = شخص {…}; متغير م = &mut ه;` then two statements):
//
// | second statement spelling | arena before #124 | legacy |
// | ------------------------- | ----------------- | ------ |
// | `م.اسم` after `م.عمر`     | accept            | accept |
// | `(*م).عمر` after `(*م).عمر` | **reject** `استخدام مرجع 'م' بعد انتهاء استعارته` | accept |
// | `(*م).عمر` after `م.عمر`  | **reject**        | accept |
// | `م.عمر` after `(*م).عمر`  | accept            | accept |
//
// The pass runs FORWARD and the removed arm asked it a BACKWARD question: with a
// holder, `nll_end_for` ends the borrow at the holder's last use and
// `is_borrow_live_at` requires `location <= end`. At a use site the holder's last
// use over the whole body is by definition at least `location`, so a correct end
// can only answer "live"; the arm was therefore reachable ONLY through
// "last use *so far*", i.e. through the walk's own position. It punished the `*`
// spelling because only that spelling routes through `check_dangling_use` — the
// plain `م.حقل` spelling never asks the question. Same place, two spellings, one
// verdict: the defect was in the check, not in the program.
//
// What these cells pin: (1) the false rejects are gone, (2) the routes AGREE on
// the repaired program (SH-UNIFICATION-01 is the point), and (3) the checks that
// DO have forward evidence still fire — so this is not a softening.

use std::fs;
use std::path::Path;
use std::process::Command;

const WITNESS: &str = r#"هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    م.عمر = 41;
    (*م).عمر = 42;
    ارجع ه.عمر;
}
"#;

const TWO_DEREF_STORES: &str = r#"هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    (*م).عمر = 41;
    (*م).اسم = "after";
    ارجع ه.عمر;
}
"#;

/// Writes `source` into its own directory and returns (dir, source path).
fn workspace(dir: &Path, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

/// The unified chain, as the CLI actually runs it: `--arena --dump-gate-report`.
fn arena_report(exe: &str, source: &Path, dir: &Path) -> (bool, String) {
    let out = Command::new(exe)
        .arg("--dump-gate-report")
        .arg("--arena")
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
    (out.status.success(), text)
}

// ── (1) the measured false rejects ───────────────────────────────────────

#[test]
fn ao_ref_reuse_plain_then_deref_store_is_accepted() {
    let dir = tempfile::tempdir().expect("witness workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "witness.sha", WITNESS);
    let (_, report) = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("[GATE-REPORT] verdict=Accept"),
        "a `&mut` holder stays live across its own uses, whatever spelling follows: {report}"
    );
    assert!(
        !report.contains("بعد انتهاء استعارته"),
        "the forward-walk artifact must not come back: {report}"
    );
    // MEASURED: the CLI RUNS what it compiles, so a program that returns 42 makes
    // the process exit 42 — `status.success()` is not the acceptance signal here.
    // The evidence that the arena chain accepted and lowered is the gate verdict
    // plus the executable it left behind.
    assert!(
        dir.path().join("output.exe").exists(),
        "an accepted witness must reach codegen: {report}"
    );
    assert!(
        !report.contains("[E-OWNERSHIP]") && !report.contains("[E-BORROW-CONFLICT]"),
        "no diagnostic may be printed for the witness: {report}"
    );
}

#[test]
fn ao_ref_reuse_deref_then_deref_store_is_accepted() {
    let dir = tempfile::tempdir().expect("two-deref workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "two_deref.sha", TWO_DEREF_STORES);
    let (_, report) = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("[SH-UNI-WALK] verdict=accept"),
        "two `(*م)` stores are two uses of one live holder: {report}"
    );
}

// ── (2) the routes agree ─────────────────────────────────────────────────

#[test]
fn ao_ref_reuse_routes_agree_and_the_store_is_real() {
    let dir = tempfile::tempdir().expect("parity workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "parity.sha", WITNESS);

    let (_, arena_report) = arena_report(exe, &src, dir.path());
    assert!(
        arena_report.contains("[SH-UNI-WALK] verdict=accept"),
        "the walk must accept the witness: {arena_report}"
    );
    assert!(
        arena_report.contains("[GATE-REPORT] verdict=Accept"),
        "arena route must accept: {arena_report}"
    );

    // The default (legacy) route on the same file: it accepted before this slice
    // and must still accept — the point of the repair is agreement, not a win.
    // The artifact is removed first so that an executable afterwards can only have
    // come from the legacy route.
    let artifact = dir.path().join("output.exe");
    let _ = std::fs::remove_file(&artifact);
    let legacy = Command::new(exe)
        .arg(&src)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn legacy route");
    let legacy_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&legacy.stdout),
        String::from_utf8_lossy(&legacy.stderr)
    );
    assert!(
        !legacy_text.contains("[E-OWNERSHIP]") && !legacy_text.contains("[E-BORROW-CONFLICT]"),
        "both routes must accept the same program (legacy printed a refusal): {legacy_text}"
    );
    assert!(
        artifact.exists(),
        "the legacy route must also reach codegen: {legacy_text}"
    );

    // Behaviour, not just verdicts: `م.عمر = 41` then `(*م).عمر = 42` then
    // `ارجع ه.عمر` is 42 only if the store reached the referent.
    let run = Command::new(&artifact)
        .current_dir(dir.path())
        .output()
        .expect("run the built program");
    assert_eq!(
        run.status.code(),
        Some(42),
        "the deref store must write through to the original owner"
    );
}

// ── (3) the guards: checks with real evidence still fire ─────────────────

/// Two live `&mut` holders of one owner is a conflict the pass can see at the
/// access site — and it must still be refused with the canonical tag.
#[test]
fn ao_two_live_mutable_holders_still_conflict() {
    let dir = tempfile::tempdir().expect("overlap workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "overlap.sha",
        r#"هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &mut ه;
    متغير ن = &mut ه;
    م.عمر = 41;
    ن.عمر = 42;
    ارجع 0;
}
"#,
    );
    let (ok, report) = arena_report(exe, &src, dir.path());
    assert!(
        report.contains("[E-BORROW-CONFLICT]"),
        "the region conflict is decided at the access site, not from a walk artifact: {report}"
    );
    assert!(
        !report.contains("[GATE-REPORT] verdict=Accept"),
        "overlapping mutable holders must not pass the gate: {report}"
    );
    assert!(!ok, "the program must not build: {report}");
    assert!(
        !dir.path().join("output.exe").exists(),
        "a refused program must not leave an executable"
    );
}

/// A shared (`&`) holder must never authorize a field write.
#[test]
fn ao_shared_holder_still_cannot_write_a_field() {
    let dir = tempfile::tempdir().expect("shared workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "shared.sha",
        r#"هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "before", عمر: 1 };
    متغير م = &ه;
    م.عمر = 42;
    ارجع 0;
}
"#,
    );
    let (_, report) = arena_report(exe, &src, dir.path());
    assert!(
        !report.contains("[GATE-REPORT] verdict=Accept"),
        "a shared reference must not authorize a field write: {report}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "a refused program must not leave an executable"
    );
}

/// Recorded as measured, not as hoped: when the referent is MOVED away and the
/// holder is then used through `(*م)`, the refusal comes from the gate and from
/// the legacy route — the walk itself prints `verdict=accept` (its dangling half
/// keys on `ref_holders`, and nothing registered this pair). The cell pins that
/// no executable escapes; the walk's silence is filed as a residual, not hidden.
#[test]
fn ao_moved_referent_deref_is_still_refused_downstream() {
    let dir = tempfile::tempdir().expect("dangling workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(
        dir.path(),
        "dangling.sha",
        r#"هيكل شخص { اسم: نص, عمر: عدد }
دالة رئيسي() -> عدد {
    متغير ه = شخص { اسم: "ب", عمر: 1 };
    متغير م = &mut ه;
    متغير ن = ه;
    (*م).عمر = 42;
    ارجع 0;
}
"#,
    );
    let (ok, report) = arena_report(exe, &src, dir.path());
    assert!(
        !ok,
        "using a holder after its referent moved must not build: {report}"
    );
    assert!(
        !dir.path().join("output.exe").exists(),
        "the refusal must happen before codegen: {report}"
    );
}
