// AO-EXTERN-RETURN-TYPE-UNKNOWN-01 — a prelude extern's declared return type
// must be the type of its call result, not `Unknown`.
//
// Measured defect (2026-11-05, SH-UNIFICATION-01 stage 3): the arena's type
// engine knew the prelude `خارجي` declarations by name but not by signature, so
// `طول_نص(...)` produced a result local typed `Unknown`. A scalar local whose
// type is unknown cannot be proved dropped, so the ownership gate reported the
// program as Unavailable ("missing drop") — a refusal caused by the compiler not
// reading a type that was written in plain text in its own prelude.
//
// Repair: `stdlib_authority::extern_declarations` is the single reader of the
// prelude declarations (names AND return-type spellings); the arena's
// `apply_stdlib_extern_return_types` fills its type environment from that one
// reader at the tail of `register_builtins`. Both routes therefore see the same
// return type, and the reader has no second copy to drift from.
//
// The cells pin both halves of the boundary:
//  * a supported extern's result IS typed: the program compiles and runs on both
//    routes, runs the true branch, and the gate claims no missing drop;
//  * a declaration this build does not support stays fail-closed (E20024). The
//    gap-fill must not fabricate a type for a name the build cannot lower.
//
// Arabic is embedded as `\u{...}` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

// The compiler writes the executable into the cell directory and spawns the
// toolchain for it, so runtime cells don't share one process at a time.
static EXTERN_TYPING_LOCK: Mutex<()> = Mutex::new(());

/// `طول_نص` is a registered prelude extern returning `عدد`. The branch is taken
/// only when the typed result compares as the number 3 or more.
const TEXT_LENGTH_PROGRAM: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} \u{641}(\u{646}: \u{646}\u{635}) -> \u{645}\u{646}\u{637}\u{642}\u{64a} {\n",
    "    \u{631}\u{62c}\u{639} \u{637}\u{648}\u{644}_\u{646}\u{635}(\u{646}) >= 3\n",
    "}\n",
    "\n",
    "\u{62f}\u{627}\u{644}\u{629} \u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n",
    "    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\u{647}\u{644}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}\"\n",
    "    \u{625}\u{630}\u{627} \u{641}(\u{633}) {\n",
    "        \u{623}\u{637}\u{628}\u{639}_\u{646}\u{635}(\"\u{637}\u{648}\u{64a}\u{644}\")\n",
    "    } \u{63a}\u{64a}\u{631} {\n",
    "        \u{623}\u{637}\u{628}\u{639}_\u{646}\u{635}(\"\u{642}\u{635}\u{64a}\u{631}\")\n",
    "    }\n",
    "}\n",
);

/// `مصفوفة_كبر` IS declared in `src/stdlib/مصفوفة.sha` but is not registered
/// in `builtin_registry` (its operand name `سعة_جديد` also disagrees with the
/// runtime's grow-and-zero behaviour), so the build refuses it. The unsupported
/// boundary must win over any type gap-fill.
///
/// Re-measured 2026-12-11: this cell used `نص_كرر`, which B31 registered, so
/// the old program reached an arity error (`E20004`) instead of the boundary
/// (`E20024`). `مصفوفة_كبر` is still declared-but-unbacked and measured E20024
/// on both routes.
const UNSUPPORTED_EXTERN_PROGRAM: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} \u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n",
    "    \u{645}\u{635}\u{641}\u{648}\u{641}\u{629}_\u{643}\u{628}\u{631}(4)\n",
    "}\n",
);

fn run(dir: &Path, file: &str, src: &str, arena: bool) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg(&path)
        .current_dir(dir)
        .env("TMP", dir)
        .env("TEMP", dir)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .replace("\r\n", "\n");
    (combined, out.status.code())
}

/// The program output the CLI captured and echoed back: the section between the
/// short ASCII rule lines (18 `=`), while the banner rules are 40 `=`. An Arabic
/// marker is not usable because the CLI's progress strings are double-encoded in
/// the shipped source (same family as #90/#99).
fn program_output(out: &str) -> String {
    fn is_rule(line: &str) -> bool {
        let t = line.trim();
        !t.is_empty() && t.chars().all(|c| c == '=') && t.chars().count() < 30
    }
    let lines: Vec<&str> = out.split('\n').collect();
    let rules: Vec<usize> = (0..lines.len()).filter(|i| is_rule(lines[*i])).collect();
    if rules.len() >= 2 {
        return lines[rules[0] + 1..rules[1]].join("\n");
    }
    String::new()
}

#[test]
fn a_prelude_extern_result_is_typed_on_both_routes() {
    let _guard = EXTERN_TYPING_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for arena in [false, true] {
        let tag = if arena { "arena" } else { "default" };
        let dir = tempfile::tempdir().expect("tempdir");
        let (out, code) = run(dir.path(), "extern_type.sha", TEXT_LENGTH_PROGRAM, arena);
        assert_eq!(
            code,
            Some(0),
            "[{tag}] an extern whose return type is declared must not be refused as an \
             unknown-typed local:\n{out}"
        );
        assert!(
            !out.contains("[OWNERSHIP GATE] UNAVAILABLE"),
            "[{tag}] the gate must decide with the declared type, not call it an evidence gap:\n{out}"
        );
        assert!(
            program_output(&out).contains("\u{637}\u{648}\u{64a}\u{644}"),
            "[{tag}] the result must compare as a real number (>= 3) and take the true branch:\n{out}"
        );
    }
}

#[test]
fn a_declared_but_unsupported_extern_stays_fail_closed() {
    let _guard = EXTERN_TYPING_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for arena in [false, true] {
        let tag = if arena { "arena" } else { "default" };
        let dir = tempfile::tempdir().expect("tempdir");
        let (out, code) = run(
            dir.path(),
            "unsupported_extern.sha",
            UNSUPPORTED_EXTERN_PROGRAM,
            arena,
        );
        assert_ne!(
            code,
            Some(0),
            "[{tag}] a declared-but-unregistered extern must not compile:\n{out}"
        );
        assert!(
            out.contains("E20024"),
            "[{tag}] the refusal must name the unsupported boundary, not an unknown type:\n{out}"
        );
    }
}
