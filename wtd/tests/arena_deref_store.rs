// AO-ARENA-DEREF-STORE-01 (#132) — `*م = س` on the arena route.
//
// Before this slice the arena carrier had no store arm for a dereference
// target: `lower_assignment` matched `Identifier` and `FieldAccess` and handed
// everything else to the generic `AO-ARENA-UNSUPPORTED-ASSIGN` refusal, while
// the legacy route lowered the same statement correctly (measured 2026-11-06,
// `.temp/verify128/matrix132.sh`: arena rc=1 with no artifact, legacy exit 6 for
// `*س = *س + 1`). Filed as #128 as "no store path and no diagnostic"; the
// measurement refuted the second half — it IS a diagnostic, so this is a
// capability gap (#88 / D-8), not a silence. The gap is now closed.
//
// What the walk already knew: `resolve_place_from_node` maps a prefix `*` to
// `Place::Deref` (src/ownership_pass.rs:617-629), the field-store path already
// emits `[Deref, Field(i)]` (src/arena_to_mir.rs:7931), the Gate reads a bare
// `Deref` projection (src/ownership_gate.rs:2545) and the backend lowers it
// (src/mir_to_ir.rs:4626). Only the carrier lacked the row.
//
// Measured paired matrix (arena = shipping `--arena` chain, legacy = default):
//
// | fixture                     | arena                  | legacy   |
// | --------------------------- | ---------------------- | -------- |
// | `*س = *س + 1` (param `&متحرك`) | exit 6               | exit 6   |
// | `*س = 42`                    | exit 42                | exit 42  |
// | `*س = عدّاد { قيمة: 9 }`     | exit 9                 | exit 9   |
// | two stores, explicit `;`     | exit 4                 | exit 4   |
// | `*س = 9` through `&عدد`      | AO-ARENA-REF-STORE-NEEDS-MUTABLE-01, no artifact | exit 9 |
// | `*خ = ح { س: "ث" }` (owned field) | AO-ARENA-DEREF-STORE-NEEDS-DROP-01, no artifact | exit 127 |
//
// The last two rows are the boundaries the repair refuses to cross, and both
// are recorded rather than celebrated: legacy mutating through a SHARED
// reference is #133 (the walk does not refuse it either), and legacy running a
// whole-aggregate store over an owned field to exit 127 is the reason the arena
// closes that shape by symbol instead of serving a program that works by luck.
// Corpus reach of `*place = …` is 0, so none of this can move G2/G3.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The filed #128 shape: read-modify-write through a mutable reference.
const STORE_EXPR_THROUGH_MUTABLE_PARAM: &str = r#"دالة عدّل(س: &متحرك عدد) {
    *س = *س + 1
}

دالة رئيسية() -> عدد {
    متغير ج = 5
    عدّل(&متحرك ج)
    أرجع ج
}
"#;

/// A plain scalar store — the smallest served shape.
const STORE_SCALAR_THROUGH_MUTABLE_PARAM: &str = r#"دالة زِد(س: &متحرك عدد) {
    *س = 42
}

دالة رئيسية() -> عدد {
    متغير ج = 1
    زِد(&متحرك ج)
    أرجع ج
}
"#;

/// A whole-aggregate store whose every field is Copy — served, because nothing
/// has to be released before the overwrite.
const STORE_COPY_AGGREGATE: &str = r#"هيكل عدّاد {
    قيمة: عدد
}

دالة استبدل(س: &متحرك عدّاد) {
    *س = عدّاد { قيمة: 9 }
}

دالة رئيسية() -> عدد {
    متغير ج = عدّاد { قيمة: 5 }
    استبدل(&متحرك ج)
    أرجع ج.قيمة
}
"#;

/// Two consecutive stores with explicit terminators. Pinned as the working
/// shape: the same program without the `;` is swallowed by the layout rule and
/// fails on BOTH routes (filed as #134), so this cell is the witness that the
/// deref store itself sequences fine.
const TWO_STORES_WITH_TERMINATORS: &str = r#"دالة عدّل(س: &متحرك عدد) {
    *س = 3;
    *س = 4;
}

دالة رئيسية() -> عدد {
    متغير ج = 5
    عدّل(&متحرك ج)
    أرجع ج
}
"#;

/// A write through a SHARED reference — refused by symbol, no artifact.
const STORE_THROUGH_SHARED_REF: &str = r#"دالة عدّل(س: &عدد) {
    *س = 9
}

