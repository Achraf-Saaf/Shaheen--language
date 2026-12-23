//! SH-UNIFICATION-01 stage 3 — AO-ARENA-REF-ANNOT-01 + AO-TEMPORARY-BORROW-REGION-01.
//!
//! Two defects on the unified (Arena) route, both found by running a real stdlib
//! module through the repaired instrument (`--dump-after`, task #93):
//!
//! 1. `semantic_arena::resolve_annotation_kind` had no rule for a `&T` annotation,
//!    so a function taking `ع: &عنوان_IP` typed `ع` as `Unknown`. The unknown
//!    propagated into the MIR local table, the field read could not name its
//!    aggregate (`struct_type: ""` in the shipping MIR), and the backend refused
//!    the whole module with `[SH-IR-LAYOUT] cannot resolve the layout of <empty
//!    struct_type>` while the ownership gate had already ruled Accept. The legacy
//!    engine has always resolved `&T` (`semantic::string_to_type`), so this is a
//!    legacy capability the unified core was missing.
//!
//! 2. A reference passed straight as a call argument registered a borrow with no
//!    holder, and `nll_end_for` extends a holder-less borrow to the borrowed
//!    variable's own last use — which is the very access validated next. The next
//!    read or write of that variable was therefore reported as `UseWhileBorrowed`
//!    / `MutateWhileBorrowed` and the program was refused: the refusal was the
//!    bug. A bare-place argument already had the right rule ("the borrow lasts
//!    only for the call"); this gives the reference-typed argument the same one.
//!
//! The negative cell is part of the contract: the conflict inside the call
//! expression itself must still be refused, so the repair is a region fix and not
//! a loosening.
//!
//! The legacy route is pinned by measurement, so every parity claim here is
//! evidence rather than assumption: legacy reads a field through a reference
//! parameter AND forwards it into a nested call (both parity; the `E20001` this
//! file once recorded was the self-host struct table shadowing the witness's
//! `محلل`, refuted 2026-11-05), and — re-measured 2026-11-09 — also applies a
//! store made through a `&متحرك` argument (42, not the stale 41 pin; #98 is
//! refuted by its own witness).
//!
//! Sources live in `tests/*.sha` (same fixture convention as
//! `tests/ownership_gate_e2e_halt.rs`); this file itself stays ASCII-only.

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

/// `struct عنوان_IP` — as it must appear in a MIR field read's aggregate name.
const STRUCT_NAME: &str = "\u{639}\u{646}\u{648}\u{627}\u{646}_IP";
/// `src/stdlib/شبكة.sha` — the module the defect was found on.
const NETWORK_STDLIB: &str = "src/stdlib/\u{634}\u{628}\u{643}\u{629}.sha";

/// Compile (and, unless the run stops at MIR, execute) a fixture with the real
/// binary; `dump` is passed as `--dump-after <path>` when given.
///
/// `workdir` is the child's working directory and must be unique per cell: the
/// link step writes its artifacts (`output.exe` and friends) into the current
/// directory, so two cells running in parallel would otherwise compile and run
/// each other's executable. The fixture path is made absolute for the same
/// reason — a cell that changes the working directory cannot keep referring to
/// `tests/…` relatively.
fn compile(
    fixture: &str,
    workdir: &Path,
    args: &[&str],
    dump: Option<&str>,
) -> (String, Option<i32>) {
    let source = std::env::current_dir()
        .expect("current dir")
        .join(fixture)
        .to_string_lossy()
        .to_string();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in args {
        cmd.arg(a);
    }
    if let Some(path) = dump {
        cmd.arg("--dump-after").arg(path);
    }
    cmd.arg(&source);
    cmd.current_dir(workdir);
    // Keep the toolchain's temporary files off the sandbox-denied ambient TEMP.
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    // The child prints Windows line endings, and it prints its program output
    // through the same stream as the toolchain banners. Normalizing to `\n` keeps
    // the assertions about the printed values exact (`\n42\n` = its own line)
    // instead of depending on the platform separator.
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
    let start = chars.len().saturating_sub(700);
    chars[start..].iter().collect()
}

