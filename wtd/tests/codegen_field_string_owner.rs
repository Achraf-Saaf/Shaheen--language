//! S1 (`AO-RUNTIME-SOUNDNESS-01`) - a string LITERAL stored into an OWNING field must be
//! duplicated, not aliased.
//!
//! Measured defect: `tests/b23_probe_ambig.sha`
//!
//! ```text
//! struct Box { content: text }
//! func Main(flag: bool) -> number {
//!     var b = Box { content: "A" }
//!     if (flag) { b.content = "B" }
//!     return 0
//! }
//! ```
//!
//! The field store emitted `store i8* @.str.1, i8** %field` -- the literal lives in
//! read-only data -- and the struct's destructor then called `shahin_free` on it:
//! `STATUS_HEAP_CORRUPTION (0xc0000374)`. The non-projected `Rvalue::Use` path already
//! `strdup`ed string constants; the projected (field) path did not, so the same program was
//! sound or unsound depending on which slot received the value.
//!
//! The cell runs the real binary, which compiles AND runs the program, so a corrupted heap
//! surfaces as a non-zero exit with `0xc0000374` -- the only instrument that sees this class.
//! It FAILS on the parent binary and passes after the fix.
//!
//! The S1 program was restated under `AO-MAIN-WRAPPER-ARITY-01` (see `S1_FIELD_LITERAL`
//! below): it used to be executed only because the backend called a parameterful entry
//! with no arguments. The store-under-test is unchanged; the entry is now a real
//! parameterless `دالة الرئيسية`, and the cell additionally proves the branch ran.
//!
//! Arabic Script is embedded as `\u{...}` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

// The compiler writes its executable and intermediate LLVM file to shared
// workspace paths, so these runtime cells must not compile concurrently.
static CODEGEN_RUN_LOCK: Mutex<()> = Mutex::new(());

/// Struct with an owning `text` field; a branch reassigns that field from a
/// literal, and the taken branch prints a sentinel so "the cell ran the store"
/// is measured rather than assumed.
///
/// RESTATEMENT (`AO-MAIN-WRAPPER-ARITY-01`, 2026-11-05): the original cell put
/// the store inside `دالة الرئيسية(شرط: صحيح)` -- an entry function *with a
/// parameter*. That shape only "ran" because the synthesized `main` called it
/// with zero arguments, i.e. through undefined behaviour, and the branch taken
/// at runtime was whatever garbage the argument register held. The repaired
/// backend refuses such a call, so the old literal would have turned this cell
/// into a silent pass with nothing executed. The program now declares a real,
/// parameterless entry that calls the helper with `1`, so the store branch is
/// taken deterministically, and the assertion checks the sentinel print.
const S1_FIELD_LITERAL: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{635}\u{646}\u{62f}\u{648}\u{642} { \u{645}\u{62d}\u{62a}\u{648}\u{649}: \u{646}\u{635} }\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{641}\u{62d}\u{635}(\u{634}\u{631}\u{637}: \u{639}\u{62f}\u{62f}) -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{635}\u{646}\u{62f}\u{648}\u{642} { \u{645}\u{62d}\u{62a}\u{648}\u{649}: \"\u{623}\" }\n",
    "    \u{625}\u{630}\u{627} (\u{634}\u{631}\u{637} == 1) {\n",
    "        \u{635}.\u{645}\u{62d}\u{62a}\u{648}\u{649} = \"\u{628}\"\n",
    "        \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(7)\n",
    "    }\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{631}\u{62c}\u{639} \u{641}\u{62d}\u{635}(1)\n",
    "}\n",
);