دالة رئيسية() -> عدد {
    متغير ج = 5
    عدّل(&ج)
    أرجع ج
}
"#;

/// A whole store that would overwrite an owned `نص` field without releasing it.
const STORE_OVER_OWNED_FIELD: &str = r#"هيكل ح {
    س: نص
}

دالة استبدل(خ: &متحرك ح) {
    *خ = ح { س: "ث" }
}

دالة رئيسية() -> عدد {
    متغير ج = ح { س: "أ" }
    استبدل(&متحرك ج)
    أرجع 7
}
"#;

const NEEDS_MUTABLE: &str = "AO-ARENA-REF-STORE-NEEDS-MUTABLE-01";
/// CONTRACT-133 (#133, decisions D-6/D-8): the gate, not lowering, is the
/// terminal authority on a store through a reference. The gate route names the
/// refusal with its own obligation code; lowering keeps its fail-closed error
/// only for a run that never reaches the gate.
const GATE_NEEDS_MUTABLE: &str = "OGA-DEREF-STORE-SHARED-REF";
const NEEDS_DROP: &str = "AO-ARENA-DEREF-STORE-NEEDS-DROP-01";
const NEEDS_TYPE: &str = "AO-ARENA-DEREF-STORE-TYPE-UNRESOLVED-01";
const PLACE_UNNAMEABLE: &str = "AO-ARENA-DEREF-STORE-PLACE-UNNAMEABLE-01";

fn compile(dir: &Path, source: &str, name: &str, arena: bool) -> (String, PathBuf) {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report");
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(&path);
    let out = cmd
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    // The driver returns rc=1 whenever the compiled PROGRAM exits non-zero, so
    // the status here says nothing about the repair — behaviour is asserted on
    // the artifact below.
    (
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        dir.join("output.exe"),
    )
}

fn run(artifact: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(artifact.parent().unwrap())
        .output()
        .ok()
        .and_then(|o| o.status.code())
}

/// Compile on one route and return the program's exit code.
fn exit_code(source: &str, name: &str, arena: bool) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().expect("fixture workspace");
    let (report, artifact) = compile(dir.path(), source, name, arena);
    (
        if artifact.exists() {
            run(&artifact)
        } else {
            None
        },
        report,
    )
}

// ── (1) the served shapes, with legacy as the oracle ─────────────────────

#[test]
fn a_read_modify_write_through_a_mutable_reference_is_served_and_matches_legacy() {
    let (arena, report) = exit_code(
        STORE_EXPR_THROUGH_MUTABLE_PARAM,
        "store_expr.sha",
        true,
    );
    assert!(
        !report.contains("AO-ARENA-UNSUPPORTED-ASSIGN"),
        "the carrier had no deref store arm and refused this shape: {report}"
    );
    assert!(
        !report.contains(NEEDS_MUTABLE) && !report.contains(NEEDS_DROP),
        "a `&متحرك` target over a Copy referent is exactly what the repair serves: {report}"
    );
    assert!(
        report.contains("[GATE-REPORT] verdict=Accept"),
        "the store must reach the terminal authority, not bypass it: {report}"
    );
    let (legacy, _) = exit_code(STORE_EXPR_THROUGH_MUTABLE_PARAM, "store_expr.sha", false);
    assert_eq!(arena, Some(6), "arena exit: {report}");
    assert_eq!(legacy, arena, "the two routes must agree on the served store");
}

#[test]
fn a_scalar_store_through_a_mutable_reference_updates_the_owner_on_both_routes() {
    let (arena, report) = exit_code(STORE_SCALAR_THROUGH_MUTABLE_PARAM, "scalar.sha", true);
    let (legacy, _) = exit_code(STORE_SCALAR_THROUGH_MUTABLE_PARAM, "scalar.sha", false);
    assert_eq!(arena, Some(42), "arena exit: {report}");
    assert_eq!(legacy, arena, "the two routes must agree on a scalar store");
}

#[test]
fn a_whole_store_of_a_copy_only_aggregate_is_served() {
    let (arena, report) = exit_code(STORE_COPY_AGGREGATE, "copy_aggregate.sha", true);
    let (legacy, _) = exit_code(STORE_COPY_AGGREGATE, "copy_aggregate.sha", false);
    assert!(
        !report.contains(NEEDS_DROP),
        "an all-Copy aggregate owns nothing to release, so the drop guard must not fire: {report}"
    );
    assert_eq!(arena, Some(9), "arena exit: {report}");
    assert_eq!(legacy, arena);
}