#[test]
fn arena_reads_fields_through_a_reference_parameter() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_ref_annot_field.sha",
        dir.path(),
        &["--arena"],
        None,
    );
    assert_eq!(
        code,
        Some(0),
        "arena route refused the witness:\n{}",
        tail(&out)
    );
    // b1 = 11, b3 = 33 (through two different functions), b4 = 44 (direct).
    // A guessed or collapsed layout would print 11 three times.
    for expected in ["11", "33", "44"] {
        assert!(
            out.contains(&format!("\n{expected}\n")),
            "the arena run did not print {expected} — a wrong slot is exactly what \
             a guessed layout produces:\n{}",
            tail(&out)
        );
    }
}

#[test]
fn arena_mir_names_the_aggregate_of_every_field_read() {
    let dir = tempdir().expect("tempdir");
    let dump = dir.path().join("witness.mir");
    let dump_path = dump.to_string_lossy().to_string();
    let (out, code) = compile(
        "tests/ao_ref_annot_field.sha",
        dir.path(),
        &["--arena", "--stop-after", "mir"],
        Some(&dump_path),
    );
    assert_eq!(code, Some(0), "no clean MIR stop:\n{}", tail(&out));
    let body = std::fs::read_to_string(&dump).expect("the dump artifact exists");
    assert!(
        !body.contains("struct_type: \"\""),
        "the shipping MIR carries a field read with no aggregate name — the \
         producer defect (AO-ARENA-EMPTY-STRUCT-TYPE) is back:\n{}",
        tail(&body)
    );
    let named = format!("struct_type: \"{STRUCT_NAME}\"");
    assert!(
        body.contains(&named),
        "no field read named its aggregate at all:\n{}",
        tail(&body)
    );
}

#[test]
fn arena_store_through_a_mutable_borrow_argument_is_visible() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_ref_annot_mut_arg.sha",
        dir.path(),
        &["--arena"],
        None,
    );
    assert_eq!(
        code,
        Some(0),
        "the temporary borrow was still treated as living past the call \
         (AO-TEMPORARY-BORROW-REGION-01):\n{}",
        tail(&out)
    );
    assert!(
        out.contains("\n42\n"),
        "the store through a mutable-borrow argument did not reach the caller \
         (41 means it wrote a copy):\n{}",
        tail(&out)
    );
}

/// The repair must not erase a real conflict: the borrow and the read are in the
/// same call expression, so the region fix (which runs only after the argument
/// list was visited) cannot hide it.
#[test]
fn a_conflict_inside_the_call_expression_is_still_refused() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_ref_annot_same_stmt.sha",
        dir.path(),
        &["--arena"],
        None,
    );
    assert_ne!(
        code,
        Some(0),
        "the arena route accepted a mutable borrow used while still live:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("[E-BORROW-CONFLICT]")
            || out.contains("UseWhileBorrowed")
            || out.contains("MutateWhileBorrowed"),
        "refused, but not for the ownership reason under test:\n{}",
        tail(&out)
    );
    // 2026-11-05: the refusal must also name WHERE, in the unified symbolic
    // model (#90/#116) — the same restatement already applied to
    // `arena_nll_borrow_conflict` and `ao_mir_borrow_region`. Measured on this
    // fixture: `[SH-UNI-WALK] verdict=reject` +
    // `[E-BORROW-CONFLICT] تعارض في الاقتراض على المتغير «ج»: … (السطر 14، العمود 28)`.
    assert!(
        out.contains("السطر") && out.contains("العمود"),
        "refused for the ownership reason, but with no real position:\n{}",
        tail(&out)
    );
}

