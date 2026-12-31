//! AO-OWNERSHIP-DROP-SCHEDULE-D1 - CLI verdict cells (default/production path).
//!
//! Each cell runs the real binary (`CARGO_BIN_EXE_shahin`) with
//! `--dump-gate-report` and asserts a verdict-level property. Sources are Arabic
//! Script and are embedded as `\u{...}` escapes so this file stays ASCII-only
//! (standing rule).
//!
//! D1 (`INV-HOIST-DROP`) is the *fixed* defect: `loop_optimization` used to hoist
//! the definition of a local whose destructor runs inside the loop, so from the
//! second iteration the loop read and re-destroyed an already-destroyed
//! representation. The gate reported `DBLFREE-R1`/`R3` and rejected the (legal)
//! program. The `d1_*` cells therefore assert `verdict=Accept`; they FAIL on the
//! pre-fix binary, which is what makes them non-vacuous.
//!
//! D2 (`break`/`continue` scope-exit drops, `D2-C`) and D3 (call-result binding,
//! `D3-A`) are both FIXED: their cells assert `Accept` and FAIL on the pre-fix
//! binaries. Both are documented in
//! `docs/compiler/AO-OWNERSHIP-DROP-SCHEDULE-D1-01.md`.

use std::path::Path;
use std::process::Command;
const D1_PLAIN_FOR: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n    }\n}\n";
const D1_WHILE: &str = "\u{62f}\u{627}\u{644}\u{629} foo(\u{646}: \u{639}\u{62f}\u{62f}) {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = 0\n    \u{637}\u{627}\u{644}\u{645}\u{627} (\u{639} < \u{646}) {\n        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{628}\"\n        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n        \u{639} = \u{639} + 1\n    }\n}\n";
const D2_BREAK: &str = "\u{62f}\u{627}\u{644}\u{629} foo(\u{634}: \u{645}\u{646}\u{637}\u{642}\u{64a}) {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{62c}\"\n        \u{627}\u{630}\u{627} (\u{634}) { \u{627}\u{643}\u{633}\u{631} }\n        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n    }\n}\n";
const D3_CALL_BIND: &str = "\u{62f}\u{627}\u{644}\u{629} \u{628}\u{627}\u{631}() -> \u{646}\u{635} {\n    \u{627}\u{631}\u{62c}\u{639} \"\u{62f}\"\n}\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \u{628}\u{627}\u{631}()\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n}\n";
const D4_ARRAY_BINDING: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = [1, 2]\n        \u{627}\u{637}\u{628}\u{639}(\u{645})\n    }\n}\n";
/// Compile `src` through the real binary and return (combined output, exit code).
fn run(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(&path)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

fn assert_accept(label: &str, src: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, _code) = run(dir.path(), &format!("{label}.sha"), src);
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "{label}: a legal loop program must be Accepted:\n{out}"
    );
    assert!(
        !out.contains("[OWNERSHIP GATE] REJECT"),
        "{label}: the driver must not reject:\n{out}"
    );
    out
}

/// D1 cell 1: an ordinary `for` loop whose body declares a string local.
///
/// Pre-fix: `verdict=Reject`, `[DBLFREE-R1] ... re-destroys a representation
/// already destroyed on this path`. Post-fix: `Accept`.
#[test]
fn d1_plain_for_loop_with_owned_local_is_accepted() {
    let out = assert_accept("d1_plain_for", D1_PLAIN_FOR);
    assert!(
        out.contains("drop_violation=0"),
        "the drop obligation must be clean:\n{out}"
    );
    assert!(
        out.contains("dblfree_violation=0"),
        "no exactly-once destruction violation may remain:\n{out}"
    );
}

/// D1 cell 2: the `while` analogue of cell 1.
#[test]
fn d1_while_loop_with_owned_local_is_accepted() {
    let out = assert_accept("d1_while", D1_WHILE);
    assert!(
        out.contains("dblfree_violation=0"),
        "no exactly-once destruction violation may remain:\n{out}"
    );
}

/// D2 cell (OPEN, ignored): a `break` inside a loop body that declares a string.
///
/// D2 was FIXED (`D2-C`): the loop-exit block no longer receives a drop for the
/// body's local (the enclosing sweep is scoped to the block it closes) and
/// `drop_all_active_locals` no longer re-destroys a local whose scope-exit sweep
/// already ran. Closed together with `D2-C1`, without which the break did not even
/// exit the loop. This cell therefore asserts `Accept` and FAILS on the pre-fix
/// binary (`verdict=Reject`, `DBLFREE-R1`/`R3`).
#[test]
fn d2_break_with_owned_local_is_accepted() {
    let out = assert_accept("d2_break", D2_BREAK);
    assert!(
        out.contains("dblfree_violation=0"),
        "no exactly-once destruction violation may remain:\n{out}"
    );
    assert!(
        out.contains("drop_violation=0"),
        "the drop obligation must be clean:\n{out}"
    );
}

/// D3 cell: a call result bound to a local.
///
/// D3 was FIXED (`D3-A`): the binding hands the variable's own place to the call
/// lowering as its destination, so the call writes the result straight into the
/// variable's slot. No temporary is created, the variable is the single owner from
/// the start, and its scope-exit drop is a genuine destruction -- so no
/// `OGA-DROP-MISSING-DROP`. `drop_elaboration` also had to learn that a call
/// destination is a definition of its place, otherwise the drop was pruned as dead
/// (`Uninit`) and the value leaked.
///
/// Pre-fix: `verdict=Reject` + `OGA-DROP-MISSING-DROP` for the return-value temp.
#[test]
fn d3_call_result_binding_is_accepted() {
    let out = assert_accept("d3_call_bind", D3_CALL_BIND);
    assert!(
        out.contains("drop_violation=0"),
        "the drop obligation must be clean:\n{out}"
    );
    assert!(
        !out.contains("OGA-DROP-MISSING-DROP"),
        "no missing destruction may remain:\n{out}"
    );
}

/// D4/F6 cell: an array literal bound to a local inside a loop is ACCEPTED and owns
/// exactly one destruction.
///
/// Three defects met here and are all fixed:
///  * `constant_propagation` / `simplification` recorded a projected store
///    (`temp.field[1] = 2`) as the WHOLE local's constant, so `whole = Copy(temp)`
///    folded to that field's value (a miscompile) and orphaned the aggregate;
///  * `infer_type_from_expression` had no `ArrayLiteral` arm and reported a **Number**
///    for `[1, 2]`;
///  * `lower_index_expression` copied the array operand into a fresh Array-typed local
///    before `shahin_array_get`. For an owning type that temporary is a SECOND OWNER:
///    the drop schedule inserts one destructor per drop-owning local, so `م[0]` freed
///    the handle twice (STATUS_HEAP_CORRUPTION 0xc0000374) while the gate, which only
///    checks each LOCAL once, reported Accept. The operand is now passed directly.
#[test]
fn d4_array_literal_binding_is_accepted() {
    let out = assert_accept("d4_array_binding", D4_ARRAY_BINDING);
    assert!(
        out.contains("drop_violation=0"),
        "the drop obligation must be clean:\n{out}"
    );
    assert!(
        !out.contains("OGA-DROP-MISSING-DROP"),
        "no missing destruction may remain:\n{out}"
    );
}