#[test]
fn consecutive_deref_stores_with_explicit_terminators_land_in_order() {
    let (arena, report) = exit_code(TWO_STORES_WITH_TERMINATORS, "two_stores.sha", true);
    let (legacy, _) = exit_code(TWO_STORES_WITH_TERMINATORS, "two_stores.sha", false);
    assert_eq!(arena, Some(4), "the last store wins: {report}");
    assert_eq!(legacy, arena);
}

// ── (2) the boundaries the repair refuses to cross ───────────────────────

#[test]
fn a_write_through_a_shared_reference_fails_closed_with_a_symbol() {
    let dir = tempfile::tempdir().expect("shared-ref workspace");
    let (report, artifact) = compile(dir.path(), STORE_THROUGH_SHARED_REF, "shared.sha", true);
    assert!(
        report.contains(GATE_NEEDS_MUTABLE),
        "the gate must name the refusal through its own obligation (CONTRACT-133): {report}"
    );
    assert!(
        !artifact.exists(),
        "no artifact may survive a refused write through a shared reference"
    );
    assert!(
        !report.contains(NEEDS_MUTABLE),
        "lowering must not issue a second, competing verdict on the gate route: {report}"
    );
}

#[test]
fn a_whole_store_over_an_owned_field_fails_closed_instead_of_running_by_luck() {
    let dir = tempfile::tempdir().expect("owned-field workspace");
    let (report, artifact) = compile(dir.path(), STORE_OVER_OWNED_FIELD, "owned.sha", true);
    assert!(
        report.contains(NEEDS_DROP),
        "overwriting an owner without releasing it must be a named capability gap: {report}"
    );
    assert!(
        !artifact.exists(),
        "legacy runs this program to exit 127; the arena refuses to ship it"
    );
}

#[test]
fn the_refusal_symbols_are_disjoint_from_the_borrow_place_symbol_of_130() {
    // A `&` whose place cannot be named is #130's territory
    // (`AO-ARENA-BORROW-PLACE-UNNAMEABLE-01`); a `*place = …` whose place cannot
    // be named is #132's. Both fail closed, and neither fires on the other's
    // shape — this keeps the two contracts auditable by symbol alone.
    let source = r#"دالة عدّل(س: &متحرك عدد) {
    *س = 9
}
دالة جلب() -> عدد {
    أرجع 5
}
دالة رئيسية() -> عدد {
    عدّل(&جلب())
    أرجع 1
}
"#;
    let dir = tempfile::tempdir().expect("symbol separation workspace");
    let (report, artifact) = compile(dir.path(), source, "separation.sha", true);
    assert!(
        !artifact.exists(),
        "borrowing a call result for a `&متحرك` parameter is refused: {report}"
    );
    for symbol in [
        NEEDS_MUTABLE,
        NEEDS_DROP,
        NEEDS_TYPE,
        PLACE_UNNAMEABLE,
        "AO-ARENA-BORROW-PLACE-UNNAMEABLE-01",
    ] {
        assert!(
            !report.contains(symbol),
            "{symbol} is a lowering-side refusal and must not fire when the type \
             axis rejects the argument first: {report}"
        );
    }
}

// ── (3) the corpus does not hit the new code ─────────────────────────────

#[test]
fn programs_that_use_references_but_never_store_through_a_deref_are_unchanged() {
    let cases = [
        "compiler/lexer_state.sha",
        "compiler/token_array.sha",
        "src/stdlib/خيارات.sha",
    ];
    for case in cases {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(case);
        if !path.exists() {
            continue;
        }
        let dir = tempfile::tempdir().expect("corpus workspace");
        let staged = dir.path().join(path.file_name().unwrap());
        fs::copy(&path, &staged).expect("stage corpus program");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        let out = cmd
            .arg("--dump-gate-report")
            .arg("--arena")
            .arg(&staged)
            .current_dir(dir.path())
            .env("TEMP", dir.path())
            .env("TMP", dir.path())
            .output()
            .expect("spawn shahin");
        let report = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for symbol in [NEEDS_MUTABLE, NEEDS_DROP, NEEDS_TYPE, PLACE_UNNAMEABLE] {
            assert!(
                !report.contains(symbol),
                "{case} writes no `*place = …`, so {symbol} must stay silent: {report}"
            );
        }
    }
}