/// The stdlib module the whole defect was found on: the gate rules Accept and the
/// backend must no longer refuse the layout.
#[test]
fn the_network_stdlib_module_lowers_on_the_arena_route() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(NETWORK_STDLIB, dir.path(), &["--arena"], None);
    assert!(
        !out.contains("[SH-IR-LAYOUT]"),
        "the backend still refuses the network stdlib module on the Arena route:\n{}",
        tail(&out)
    );
    assert_eq!(code, Some(0), "the module did not compile:\n{}", tail(&out));
}

/// A reference parameter forwarded into another call must keep working: reading a
/// field is a use of the borrow, and the borrow's region then has to cover the
/// nested call. The legacy route does this too (see the promoted parity cell
/// below); the `محلل` name made it look like a gap, and that was the compiler's
/// own vocabulary shadowing the user's struct.
#[test]
fn arena_forwards_a_reference_parameter_to_a_nested_call() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_ref_annot_forward.sha",
        dir.path(),
        &["--arena"],
        None,
    );
    assert_eq!(
        code,
        Some(0),
        "the arena route refused a forwarded reference parameter:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("\n8\n"),
        "the nested read through the forwarded borrow did not return 7 (8 = 7 + 1):\n{}",
        tail(&out)
    );
}

/// Legacy parity cells. Originally ignored pins: they recorded what the route
/// scheduled for deletion did, so a legacy fix would be noticed rather than
/// silently absorbed.
///
/// Measured 2026-11-05: legacy reads a field through a reference parameter
/// correctly (11/33/44) and forwards it (8). The `E20001` this file used to
/// record for the forwarded case was NOT a forwarding gap — the witness named
/// its struct `محلل`, which the legacy front end hard-codes as a self-host
/// struct (`src/semantic/mod.rs:1408-1510`, `src/ownership.rs:990`), so the
/// user's declaration was shadowed. Filed as `AO-LEGACY-SELFHOST-STRUCT-SHADOW-01`.
///
/// Promoted to default cells 2026-11-09: the legacy route reads a field through
/// a `&struct` parameter exactly like the unified core (11/33/44), and applies
/// a store through a `&متحرك` argument (42). Both re-measured on the merged
/// tree; `AO-LEGACY-REF-STORE-INVISIBLE-01` (#98) is refuted by its own
/// witness — the old "prints 41" pin was stale.
#[test]
fn legacy_reads_fields_through_a_reference_parameter_too() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_ref_annot_field.sha", dir.path(), &[], None);
    assert_eq!(
        code,
        Some(0),
        "legacy now refuses the direct read:\n{}",
        tail(&out)
    );
    for expected in ["11", "33", "44"] {
        assert!(
            out.contains(&format!("\n{expected}\n")),
            "legacy no longer prints {expected} — the direct field read has changed, \
             re-adjudicate the pin:\n{}",
            tail(&out)
        );
    }
}

/// Promoted 2026-11-05 (`AO-LEGACY-REF-FORWARD-01` refuted by measurement). The
/// gate is parity, not a legacy capability gap: both routes forward a `&struct`
/// parameter into a nested call and print 8.
#[test]
fn legacy_forwards_a_reference_parameter_to_a_nested_call_too() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_ref_annot_forward.sha", dir.path(), &[], None);
    assert_eq!(
        code,
        Some(0),
        "the default route refuses a forwarded reference parameter:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("\n8\n"),
        "the nested read through the forwarded borrow did not return 8:\n{}",
        tail(&out)
    );
}

#[test]
fn legacy_store_through_a_mutable_borrow_argument_is_visible() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_ref_annot_mut_arg.sha", dir.path(), &[], None);
    assert_eq!(
        code,
        Some(0),
        "the default route refused the store:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("\n42\n"),
        "the default route no longer applies the store through a mutable-borrow \
         argument (41 means it wrote a copy). The 2026-11-05 pin asserted the \
         opposite; it was stale. If this fails again, file a new defect rather \
         than restoring the old pin:\n{}",
        tail(&out)
    );
}
