//! SH-UNI-01 stage 3 — AO-MIR-BORROW-REGION-01.
//!
//! `src/borrow_check.rs::check_arena_borrow_conflicts` computed borrow liveness
//! with an explicit "For simplicity, we don't kill (conservative)" comment: a
//! borrow once created stayed in the live set for the rest of the function's CFG.
//! Any later move or write of the borrowed place was therefore reported as a
//! conflict — including the ordinary case of a reference taken straight as a call
//! argument, then the caller moving its own value:
//!
//! ```text
//! إذا هل_انتهى(&ج) { … }        // Assign(_, borrow(Shared, ج)) … Call
//! متغير ن = ج                   // move of ج  →  "move conflicts with live borrow"
//! ```
//!
//! The ownership walk had already been given the correct region rule
//! (AO-TEMPORARY-BORROW-REGION-01), so the two sites disagreed: the walk accepted
//! the program and the MIR check refused it, and `compiler/lexer_state.sha` — a
//! real self-hosting module — was blocked by a false reject.
//!
//! The repair reuses the machinery the checker already had for `Drop`: a borrow is
//! live at a point iff some local that HOLDS it is live there. When no path
//! carries a holder the answer is `None` and every site turns that into an
//! `UNAVAILABLE` refusal — the fail-closed direction is unchanged, so precision
//! cannot become a silent accept. The point liveness also counts the block's own
//! terminator uses: a holder consumed only by `ف(ر)` / `أرجع ر` is live at every
//! instruction of the block, and without that the new rule would have been
//! unsound (it also closes the same hole in the pre-existing drop path).
//!
//! Cells: the positive control (the false reject is gone, the program runs), the
//! negative control (a holder that IS live still blocks), and the corpus pin
//! (`lexer_state` no longer dies at the borrow stage — it now reaches the terminal
//! authority, where a *different* defect stops it, recorded as measured).

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

/// Compile (and, unless the run stops earlier, execute) a fixture with the real
/// binary. `workdir` is the child's working directory and must be unique per
/// cell: the link step writes `output.exe` into the current directory, so two
/// cells running in parallel would otherwise run each other's executable.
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
    let start = chars.len().saturating_sub(800);
    chars[start..].iter().collect()
}

/// The false reject, as a positive control: a temporary reference argument does
/// not block the caller's next move, and the program executes.
#[test]
fn a_temporary_reference_argument_does_not_block_a_later_move() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_mir_temp_borrow_move.sha",
        dir.path(),
        &["--arena"],
    );
    assert!(
        !out.contains("[ARENA BORROW CONFLICT]"),
        "the MIR borrow check still treats a call-temporary as live forever:\n{}",
        tail(&out)
    );
    assert_eq!(code, Some(0), "the program was refused:\n{}", tail(&out));
    assert!(
        out.contains("\n4\n"),
        "the moved value did not print 4:\n{}",
        tail(&out)
    );
}

/// The negative control, and the soundness half of the contract: the reference is
/// bound to a holder that is used after the conflicting write, so it really is
/// live there and the program must be refused.
///
/// Restated to the canonical diagnostic model (#90 / #116), measured 2026-11-05:
/// the walk refuses with `[E-BORROW-CONFLICT]` at a real position
/// (`السطر n، العمود m`) and prints `verdict=reject`, and the refusal still happens
/// here — i.e. the AO-ARENA-DEREF-USE-LIVENESS-01 repair (#124), which removed the
/// forward-walk's false "borrow ended" arm, did NOT soften this guard. The refusal
/// is now region evidence at the access site, not `UseWhileBorrowed` Debug tokens
/// that the CLI stopped emitting.
#[test]
fn a_live_holder_still_blocks_the_conflicting_write() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_mir_holder_still_live.sha",
        dir.path(),
        &["--arena"],
    );
    assert_ne!(
        code,
        Some(0),
        "a write through a place whose borrow is still held was accepted:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("[E-BORROW-CONFLICT]"),
        "refused, but not with the borrow-conflict tag of the diagnostic model:\n{}",
        tail(&out)
    );
    assert_eq!(
        out.matches("[E-BORROW-CONFLICT]").count(),
        1,
        "one refused write must be reported once, not once per access check:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("السطر") && out.contains("العمود"),
        "the refusal must carry a real position:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("[SH-UNI-WALK] verdict=reject"),
        "the walk must own this rejection and say so:\n{}",
        tail(&out)
    );
}

