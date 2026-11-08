// D-8 evidence pin (06-11-2026) — measured, not decided.
//
// Docs: docs/compiler/D-8-EVIDENCE-MEMO.md (§4–§5) and
//       docs/compiler/AO-LEGACY-PARTIAL-MOVE-INVISIBLE-01.md.
// Raw run: .temp/verify_d8/d8matrix.sh -> RESULTS.tsv.
//
// What the measurement found, in one line each:
//
// * Neither route has an ELEMENT PLACE in the served MIR. Legacy lowers
//   `س.عناصر[0]` as a runtime `shahin_array_get` CALL into a fresh value local
//   (`n_Index_proj = 0`, `n_Move` unchanged between the move fixture and the
//   read-only control), so a moved element is indistinguishable from a read one
//   and the later use is served with the element's ORIGINAL value.
// * The arena route refuses the same shape at LOWERING (`AO-ARENA-INDEX`), and
//   its OWN walk says `verdict=accept diags=0` first — the protection today is
//   the capability gate, not an ownership verdict.
// * For a WHOLE-FIELD move the two routes AGREE on the verdict (2026-11-08):
//   `س.عناصر` is `مصفوفة<نص>`, whose elements are deep-duplicable, so reading it
//   is a VALUE READ (src/transfer_source.rs, DuplicatedArrayField) and not a
//   move. Legacy proves it in the IR (`array_clone_*` + `shahin_strdup`), and the
//   arena walk now applies the same rule (`verdict=accept diags=0`). The arena
//   route still fails closed at LOWERING (AO-ARENA-*): that is the D-8 carrier
//   gap, not an ownership verdict.
//
// These cells PIN THE CURRENT BEHAVIOUR (both the good and the defective half).
// They are not an acceptance test for any D-8 option: if D-8 lands an element
// place, the `element_*` cells are expected to be restated. The field-move
// parity cell was restated on 2026-11-08 from "divergent" to "both accept" when
// the walk was aligned with the documented value-read rule (doc §5).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ELEMENT_MOVE_THEN_ELEMENT_USE: &str = r#"هيكل حاويه { عناصر: مصفوفة<نص> }
دالة رئيسية() -> عدد {
    متغير س = حاويه { عناصر: ["أ", "ب"] }
    متغير م = س.عناصر[0]
    اطبع(س.عناصر[0])
    أرجع 0
}
"#;

const ELEMENT_DOUBLE_MOVE: &str = r#"هيكل حاويه { عناصر: مصفوفة<نص> }
دالة رئيسية() -> عدد {
    متغير س = حاويه { عناصر: ["أ", "ب"] }
    متغير م = س.عناصر[0]
    متغير ن = س.عناصر[0]
    أرجع 0
}
"#;

const ELEMENT_READ_ONLY: &str = r#"هيكل حاويه { عناصر: مصفوفة<نص> }
دالة رئيسية() -> عدد {
    متغير س = حاويه { عناصر: ["أ", "ب"] }
    اطبع(س.عناصر[0])
    أرجع 0
}
"#;

const WHOLE_FIELD_MOVE_THEN_USE: &str = r#"هيكل حاويه { عناصر: مصفوفة<نص> }
دالة رئيسية() -> عدد {
    متغير س = حاويه { عناصر: ["أ", "ب"] }
    متغير م = س.عناصر
    اطبع(س.عناصر[0])
    أرجع 0
}
"#;

struct Outcome {
    rc: i32,
    produced: bool,
    artifact: PathBuf,
    stdout: String,
    log: String,
}

fn compile(dir: &Path, name: &str, source: &str, arena: bool) -> Outcome {
    fs::write(dir.join(format!("{name}.sha")), source).expect("write fixture");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report");
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg(dir.join(format!("{name}.sha")))
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    let log = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let artifact = dir.join("output.exe");
    let produced = artifact.exists();
    let stdout = if produced {
        let run = Command::new(&artifact)
            .current_dir(dir)
            .output()
            .expect("run artifact");
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n")
    } else {
        String::new()
    };
    Outcome {
        rc: out.status.code().unwrap_or(-1),
        produced,
        artifact,
        stdout: stdout.trim().to_string(),
        log,
    }
}

fn workspace(name: &str) -> tempfile::TempDir {
    tempfile::tempdir().expect(name)
}

// ── (1) the adopted route refuses the element shape at LOWERING, not in the walk ──

