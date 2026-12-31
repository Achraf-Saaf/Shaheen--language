//! E1 (decision B1) — the stale-holder shape is rejected by the TERMINAL
//! pipeline on both routes while the forward walk alone accepts it.
//!
//! `docs/compiler/AO-E1-DEAD-HOLDER-RULE-GAP.md` records the gap: the arena
//! walk (`OwnershipPass`) is forward and deliberately carries no
//! "use after reborrow" rule — #124 established that answering that question
//! needs a backward, whole-body liveness pass. Decision B1 is to stop letting
//! the three walk-level cells (`ownership_r3b::r3b_t15`,
//! `ownership_r3b6::{p8,t15}`) pretend the rule exists, and to pin instead the
//! property that actually protects the user: the CLI refuses the program.
//!
//! Measured today on binary `d2cb6c06…` (fixtures below, verbatim):
//!
//! | route  | scalar shape                          | field shape                          |
//! |--------|---------------------------------------|--------------------------------------|
//! | legacy | E30002 conflict at the reborrow,      | E40001 double &mut of the place      |
//! |        | 3:21-3:35 vs 5:22-5:36                | (MIR borrow conflict)                |
//! | arena  | walk verdict=accept, then MIR NLL     | walk verdict=accept, then MIR NLL    |
//! |        | "NLL validation failed"               | "NLL validation failed"              |
//!
//! The argument for completeness: any use of the OLD holder after a second
//! borrow of the same place makes the two borrows overlap, so the place
//! conflict fires — the stale access can never reach codegen unrefused. The
//! arena cell deliberately pins `verdict=accept`: that is the disclosed
//! walk-level gap, and if a future liveness pass closes it this cell must go
//! red and be restated on purpose, never silently.
//!
//! What this does NOT claim: that the walk has the rule (it does not), or that
//! a full NLL region model exists (deferred by #124/§9).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Same fixture as `ownership_r3b6::foo_with_scalar`'s P8 body, wrapped with a
/// return so the CLI has an entry point. Line/column witnesses below depend on
/// this exact text (4-space indent).
const SCALAR_STALE: &str = "دالة رئيسية() -> عدد {\n    متغير س = 5;\n    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب);\n    اطبع(*ب2);\n    أرجع 0;\n}\n";

/// Same shape over a field place, to show the guarantee is about places, not
/// the scalar spelling.
const FIELD_STALE: &str = "دالة رئيسية() -> عدد {\n    هيكل صف { أ: عدد, ب: عدد }\n    متغير كائن = صف { أ: 1, ب: 2 }\n    متغير ب = &متحرك كائن.أ\n    اطبع(*ب)\n    متغير ب2 = &متحرك كائن.أ\n    اطبع(*ب)\n    اطبع(*ب2)\n    أرجع 0\n}\n";

fn run_route(source: &str, name: &str, arena: bool) -> (String, Option<i32>) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("target").join("e1-probes");
    fs::create_dir_all(&dir).expect("create probe dir");
    let path: PathBuf = dir.join(name);
    fs::write(&path, source).expect("write probe source");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg(&path)
        .current_dir(&root)
        .env("TEMP", std::env::temp_dir())
        .env("TMP", std::env::temp_dir())
        .output()
        .expect("run shahin CLI");
    (
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
        out.status.code(),
    )
}

fn assert_arena_refuses_by_mir_nll(out: &str, rc: Option<i32>, which: &str) {
    assert!(
        rc.is_some_and(|c| c != 0),
        "{which}: the arena route must refuse the stale-holder program (rc={rc:?})"
    );
    assert!(
        out.contains("[SH-UNI-WALK] verdict=accept diags=0"),
        "{which}: the forward walk's disclosed acceptance must be visible, got:\n{}",
        excerpt(out)
    );
    assert!(
        out.contains("NLL validation failed on Arena MIR"),
        "{which}: the terminal rejection must come from MIR NLL, got:\n{}",
        excerpt(out)
    );
    assert!(
        out.contains("تعارض استعارة متغيرة"),
        "{which}: the MIR NLL refusal must name the overlapping-mutable-borrow conflict, got:\n{}",
        excerpt(out)
    );
}

fn excerpt(out: &str) -> String {
    out.lines()
        .filter(|l| {
            l.contains("verdict=")
                || l.contains("NLL")
                || l.contains("تعارض")
                || l.contains("E30002")
                || l.contains("E40001")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn scalar_stale_holder_is_rejected_by_the_terminal_pipeline_on_both_routes() {
    let (legacy, rc) = run_route(SCALAR_STALE, "e1_scalar_stale.sha", false);
    assert!(
        rc.is_some_and(|c| c != 0),
        "legacy must refuse the stale-holder program (rc={rc:?})"
    );
    assert!(
        legacy.contains("E30002"),
        "legacy's refusal must be coded E30002, got:\n{}",
        excerpt(&legacy)
    );
    // The conflict is anchored at the two borrow expressions — the second
    // `&متحرك س` conflicts with the first, which is still live because the old
    // holder is read afterwards. Exact spans pin the fixture.
    assert!(
        legacy.contains("تم اقتراضه في 3:21-3:35 ثم في 5:22-5:36"),
        "legacy must anchor the conflict at the reborrow (3:21-3:35 vs 5:22-5:36), got:\n{}",
        excerpt(&legacy)
    );

    let (arena, rc) = run_route(SCALAR_STALE, "e1_scalar_stale.sha", true);
    assert_arena_refuses_by_mir_nll(&arena, rc, "scalar");
}

#[test]
fn field_stale_holder_is_rejected_by_the_terminal_pipeline_on_both_routes() {
    let (legacy, rc) = run_route(FIELD_STALE, "e1_field_stale.sha", false);
    assert!(
        rc.is_some_and(|c| c != 0),
        "legacy must refuse the field stale-holder program (rc={rc:?})"
    );
    assert!(
        legacy.contains("E40001") && legacy.contains("تعارض استعارة متغيرة"),
        "legacy must refuse through the MIR borrow-conflict code E40001, got:\n{}",
        excerpt(&legacy)
    );

    let (arena, rc) = run_route(FIELD_STALE, "e1_field_stale.sha", true);
    assert_arena_refuses_by_mir_nll(&arena, rc, "field");
}

#[test]
fn fixtures_are_the_measured_text() {
    // Line/column witnesses in the legacy assertion depend on this layout.
    let line3 = SCALAR_STALE.lines().nth(2).expect("line 3");
    assert!(
        line3.starts_with("    متغير ب = &متحرك س"),
        "line 3: {line3}"
    );
    let line5 = SCALAR_STALE.lines().nth(4).expect("line 5");
    assert!(
        line5.starts_with("    متغير ب2 = &متحرك س"),
        "line 5: {line5}"
    );
}