/// Corpus pin, restated to the measured truth (2026-11-05). The earlier version
/// expected `OGA-DROP-MISSING-DROP` and a non-zero exit; that refusal was the
/// gate's NLL coverage rule miscounting parameters as undeclared storage
/// (`AO-NLL-PARAM-STORAGE-01`), and the pin's own text said to promote it to a
/// pass cell once the refusals disappeared. They did: the arena route now walks
/// (accept, 0 diagnostics), gates (Accept), lowers 5 functions, links and runs
/// with exit 0.
///
/// The entry guard completes the picture: the file declares no parameterless
/// entry, so the synthesized `main` refuses to call `حاله_جديده(المدخل: نص)` and
/// says so (`AO-MAIN-WRAPPER-ARITY-01`). Nothing arbitrary executes.
#[test]
fn lexer_state_is_no_longer_refused_at_the_borrow_stage() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("compiler/lexer_state.sha", dir.path(), &["--arena"]);
    assert!(
        !out.contains("[ARENA BORROW CONFLICT]"),
        "lexer_state is still stopped by the never-killed borrow set:\n{}",
        tail(&out)
    );
    assert!(
        !out.contains("[OWNERSHIP GATE] UNAVAILABLE") && !out.contains("OGA-NLL"),
        "the gate must decide with parameters counted as declared storage \
         (AO-NLL-PARAM-STORAGE-01):\n{}",
        tail(&out)
    );
    assert_eq!(
        code,
        Some(0),
        "the self-host module must compile, link and run (exit {:?}):\n{}",
        code,
        tail(&out)
    );
    assert!(
        out.contains("[ENTRY-SYNTH]"),
        "this library-shaped file has no parameterless entry, so the synthesized \
         main must say it is not calling one instead of calling it with garbage:\n{}",
        tail(&out)
    );
}

/// Adjudication C (measured 2026-11-05, both routes): a shared reference taken
/// straight as a call argument ends at the call, so a later READ of the place is
/// legal. This is the read-side twin of probe A (which moves the place).
#[test]
fn a_shared_argument_then_a_read_is_accepted() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_mir_shared_arg_then_read.sha",
        dir.path(),
        &["--arena"],
    );
    assert!(
        !out.contains("[ARENA BORROW CONFLICT]"),
        "a temporary shared borrow still blocks the caller's next read:\n{}",
        tail(&out)
    );
    assert_eq!(code, Some(0), "the program was refused:\n{}", tail(&out));
    let printed = out.lines().filter(|l| l.trim() == "4").count();
    assert_eq!(
        printed,
        2,
        "the call result (4) and the later read (4) must both print:\n{}",
        tail(&out)
    );
}

/// Adjudication D: the unique borrow is bound to a holder that stays live
/// across a read of the same place, so the read conflicts. The arena refuses
/// here — the region repair narrowed liveness to holders, it did not erase it.
/// The default route used to accept this program (exit 0, prints 4 then 9);
/// since 2026-11-09 it refuses too (`AO-LEGACY-MUT-BORROW-LIVENESS-01`, option
/// A: the semantic path asks `check_access(Read)` at identifier reads).
#[test]
fn a_live_unique_holder_blocks_a_read_of_the_same_place() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_mir_mut_holder_read.sha", dir.path(), &["--arena"]);
    assert_ne!(
        code,
        Some(0),
        "a read of a place under a live unique borrow was accepted:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("[SH-UNI-WALK] verdict=reject") || out.contains("لا يمكن"),
        "refused, but not by the ownership walk:\n{}",
        tail(&out)
    );
}

/// The unification target for adjudications C/D: both routes must reach the
/// same verdict. Promoted from `#[ignore]` on 2026-11-09 when option A landed
/// (`AO-LEGACY-MUT-BORROW-LIVENESS-01` closed): the default route now refuses
/// a field read and a by-value use of a place under a live unique borrow, with
/// the same source anchors the arena reports. G2 (146 programs) measured zero
/// verdict changes, so no corpus program relied on the old acceptance.
#[test]
fn both_routes_refuse_a_use_while_a_unique_borrow_holder_is_live() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile("tests/ao_mir_mut_holder_read.sha", dir.path(), &[]);
    assert_ne!(
        code,
        Some(0),
        "the default route accepted a read under a live unique borrow:\n{}",
        tail(&out)
    );
    assert!(
        out.contains("لا يمكن قراءة المتغير 'ج'"),
        "refused, but not by the read-while-mutably-borrowed rule:\n{}",
        tail(&out)
    );
    let move_fixture = tempdir().expect("tempdir");
    let (out2, code2) = compile(
        "tests/ao_mir_p5_move_while_borrowed.sha",
        move_fixture.path(),
        &[],
    );
    assert_ne!(
        code2,
        Some(0),
        "the default route accepted a by-value use under a live unique borrow:\n{}",
        tail(&out2)
    );
    assert!(
        out2.contains("لا يمكن قراءة المتغير 'ج'"),
        "refused, but not by the read-while-mutably-borrowed rule:\n{}",
        tail(&out2)
    );
}
