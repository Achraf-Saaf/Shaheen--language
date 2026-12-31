//! SH-UNIFICATION-01 stage 3 — AO-ARENA-PROJECTED-COPY-FIELD-01.
//!
//! `OwnershipPass::visit_let_statement` recorded `متغير س = ع.حقل` as a partial
//! move whenever the STRUCT was non-Copy — the field's own type was never
//! consulted. For a Number/Boolean/Char/Byte (or `نسخ_مباشر`) field that is a
//! copy, not a move, so the walk marked a live field as moved and refused every
//! later use of it and of the struct as a whole.
//!
//! `compiler/combined.sha` is the corpus witness: `متغير بداية = س.الموقع`
//! (Number) inside `اقرأ_معرف`, then `س.الموقع` twice and `الحالة: س` in the
//! result literal — three false diagnostics, so the arena route stopped
//! `PRE-GATE` while the legacy route compiled the module (its own codegen
//! defect is separate, #55). The repair decides Copy from the FieldAccess
//! node's own TypeId, presence-only (the `type_id_for` default 0 is Number,
//! i.e. Copy — an absent type must never become "copy").
//!
//! Contract: the positive control runs; both negative controls still refuse, so
//! the repair narrows "what counts as a move" and does not disable partial-move
//! tracking. Arabic Script is embedded as `\u{...}` escapes so this file stays
//! ASCII-only.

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

/// The two refusal sentences exactly as the walk emits them.
/// "منقول ولا يمكن استخدامه" — moved and cannot be used.
const FIELD_MOVED_SENTENCE: &str = "\u{645}\u{646}\u{642}\u{648}\u{644} \u{648}\u{644}\u{627} \u{64a}\u{645}\u{643}\u{646} \u{627}\u{633}\u{62a}\u{62e}\u{62f}\u{627}\u{645}\u{647}";
/// "بعد نقل حقل منه" — after moving a field out of it.
const WHOLE_AFTER_MOVE: &str =
    "\u{628}\u{639}\u{62f} \u{646}\u{642}\u{644} \u{62c}\u{632}\u{621} \u{645}\u{646}\u{647}";

fn has_field_moved(out: &str) -> bool {
    out.contains(FIELD_MOVED_SENTENCE)
}

fn has_whole_use(out: &str) -> bool {
    out.contains(WHOLE_AFTER_MOVE)
}

/// Positive control: a Copy field read is a copy, so the field and the whole
/// struct stay usable and the program executes (prints 6, 6, 5).
#[test]
fn a_copy_field_read_is_not_a_partial_move_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_projected_copy_field.sha",
        dir.path(),
        &["--arena"],
    );
    assert!(
        !has_field_moved(&out) && !has_whole_use(&out),
        "a Copy field read was still recorded as a partial move:\n{}",
        tail(&out)
    );
    assert_eq!(code, Some(0), "the program was refused:\n{}", tail(&out));
    let program = program_output(&out);
    assert!(
        program.contains("6\n6\n5\n"),
        "expected 6, 6, 5 from the executed program, got:\n{:?}",
        program
    );
}

/// Parity half: the legacy route compiles the same shape. The defect is the
/// unified core's, not a language change.
#[test]
fn the_legacy_route_also_reads_a_copy_field_twice() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_projected_copy_field.sha", dir.path(), &[]);
    assert_eq!(
        code,
        Some(0),
        "legacy refused the Copy field read:\n{}",
        tail(&out)
    );
    assert!(
        program_output(&out).contains("6\n6\n5\n"),
        "legacy did not produce 6, 6, 5:\n{}",
        tail(&out)
    );
}

/// Negative control: an owning (non-Copy) field really is moved, so a second
/// use of that field is refused.
#[test]
fn a_non_copy_field_read_is_still_a_move() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_projected_move_field.sha",
        dir.path(),
        &["--arena"],
    );
    assert_ne!(
        code,
        Some(0),
        "a use-after-move of an owning field was accepted:\n{}",
        tail(&out)
    );
    assert!(
        has_field_moved(&out),
        "refused, but not for the field-moved reason:\n{}",
        tail(&out)
    );
}

/// Negative control: the whole struct is unavailable after a real partial
/// move, even though the moved field's own type is not consulted on this path.
#[test]
fn a_whole_struct_use_after_a_non_copy_field_move_is_still_refused() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_projected_move_whole_use.sha",
        dir.path(),
        &["--arena"],
    );
    assert_ne!(
        code,
        Some(0),
        "a whole-struct use after a partial move was accepted:\n{}",
        tail(&out)
    );
    assert!(
        has_whole_use(&out),
        "refused, but not for the whole-struct reason:\n{}",
        tail(&out)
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
