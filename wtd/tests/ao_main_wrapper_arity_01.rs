// AO-MAIN-WRAPPER-ARITY-01 — the synthesized `main` must not call an entry
// function with fewer arguments than its signature.
//
// Measured defect (2026-11-05, SH-UNIFICATION-01 stage 3, backend/runtime):
// `mir_to_ir::add_main_wrapper` resolved an entry through a seven-stage ladder
// and then emitted `call <ret> @target()` — zero arguments — for EVERY stage.
// Stages 1-4 are safe (a declared `دالة رئيسية` is parameterless, and stage 4
// selects a `param_count == 0` function by construction), but stages 5-7 pick
// "any non-internal function", including one with parameters. For
//
//     دالة بداية(ن: نص) -> عدد { اطبع("تم") رجع 0 }
//
// the module contained
//
//     define i64 @w_بداية(i8* %param_0) { ... }
//     define i32 @main() { %result = call i64 @w_بداية() ... }
//
// `llc` does not verify its input, so the pipeline printed "successfully
// assembled", linked, RAN the program, and exited 0 — with `%param_0` holding
// whatever the calling convention left in that register. Both routes did this
// (`--arena` and default), and the self-host file `compiler/lexer_state.sha`
// reached the same shape. Running an arbitrary function on undefined arguments
// is not a compile; it is the compiler reporting success over undefined
// behaviour — "identical output is not proof of correct execution".
//
// Repair: the wrapper reads the resolved function's `param_count`. When it is
// non-zero there is no argument source to pass, so `main` returns 0 WITHOUT the
// call and says why on stderr with the stable `[ENTRY-SYNTH]` marker. The file
// still compiles (library-shaped programs must keep building), nothing
// arbitrary runs, and the reason is audible.
//
// Arabic is embedded as escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

// The compiler writes its executable and intermediate LLVM file into the cell
// directory, so runtime cells must not run concurrently.
static ENTRY_ARITY_LOCK: Mutex<()> = Mutex::new(());

/// No parameterless entry: the only function takes one `نص` parameter.
const NO_PARAMETERLESS_ENTRY: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{62f}\u{627}\u{64a}\u{629}(\u{646}: \u{646}\u{635}) -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{627}\u{637}\u{628}\u{639}(\"\u{62a}\u{645}\")\n",
    "    \u{631}\u{62c}\u{639} 0\n",
    "}\n",
);

/// Positive control: a declared, parameterless entry must still be called.
const DECLARED_ENTRY: &str = concat!(
    "\u{62f}\u{627}\u{644}\u{629} \u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() -> \u{639}\u{62f}\u{62f} {\n",
    "    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(3)\n",
    "    \u{631}\u{62c}\u{639} 0\n",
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

/// The printed IR on stdout is truncated at 5000 characters, so the module is
/// read from the complete `.ll` the backend writes next to the executable
/// (`compile_to_exe` names it `<exe>.ll` in the working directory).
fn module_ir(dir: &Path) -> String {
    let canonical = dir.join("output.exe.ll");
    if let Ok(bytes) = std::fs::read(&canonical) {
        return String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    }
    // Fall back to any `.ll` in the cell so a renamed output cannot make the
    // cell pass by finding nothing.
    for entry in std::fs::read_dir(dir).expect("read cell dir") {
        let path = entry.expect("cell dir entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("ll") {
            let bytes = std::fs::read(&path).expect("read module");
            return String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        }
    }
    panic!("the backend wrote no LLVM module for this cell");
}

/// The body of the synthesized `define i32 @main()` in the printed module.
fn main_wrapper(ir: &str) -> String {
    let start = ir
        .find("; Main wrapper function")
        .expect("the printed module contains the main wrapper");
    let body_start = ir[start..]
        .find("define i32 @main()")
        .map(|i| start + i)
        .expect("wrapper definition");
    let open = ir[body_start..].find('{').expect("wrapper body opens");
    let close = ir[body_start + open..]
        .find('}')
        .expect("wrapper body closes");
    ir[body_start..body_start + open + close + 1].to_string()
}

/// The program output the CLI captured and echoed back.
///
/// The section is bracketed by short ASCII rule lines (18 `=`), while the header
/// and footer banners use 40 `=`. An Arabic banner marker is deliberately NOT
/// used as the anchor: the progress strings in `src/main.rs` are double-encoded
/// in the shipped source (the same defect family as the diagnostic-model
/// findings #90/#99), so a correctly encoded UTF-8 marker does not appear in the
/// child's stdout at all. The rule shape is ASCII and independent of that.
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
    // No section means nothing ran; report the empty string so a positive
    // control fails loudly instead of silently matching the whole transcript.
    String::new()
}

fn assert_no_lying_call(arena: bool) {
    let _guard = ENTRY_ARITY_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = tempfile::tempdir().expect("tempdir");
    let tag = if arena { "arena" } else { "default" };
    let (out, code) = run(dir.path(), "arity_entry.sha", NO_PARAMETERLESS_ENTRY, arena);
    assert_eq!(
        code,
        Some(0),
        "[{tag}] the program must still compile:\n{out}"
    );

    // 1. The reason is audible, on the diagnostic channel, with a stable marker.
    assert!(
        out.contains("[ENTRY-SYNTH]"),
        "[{tag}] refusing to call an entry with parameters must be explained:\n{out}"
    );

    // 2. The wrapper must not contain a call at all — that call was the defect.
    let wrapper = main_wrapper(&module_ir(dir.path()));
    assert!(
        !wrapper.contains("call"),
        "[{tag}] the synthesized main called a parameterful function with zero arguments:\n{wrapper}"
    );
    assert!(
        wrapper.contains("ret i32 0"),
        "[{tag}] a program with no argument source returns success without running anything:\n{wrapper}"
    );

    // 3. Nothing arbitrary ran. Before the repair this printed `تم` from inside
    //    `بداية(ن: نص)`, reached through an undefined argument register.
    let ran = program_output(&out);
    assert!(
        !ran.contains("\u{62a}\u{645}"),
        "[{tag}] the arbitrary entry must not execute:\n{out}"
    );
}

#[test]
fn default_route_does_not_call_a_parameterful_entry_with_no_arguments() {
    assert_no_lying_call(false);
}

#[test]
fn arena_route_does_not_call_a_parameterful_entry_with_no_arguments() {
    assert_no_lying_call(true);
}

/// The guard must not swallow a real program: a declared parameterless entry
/// is still resolved and still runs.
#[test]
fn a_declared_parameterless_entry_is_still_called() {
    let _guard = ENTRY_ARITY_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for arena in [false, true] {
        let tag = if arena { "arena" } else { "default" };
        let dir = tempfile::tempdir().expect("tempdir");
        let (out, code) = run(dir.path(), "entry_ok.sha", DECLARED_ENTRY, arena);
        assert_eq!(code, Some(0), "[{tag}] output:\n{out}");
        assert!(
            !out.contains("[ENTRY-SYNTH]"),
            "[{tag}] a declared entry needs no fallback warning:\n{out}"
        );
        assert!(
            main_wrapper(&module_ir(dir.path())).contains("call"),
            "[{tag}] the declared entry must be called:\n{}",
            main_wrapper(&module_ir(dir.path()))
        );
        assert!(
            program_output(&out).contains('3'),
            "[{tag}] the entry's print must reach the run output:\n{out}"
        );
    }
}