#[test]
fn element_move_is_refused_by_arena_lowering_after_the_walk_accepted_it() {
    for (name, source) in [
        ("element_move_then_use", ELEMENT_MOVE_THEN_ELEMENT_USE),
        ("element_double_move", ELEMENT_DOUBLE_MOVE),
    ] {
        let dir = workspace("arena-element-refusal");
        let o = compile(dir.path(), name, source, true);
        assert!(
            o.log.contains("[SH-UNI-WALK] verdict=accept"),
            "the ownership walk does NOT reject an element move — the refusal is \
             not an ownership verdict: {name}\n{}",
            o.log
        );
        assert!(
            o.log.contains("AO-ARENA-INDEX"),
            "the carrier must name the missing element-place capability: {name}\n{}",
            o.log
        );
        assert!(!o.produced, "fail closed means no artifact: {name}");
        assert_ne!(o.rc, 0, "the refusal must be a compile failure: {name}");
    }
}

// ── (2) legacy cannot tell a moved element from a read element ──────────────────

#[test]
fn legacy_serves_the_moved_element_as_a_plain_read_with_its_original_value() {
    let dir = workspace("legacy-element-read");
    let moved = compile(dir.path(), "moved", ELEMENT_MOVE_THEN_ELEMENT_USE, false);
    let read = compile(dir.path(), "read", ELEMENT_READ_ONLY, false);

    assert_eq!(moved.rc, 0, "{}", moved.log);
    assert!(moved.produced, "legacy compiles the shape");
    // Behavioural half of the finding: the "moved-from" element still reads "أ".
    assert_eq!(moved.stdout, "أ");
    // And the read-only control is served identically — same gate verdict, same
    // counters, same observable output. The engines have no element move fact.
    assert_eq!(read.stdout, "أ");
    for (tag, o) in [("moved", &moved), ("read", &read)] {
        assert!(
            o.log.contains("[GATE-REPORT] verdict=Accept"),
            "legacy accepts the {tag} shape: {}",
            o.log
        );
        assert!(
            o.log.contains("moves_classified=1"),
            "exactly one move is visible to legacy's counters in {tag} — the \
             array-literal move, never the element move: {}",
            o.log
        );
        assert!(
            o.log.contains("false_move=0"),
            "the counters report no false move in {tag}: {}",
            o.log
        );
    }
}

// ── (3) whole-field move: both routes agree — the read is a value read ─────────

#[test]
fn whole_field_move_is_a_value_read_on_both_routes_and_arena_fails_closed_at_lowering() {
    let dir = workspace("field-move-parity");
    let arena = compile(dir.path(), "field_move", WHOLE_FIELD_MOVE_THEN_USE, true);
    let legacy = compile(dir.path(), "field_move", WHOLE_FIELD_MOVE_THEN_USE, false);

    assert!(
        arena.log.contains("[SH-UNI-WALK] verdict=accept") && arena.log.contains("diags=0"),
        "a deep-duplicable array field read is a value read, not a move: {}",
        arena.log
    );
    assert!(
        !arena.log.contains("E-OWNERSHIP"),
        "no ownership rejection may remain for a value read: {}",
        arena.log
    );
    assert!(
        arena.log.contains("AO-ARENA-INDEX") || arena.log.contains("AO-ARENA-ARRAY-LITERAL"),
        "the arena route still fails closed on the array capability (D-8 gap): {}",
        arena.log
    );
    assert!(!arena.produced, "fail closed means no artifact");

    // Legacy agrees in verdict and serves a DEEP COPY of the field, so the later
    // read is not a use-after-move (IR witness: array_clone_* + shahin_strdup).
    assert!(
        legacy.log.contains("[GATE-REPORT] verdict=Accept"),
        "legacy must accept a value read: {}",
        legacy.log
    );
    assert_eq!(
        legacy.stdout, "أ",
        "the deep-copied array still holds the element after the read"
    );
    let ll = fs::read_to_string(dir.path().join("output.exe.ll"))
        .expect("legacy must leave the IR artifact next to output.exe");
    assert!(
        ll.contains("array_clone_alloc") && ll.contains("@shahin_strdup"),
        "legacy must deep-clone the duplicated array field, not move it"
    );
}

// ── (4) the neutral control: a Copy field move is accepted on BOTH routes ───────

#[test]
fn copy_field_move_then_use_is_served_identically_on_both_routes() {
    let source = r#"هيكل عدّاد { قيمة: عدد }
دالة رئيسية() -> عدد {
    متغير س = عدّاد { قيمة: 4 }
    متغير م = س.قيمة
    أرجع س.قيمة
}
"#;
    for arena in [true, false] {
        let dir = workspace("copy-field-parity");
        let o = compile(dir.path(), "copy_field", source, arena);
        assert!(
            o.produced,
            "a Copy field must not be refused by the move machinery (arena={arena}):\n{}",
            o.log
        );
        let run = Command::new(&o.artifact)
            .current_dir(dir.path())
            .output()
            .expect("run");
        assert_eq!(run.status.code(), Some(4), "arena={arena}");
    }
}