/// Move one owning field from a multi-field aggregate, then let both the moved
/// value and the aggregate's residual fields reach their real runtime drops.
/// This exercises the default compiler path and catches duplicate destruction
/// that a gate-only MIR assertion cannot observe.
const S2_PARTIAL_FIELD_MOVE: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "    \u{62c}: \u{646}\u{635},\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}\u{646}\u{642}\u{648}\u{644} = \u{643}.\u{623}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// Pass a projected owning field through a by-value call, then drop the value
/// in the callee and the aggregate's remaining fields in the caller.
const S3_PROJECTED_MOVE_AS_CALL_ARGUMENT: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{62b}\u{644}\u{627}\u{62b}\u{64a} {\n",
    "    \u{623}: \u{646}\u{635},\n",
    "    \u{628}: \u{646}\u{635},\n",
    "    \u{62c}: \u{646}\u{635},\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} consume(\u{642}: \u{646}\u{635}) -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}\u{644}\u{643} = \u{642}\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{643} = \u{62b}\u{644}\u{627}\u{62b}\u{64a} { \u{623}: \"\u{633}\", \u{628}: \"\u{635}\", \u{62c}: \"\u{639}\" }\n",
    "    consume(\u{643}.\u{623})\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// Two borrows of distinct fields must retain distinct addresses in generated
/// code. The default-path regression expects the borrowed values 1 then 2.
const S4_SPLIT_BORROW_PRINT_DISTINCT_FIELDS: &str = concat!(
    "\u{647}\u{64a}\u{643}\u{644} \u{632}\u{648}\u{62c} {\n",
    "    \u{623}: \u{639}\u{62f}\u{62f}\n",
    "    \u{628}: \u{639}\u{62f}\u{62f}\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631}() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{632} = \u{632}\u{648}\u{62c} { \u{623}: 1\u{60c} \u{628}: 2 }\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}1 = &\u{632}.\u{623}\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}2 = &\u{632}.\u{628}\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(*\u{645}1)\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(*\u{645}2)\n",
    "}\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631}()\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

fn run_program(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    // Run from the cell directory because the compiler writes its executable there.
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&path)
        .current_dir(dir)
        // Keep the child compiler's temp paths scoped to this cell. Never
        // mutate process-wide TMP/TEMP: the TempDir is deleted at test exit.
        .env("TMP", dir)
        .env("TEMP", dir)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let program_stdout = dir.join("output.stdout");
    if let Ok(stdout) = std::fs::read_to_string(program_stdout) {
        return (format!("{combined}\n{stdout}"), out.status.code());
    }
    (combined, out.status.code())
}

#[test]
fn s1_string_literal_into_an_owning_field_is_duplicated_not_aliased() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "s1_field_literal.sha", S1_FIELD_LITERAL);
    assert!(
        !out.contains("0xc0000374"),
        "the destructor must not free a pointer into read-only data:\n{out}"
    );
    assert!(
        !out.contains("[ENTRY-SYNTH]"),
        "the cell must really run the store: a skipped synthesized entry means the \
         program never executed:\n{out}"
    );
    let printed: Vec<&str> = out
        .lines()
        .map(str::trim)
        .filter(|line| *line == "7")
        .collect();
    assert_eq!(
        printed,
        vec!["7"],
        "the taken branch must print its sentinel, proving the field store ran:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the program must compile and run cleanly (pre-fix: heap corruption):\n{out}"
    );
}

#[test]
fn s2_partial_field_move_destroys_moved_and_residual_fields_once() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "s2_partial_field_move.sha",
        S2_PARTIAL_FIELD_MOVE,
    );
    assert!(
        !out.contains("0xc0000374"),
        "partial move must not double-free an owned field:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the program must compile and run cleanly after a partial field move:\n{out}"
    );
}

#[test]
fn s3_projected_move_as_call_argument_transfers_ownership() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(
        dir.path(),
        "s3_projected_call_argument.sha",
        S3_PROJECTED_MOVE_AS_CALL_ARGUMENT,
    );
    assert!(
        !out.contains("0xc0000374"),
        "a projected call argument must not be double-freed:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the projected call transfer must compile and run cleanly:\n{out}"
    );
}

#[test]
fn s4_split_borrow_codegen_reads_distinct_projected_fields() {
    let _guard = CODEGEN_RUN_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let temp_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("split_borrow_test_tmp");
    std::fs::create_dir_all(&temp_root).expect("create workspace-local temp root");
    let dir = tempfile::Builder::new()
        .prefix("case-")
        .tempdir_in(temp_root)
        .expect("workspace-local tempdir");
    let (out, code) = run_program(
        dir.path(),
        "s4_split_borrow.sha",
        S4_SPLIT_BORROW_PRINT_DISTINCT_FIELDS,
    );
    let printed_numbers: Vec<_> = out
        .lines()
        .filter(|line| line.trim() == "1" || line.trim() == "2")
        .map(str::trim)
        .collect();
    assert_eq!(
        printed_numbers,
        vec!["1", "2"],
        "default-path split-borrow must print the distinct values 1 then 2:\n{out}"
    );
    assert!(
        !out.contains("[OWNERSHIP GATE] REJECT"),
        "the source must pass the ownership gate on the default path:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "split-borrow program must exit cleanly:\n{out}"
    );
}
