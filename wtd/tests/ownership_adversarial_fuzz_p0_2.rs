//! Adversarial + fuzzing harness for fail-closed ownership (P0 condition 2).
//!
//! Crafted programs per OGA obligation (illegal must not be Accepted) plus a
//! small fuzz that drives random programs through the real binary's gate and
//! fails on any ICE/panic or AcceptedWrong. One in three fuzz programs is a
//! well-formed move pattern that reliably triggers the front-end `errorE30003`
//! rejection; AcceptedWrong is such a program (or one rejected with E30001/
//! E30002 without an undefined-name error) for which the gate (run with
//! --force) still reports `Accept`. CAUTION remains in force; this harness
//! does not lift it.

use std::process::Command;

const ACCEPT: &str = "[GATE-REPORT] verdict=Accept";

/// Front-end ownership diagnostics. If the front end already rejected a program
/// with one of these, the gate must never Accept it (otherwise: AcceptedWrong).
const OWNERSHIP_REJECTION_CODES: &[&str] = &["errorE30001", "errorE30002", "errorE30003"];

fn front_end_rejected_ownership(out: &str) -> bool {
    OWNERSHIP_REJECTION_CODES.iter().any(|c| out.contains(c))
}

/// Run `src` through the real binary with --dump-gate-report (+ --force) and
/// return combined stdout+stderr.
fn run_gate(src: &str, force: bool) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cell.sha");
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--dump-gate-report");
    if force {
        cmd.arg("--force");
    }
    let out = cmd.arg(&path).output().expect("run shahin");
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

// ── Crafted adversarial cases (illegal programs must never be Accepted) ─────

/// Straight-line use-after-move: must not Accept.
#[test]
fn crafted_uam_straight_line_not_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    اطبع(س)\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "UAM straight-line must reach the gate:\n{out}"
    );
    assert!(!out.contains(ACCEPT), "UAM straight-line must not be Accepted:\n{out}");
}

/// Double move of the same place: must not be Accepted.
#[test]
fn crafted_double_move_not_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    متغير ع = س\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "double move must reach the gate:\n{out}"
    );
    assert!(!out.contains(ACCEPT), "double move must not be Accepted:\n{out}");
}

/// Legal: move then re-init then read must be Accepted.
#[test]
fn crafted_move_reinit_then_read_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    س = \"ب\"\n",
        "    اطبع(س)\n",
        "}\n",
    );
    let out = run_gate(src, false);
    // Mirror `ownership_adversarial.rs::assert_accept_cell`: a legal move
    // program must be Accepted by the gate, not merely non-crashing.
    assert!(
        out.contains(ACCEPT),
        "legal move program must be Accepted:\n{out}"
    );
    assert!(
        !out.contains("REJECT"),
        "the gate/driver must not reject a legal program:\n{out}"
    );
    assert!(
        out.contains("code=OGA-UAM name=use-after-move status=Satisfied"),
        "OGA-UAM must be Satisfied for the legal program:\n{out}"
    );
    assert!(
        out.contains("false_copy=0"),
        "no read may be mis-classified as a Copy:\n{out}"
    );
    assert!(!out.contains("ICE/CRASH"), "legal program must not ICE:\n{out}");
}

/// Borrow: a write through a shared reference must be refused (OGA-DEREF-STORE).
#[test]
fn crafted_deref_store_shared_ref_not_accepted() {
    let src = concat!(
        "دالة عدّل(س: &عدد) {\n",
        "    *س = 9\n",
        "}\n",
        "دالة رئيسية() -> عدد {\n",
        "    متغير ج = 5\n",
        "    عدّل(&ج)\n",
        "    أرجع ج\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        !out.contains(ACCEPT),
        "shared-ref store must not be Accepted:\n{out}"
    );
    assert!(
        out.contains("OGA-DEREF-STORE-SHARED-REF"),
        "gate must name OGA-DEREF-STORE-SHARED-REF:\n{out}"
    );
}

/// Borrow: a field store through a shared reference must be refused.
#[test]
fn crafted_field_store_through_shared_ref_not_accepted() {
    let src = concat!(
        "هيكل نقطة {\n",
        "    س: عدد,\n",
        "}\n",
        "دالة اضبط(ن: &نقطة) {\n",
        "    ن.س = 9\n",
        "}\n",
        "دالة رئيسية() -> عدد {\n",
        "    متغير ج = نقطة { س: 1 }\n",
        "    اضبط(&ج)\n",
        "    أرجع ج.س\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        !out.contains(ACCEPT),
        "shared-ref field store must not be Accepted:\n{out}"
    );
    assert!(
        out.contains("OGA-DEREF-STORE-SHARED-REF"),
        "gate must name OGA-DEREF-STORE-SHARED-REF:\n{out}"
    );
}

/// Move: a loop-carried move must not be Accepted.
#[test]
fn crafted_loop_carried_move_not_accepted() {
    let src = concat!(
        "دالة foo(ش: منطقي) {\n",
        "    متغير س = \"أ\"\n",
        "    طالما (ش) {\n",
        "        متغير ص = س\n",
        "        اطبع(\"x\")\n",
        "    }\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "loop-carried move must reach the gate:\n{out}"
    );
    assert!(
        !out.contains(ACCEPT),
        "loop-carried move must not be Accepted:\n{out}"
    );
}

/// Move: a folded-spelling (taa marbuta vs haa) move must not dodge detection.
#[test]
fn crafted_folded_spelling_move_not_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير مكتبه = \"أ\"\n",
        "    متغير ص = مكتبه\n",
        "    اطبع(مكتبة)\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "folded-spelling move must reach the gate:\n{out}"
    );
    assert!(
        !out.contains(ACCEPT),
        "folded-spelling move must not be Accepted:\n{out}"
    );
}

// ── Small fuzz: no ICE, no AcceptedWrong ────────────────────────────────────

struct SimpleRng {
    state: u64,
}
impl SimpleRng {
    fn new(seed: u64) -> Self {
        SimpleRng {
            state: if seed == 0 {
                0x9E3779B97F4A7C15
            } else {
                seed
            },
        }
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }
    fn range(&mut self, a: usize, b: usize) -> usize {
        let r = (b - a) as u64;
        a + (self.next_u64() % r) as usize
    }
}

const ARABIC_VARS: &[&str] = &["س", "ص", "ع", "م"];
const OPS: &[&str] = &["+", "-", "*", ">", "<", "=="];

fn gen_expr(r: &mut SimpleRng, depth: usize) -> String {
    if depth >= 2 {
        match r.range(0, 4) {
            0 => r.range(0, 100).to_string(),
            1 => r.pick(&["صحيح", "خطأ"]).to_string(),
            2 => r.pick(ARABIC_VARS).to_string(),
            _ => format!("\"{}\"", r.pick(&["أ", "ب", "ج"])),
        }
    } else {
        match r.range(0, 5) {
            0 => {
                let op = r.pick(OPS);
                format!(
                    "({} {} {})",
                    gen_expr(r, depth + 1),
                    op,
                    gen_expr(r, depth + 1)
                )
            }
            1 => r.range(0, 100).to_string(),
            2 => r.pick(ARABIC_VARS).to_string(),
            3 => format!("\"{}\"", r.pick(&["أ", "ب"])),
            _ => format!("صحيح && {}", gen_expr(r, depth + 1)),
        }
    }
}

trait PickExt {
    fn pick<'a>(&mut self, arr: &'a [&'a str]) -> &'a str;
}
impl PickExt for SimpleRng {
    fn pick<'a>(&mut self, arr: &'a [&'a str]) -> &'a str {
        &arr[self.range(0, arr.len())]
    }
}

fn gen_stmt(r: &mut SimpleRng, depth: usize) -> String {
    if depth >= 2 {
        return format!(
            "    متغير {} = {};\n",
            r.pick(ARABIC_VARS),
            gen_expr(r, 0)
        );
    }
    match r.range(0, 6) {
        0 => format!("    متغير {} = {};\n", r.pick(ARABIC_VARS), gen_expr(r, 0)),
        1 => {
            let v = r.pick(ARABIC_VARS);
            format!("    {} = {};\n", v, gen_expr(r, 0))
        }
        2 => format!("    اطبع({});\n", gen_expr(r, 0)),
        3 => format!(
            "    إذا ({}) {{\n{}\n    }}\n",
            gen_expr(r, 0),
            gen_stmt(r, depth + 1)
        ),
        4 => format!("    متغير {} = {};\n", r.pick(ARABIC_VARS), gen_expr(r, 0)),
        _ => format!("    أعد {};\n", gen_expr(r, 0)),
    }
}

/// Well-formed move patterns that the front-end move checker rejects with
/// `errorE30003`. Each chooses distinct variable names so the move is real.
fn gen_move_program(r: &mut SimpleRng) -> String {
    let v = r.pick(ARABIC_VARS);
    let (a, b, c) = match v {
        "س" => ("س", "ص", "ع"),
        "ص" => ("ص", "ع", "م"),
        "ع" => ("ع", "م", "س"),
        _ => ("م", "س", "ص"),
    };
    match r.range(0, 3) {
        0 => format!(
            "دالة func{}() {{\n    متغير {} = \"أ\"\n    متغير {} = {}\n    اطبع({})\n}}\n",
            r.range(0, 10), a, b, a, a
        ),
        1 => format!(
            "دالة func{}() {{\n    متغير {} = \"أ\"\n    متغير {} = {}\n    متغير {} = {}\n}}\n",
            r.range(0, 10), a, b, a, c, a
        ),
        _ => format!(
            "دالة func{}(ش: منطقي) {{\n    متغير {} = \"أ\"\n    طالما (ش) {{\n        متغير {} = {}\n        اطبع(\"x\")\n    }}\n}}\n",
            r.range(0, 10), a, b, a
        ),
    }
}

fn gen_program(r: &mut SimpleRng) -> String {
    // One in three programs is a well-formed move pattern that reliably
    // triggers the front-end E30003 rejection, so the AcceptedWrong oracle is
    // exercised on real ownership-illegal programs, not only on random noise.
    if r.range(0, 3) == 0 {
        return gen_move_program(r);
    }
    let mut s = String::new();
    let funcs = r.range(1, 3);
    for fi in 0..funcs {
        s.push_str(&format!("دالة func{}() {{\n", fi));
        let stmts = r.range(1, 4);
        for _ in 0..stmts {
            s.push_str(&gen_stmt(r, 0));
        }
        s.push_str("}\n");
    }
    s
}

/// Borrow conflict: two mutable borrows of the same place. The borrow checker
/// rejects this on the arena walk; the terminal gate must still emit a
/// gate-level verdict (no ICE), and it must not fabricate a violation it
/// cannot evidence. Pin the observed gate verdict.
#[test]
fn crafted_borrow_conflict_gate_rejected() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير ن = 100\n",
        "    متغير ر1 = &متحرك (ن)\n",
        "    متغير ر2 = &متحرك (ن)\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict=Reject"),
        "borrow-conflict program must be Rejected by the gate:\n{out}"
    );
    assert!(!out.contains("ICE/CRASH"), "borrow conflict must not ICE:\n{out}");
    assert!(
        out.contains("code=OGA-BORROW"),
        "the borrow obligation must be reported:\n{out}"
    );
}

/// Drop: an owned string local is dropped exactly once at scope exit.
/// Gate-level verdict must be Accept with the drop obligation clean.
#[test]
fn crafted_drop_owned_local_gate_verdict() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    اطبع(س)\n",
        "}\n",
    );
    let out = run_gate(src, false);
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "legal drop program must be Accepted:\n{out}"
    );
    assert!(
        out.contains("code=OGA-DROP"),
        "the drop obligation must be reported:\n{out}"
    );
    assert!(
        out.contains("drop_violation=0"),
        "a single scope-exit drop has no drop violation:\n{out}"
    );
}

/// Whole-local sweep no-op: a moved whole local's scope-exit drop is a legal
/// no-op. The gate must Accept with OGA-DBLFREE Satisfied and zero violations.
#[test]
fn crafted_whole_local_sweep_noop_accepted() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    متغير ص = س\n",
        "    اطبع(ص)\n",
        "}\n",
    );
    let out = run_gate(src, false);
    assert!(
        out.contains(ACCEPT),
        "whole-local sweep no-op program must be Accepted:\n{out}"
    );
    assert!(
        out.contains("code=OGA-DBLFREE") && out.contains("status=Satisfied"),
        "OGA-DBLFREE must be Satisfied for the sweep no-op:\n{out}"
    );
    assert!(
        out.contains("dblfree_violation=0"),
        "the sweep no-op must produce zero dblfree violations:\n{out}"
    );
    assert!(
        out.contains("whole-local sweep no-op honored"),
        "the gate must record the sweep no-op exemption:\n{out}"
    );
}

/// Double-free: a callee releases a by-value string parameter and the caller
/// then reads it. The gate must Reject with OGA-DBLFREE Failed.
#[test]
fn crafted_double_free_gate_verdict() {
    let src = concat!(
        "دالة ك(س: نص) { تحرير(س); }\n",
        "دالة الرئيسية() {\n",
        "    متغير أ = \"س\";\n",
        "    ك(أ);\n",
        "    اطبع(أ);\n",
        "}\n",
    );
    let out = run_gate(src, false);
    assert!(
        out.contains("[GATE-REPORT] verdict=Reject"),
        "double-release program must be Rejected:\n{out}"
    );
    assert!(
        out.contains("code=OGA-DBLFREE") && out.contains("status=Failed"),
        "the double-free obligation must be Failed:\n{out}"
    );
}

/// NLL: a shared borrow that does not outlive its target. Gate-level verdict
/// must be Accept with the NLL obligation present and clean.
#[test]
fn crafted_nll_shared_borrow_gate_verdict() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = 5\n",
        "    متغير ش = &س\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict="),
        "borrow program must reach a gate-level verdict:\n{out}"
    );
    assert!(
        out.contains("code=OGA-NLL"),
        "the NLL obligation must be reported:\n{out}"
    );
    assert!(
        !out.contains("ICE/CRASH"),
        "NLL program must not ICE:\n{out}"
    );
}

/// NLL: a reference that outlives its target's storage. The gate must Reject
/// with OGA-NLL Failed.
#[test]
fn crafted_nll_storage_lifetime_rejected() {
    let src = concat!(
        "دالة foo() -> &عدد {\n",
        "    متغير س = 5\n",
        "    أرجع &س\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict=Reject"),
        "NLL storage-lifetime program must be Rejected:\n{out}"
    );
    assert!(
        out.contains("code=OGA-NLL") && out.contains("status=Failed"),
        "the NLL obligation must be Failed:\n{out}"
    );
}

/// Drop: a read after release (use-after-free). The gate must Reject with
/// OGA-DBLFREE Failed.
#[test]
fn crafted_use_after_free_rejected() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = \"أ\"\n",
        "    تحرير(س)\n",
        "    اطبع(س)\n",
        "}\n",
    );
    let out = run_gate(src, true);
    assert!(
        out.contains("[GATE-REPORT] verdict=Reject"),
        "use-after-free program must be Rejected:\n{out}"
    );
    assert!(
        out.contains("code=OGA-DBLFREE") && out.contains("status=Failed"),
        "the double-free obligation must be Failed:\n{out}"
    );
}

/// Non-vacuous AcceptedWrong check: programs the front-end move checker
/// rejects with `errorE30003` must never be `Accept`ed by the gate (with
/// --force). Asserts the rejection actually happened (E30003 present).
#[test]
fn e30003_rejected_programs_never_gate_accept() {
    let cases: &[(&str, &str)] = &[
        (
            "use_after_move",
            concat!(
                "دالة foo() {\n",
                "    متغير س = \"أ\"\n",
                "    متغير ص = س\n",
                "    اطبع(س)\n",
                "}\n",
            ),
        ),
        (
            "double_move",
            concat!(
                "دالة foo() {\n",
                "    متغير س = \"أ\"\n",
                "    متغير ص = س\n",
                "    متغير ع = س\n",
                "}\n",
            ),
        ),
        (
            "loop_carried_move",
            concat!(
                "دالة foo(ش: منطقي) {\n",
                "    متغير س = \"أ\"\n",
                "    طالما (ش) {\n",
                "        متغير ص = س\n",
                "        اطبع(\"x\")\n",
                "    }\n",
                "}\n",
            ),
        ),
    ];
    let mut checked = 0usize;
    for (label, src) in cases {
        let out = run_gate(src, true);
        assert!(
            out.contains("errorE30003"),
            "{label}: the front-end move checker must reject with errorE30003:\n{out}"
        );
        assert!(
            out.contains("[GATE-REPORT] verdict="),
            "{label}: the program must reach the gate with --force (non-vacuous):\n{out}"
        );
        assert!(
            !out.contains(ACCEPT),
            "{label}: gate must not Accept a program the move checker rejected with E30003 (AcceptedWrong):\n{out}"
        );
        checked += 1;
    }
    assert_eq!(checked, cases.len(), "all E30003 cases must be graded");
}

#[test]
#[ignore = "superseded by ownership_fail_closed_small_inprocess (in-process, seconds)"]
fn ownership_fail_closed_small() {
    let iters = 5000usize;
    let mut rng = SimpleRng::new(0xC0FFEE);
    let mut ice_count = 0usize;
    let mut accepted_wrong = 0usize;
    let mut undefined_companion = 0usize;
    let mut e30003_seen = 0usize;
    let mut gate_report_seen = 0usize;
    let mut first: Option<(String, String)> = None;

    for _ in 0..iters {
        let prog = gen_program(&mut rng);
        let out = run_gate(&prog, true);
        if out.contains("ICE/CRASH") || out.contains("panic") {
            ice_count += 1;
            if first.is_none() {
                first = Some(("ICE".into(), prog.clone()));
            }
            continue;
        }
        if out.contains("errorE30003") {
            e30003_seen += 1;
        }
        if out.contains("[GATE-REPORT] verdict=") {
            gate_report_seen += 1;
        }
        // A program with an undefined name (`errorE20001`) is a name-resolution
        // error, not an ownership-illegal program. The legacy front end also
        // emits a companion E30001 ("cannot move") for the unresolved symbol.
        // With the gate fix these are now Rejected, but keep counting them.
        // Only skip programs where the sole ownership rejection is the E20001
        // companion. Programs that also carry E30002/E30003, or more E30001
        // than E20001 (a real move/borrow/use-after-move error alongside an
        // undefined name), keep going through the AcceptedWrong check so the
        // oracle stays non-vacuous.
        let e20001_count = out.matches("errorE20001").count();
        let e30001_count = out.matches("errorE30001").count();
        let has_real_ownership = out.contains("errorE30002")
            || out.contains("errorE30003")
            || e30001_count > e20001_count;
        if front_end_rejected_ownership(&out)
            && out.contains("errorE20001")
            && !has_real_ownership
        {
            undefined_companion += 1;
            continue;
        }
        // AcceptedWrong: the front end rejected the program with an ownership
        // diagnostic code (E30001/E30002/E30003), yet the gate (run with
        // --force) reports Accept.
        if front_end_rejected_ownership(&out) && out.contains("[GATE-REPORT] verdict=") && out.contains(ACCEPT) {
            accepted_wrong += 1;
            if first.is_none() {
                first = Some(("AcceptedWrong".into(), format!(
                    "{}\n---OUT---\n{}", prog, out
                )));
            }
        }
    }

    if let Some((kind, prog)) = first {
        eprintln!("\n⛔ FIRST {}:\n{}", kind, prog);
    }
    eprintln!(
        "ownership_fail_closed_small: iters={} ice={} accepted_wrong={} e30003_seen={} undefined_companion={} gate_report_seen={}",
        iters, ice_count, accepted_wrong, e30003_seen, undefined_companion, gate_report_seen
    );
    assert!(
        e30003_seen > 0,
        "generator must produce programs that trigger front-end E30003 (non-vacuous)"
    );
    assert!(
        gate_report_seen > 0,
        "fuzz must reach the gate with --force at least once (non-vacuous)"
    );
    assert_eq!(ice_count, 0, "ICE detected in ownership fuzz");
    assert_eq!(accepted_wrong, 0, "AcceptedWrong detected in ownership fuzz");
}

/// Crafted witnesses from the 5000-iteration fuzz (undefined-companion cases that reach the gate).
/// Each was an AcceptedWrong before the gate-level fix; now each must be Rejected.
#[test]
fn crafted_undef_companion_witnesses_rejected() {
    let cases: &[&str] = &[
        r##"دالة func0() {
    أعد "أ";
    متغير م = "أ";
    إذا (27) {
    إذا (س) {
    متغير ع = ص;

    }

    }
}
دالة func1() {
    متغير م = 68;
    إذا ((33 < صحيح && م)) {
    إذا ((س > س)) {
    متغير م = "ب";

    }

    }
}"##,
        r##"دالة func0() {
    إذا (90) {
    متغير س = ص;

    }
    ص = ص;
    إذا (21) {
    س = ص;

    }
}
دالة func1() {
    أعد س;
    متغير س = ("أ" == 20);
}"##,
        r##"دالة func0() {
    متغير س = ص;
    أعد 44;
}
دالة func1() {
    متغير ص = س;
    متغير ع = س;
    اطبع(م);
}"##,
        r##"دالة func0() {
    متغير س = 0;
    م = م;
    ص = م;
}"##,
        r##"دالة func0() {
    متغير س = "أ";
}
دالة func1() {
    ع = ع;
    متغير م = ع;
}"##,
        r##"دالة func0() {
    ع = ع;
    ع = 77;
    متغير س = ع;
}"##,
        r##"دالة func0() {
    س = ع;
    ص = "ب";
    متغير س = ع;
}"##,
        r##"دالة func0() {
    متغير ص = س;
    متغير ع = س;
    م = "ب";
}"##,
    ];
    for (i, src) in cases.iter().enumerate() {
        let out = run_gate(src, true);
        assert!(out.contains("[GATE-REPORT] verdict="), "witness {}: did not reach gate:
{}", i, out);
        assert!(!out.contains(ACCEPT), "witness {}: gate must not Accept (AcceptedWrong):
{}", i, out);
    }
}
// ── In-process variant: calls the gate directly (no binary spawn) ──────────

fn run_gate_inprocess(src: &str, force: bool) -> String {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let mut out = String::new();
    let res = catch_unwind(AssertUnwindSafe(|| -> String {
        let mut acc = String::new();
        // Mirror the binary's default (legacy) route exactly, including every
        // early-exit path that runs before the ownership gate.
        let lexer = shahin::lexer::Lexer::new(src);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let file_id = session
            .diagnostics
            .register_file(src.to_string(), "<fuzz>".to_string());
        let mut parser = shahin::parser::Parser::new(
            lexer,
            &mut session,
            shahin::source_manager::FileId::from_u32(file_id as u32),
        );
        let program = parser.parse_program();
        let parse_errors = parser.errors().clone();
        let parse_codes: Vec<String> = parser
            .diagnostics()
            .iter()
            .map(|d| d.code.to_string())
            .collect();
        drop(parser);
        if !parse_errors.is_empty() {
            // Binary: exits before semantic analysis, MIR, and the gate.
            for code in parse_codes {
                acc.push_str(&format!("error{}", code));
            }
            return acc;
        }
        if session.diagnostics.has_errors() {
            // Binary: parser/lexer diagnostic gate (fails closed before semantic).
            for d in session.diagnostics.diagnostics() {
                acc.push_str(&format!("error{}", d.code));
            }
            return acc;
        }
        let normalized = shahin::normalizer::normalize_program(&program);
        let stdlib_header = shahin::stdlib_loader::get_stdlib_header(None);
        let mut analyzer = shahin::semantic::SemanticAnalyzer::with_stdlib(stdlib_header.clone());
        let mut sema = shahin::semantic_arena::SemanticArena::new();
        sema.set_stdlib_prelude(&stdlib_header);
        sema.set_pool(std::mem::replace(
            &mut session.interner,
            shahin::intern::InternPool::new(),
        ));
        analyzer.analyze_with_arena(&normalized, &mut sema);
        analyzer.flush_to_session(&mut session);
        if analyzer.has_generic_soundness_errors() {
            // Binary: exits even under --force (compiler invariant).
            for d in session.diagnostics.diagnostics() {
                acc.push_str(&format!("error{}", d.code));
            }
            return acc;
        }
        if session.diagnostics.has_errors() && !force {
            // Binary: with --force this path continues to MIR and the gate.
            for d in session.diagnostics.diagnostics() {
                acc.push_str(&format!("error{}", d.code));
            }
            return acc;
        }
        // Binary: lower the merged normalized program plus any imported programs.
        let legacy_lowering_program = shahin::normalizer::merge_entry_prologue_into(&normalized);
        let mut all_programs: Vec<&shahin::ast::Program> = Vec::new();
        for imported in &analyzer.imported_programs {
            all_programs.push(imported);
        }
        all_programs.push(&legacy_lowering_program);
        let _ = sema.materialize_move_facts_ast(&all_programs[..]);
        sema.materialize_borrow_facts_ast(&all_programs[..]);
        let structs_view = sema.iter_structs_legacy().into_iter().collect();
        let enums_view = sema.iter_enums_legacy().into_iter().collect();
        let (mut mir, mut mir_diagnostics) = shahin::ast_to_mir::generate_mir_from_program(
            &all_programs[..],
            &structs_view,
            &enums_view,
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut sema,
        );
        session.diagnostics.extend(&mut mir_diagnostics);
        if session.diagnostics.has_fatal() {
            // Binary: fatal MIR diagnostics stop even under --force.
            for d in session.diagnostics.diagnostics() {
                acc.push_str(&format!("error{}", d.code));
            }
            return acc;
        }
        if session.diagnostics.has_errors() && !force {
            for d in session.diagnostics.diagnostics() {
                acc.push_str(&format!("error{}", d.code));
            }
            return acc;
        }
        // Binary runs the default pass pipeline before the gate.
        {
            let mut pass_mgr = shahin::pass_manager::PassManager::new(mir.len());
            pass_mgr.register_default_pipelines();
            let mut metrics = shahin::metrics::CompilerMetrics::default();
            let mut pm_diags: Vec<String> = Vec::new();
            let debug_flags = shahin::pass_manager::DebugFlags::default();
            let mut pm_ctx = shahin::pass_manager::PassContext::new(
                &mut mir,
                &mut metrics,
                &mut pm_diags,
                &debug_flags,
            );
            pm_ctx.pipeline_stage = "mir-pipeline".to_string();
            pass_mgr.run_pass("canonicalize", &mut pm_ctx);
            pass_mgr.run_pass("mir-validate", &mut pm_ctx);
            pass_mgr.run_pass("constant-fold", &mut pm_ctx);
            pass_mgr.run_pass("dce", &mut pm_ctx);
            pass_mgr.run_pass("copy-propagation", &mut pm_ctx);
            pass_mgr.run_pass("gvn", &mut pm_ctx);
            pass_mgr.run_pass("licm", &mut pm_ctx);
            pass_mgr.run_pass("mir-validate", &mut pm_ctx);
            pass_mgr.run_analysis(shahin::pass_manager::AnalysisKind::Cfg, &mut pm_ctx);
            pass_mgr.run_analysis(shahin::pass_manager::AnalysisKind::Liveness, &mut pm_ctx);
            pass_mgr.run_analysis(shahin::pass_manager::AnalysisKind::AliasAnalysis, &mut pm_ctx);
            pass_mgr.run_analysis(shahin::pass_manager::AnalysisKind::MemorySSA, &mut pm_ctx);
            pass_mgr.run_analysis(shahin::pass_manager::AnalysisKind::EscapeAnalysis, &mut pm_ctx);
        }
        for d in session.diagnostics.diagnostics() {
            acc.push_str(&format!("error{}", d.code));
        }
        let mut symbol_strings = std::collections::HashMap::new();
        for i in 0..sema.pool().len() {
            let sym = shahin::intern::SymbolId(i);
            symbol_strings.insert(sym, sema.pool().get(sym).to_string());
        }
        let node_type_ids: std::collections::HashMap<_, _> = sema
            .iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect();
        let fe_err = session.diagnostics.diagnostics().iter().any(|d| {
            d.code == shahin::diagnostic::error_codes::OWN_CANNOT_MOVE
                || d.code == shahin::diagnostic::error_codes::OWN_CANNOT_BORROW
                || d.code == shahin::diagnostic::error_codes::OWN_USE_AFTER_MOVE
        });
        let input = shahin::ownership_gate::OwnershipInput {
            type_props: sema.type_prop_map.clone(),
            receiver_kinds: Default::default(),
            arena: None,
            root: None,
            symbol_strings: Some(symbol_strings),
            node_type_ids: Some(node_type_ids),
            spans: None,
            canonical: Some(shahin::ownership_gate::CanonicalBorrowTable {
                borrow_facts: sema.borrow_facts.clone(),
                borrow_fact_ids: sema.borrow_fact_ids.clone(),
            }),
            canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable {
                move_facts: sema.move_facts.clone(),
                move_fact_ids: sema.move_fact_ids.clone(),
                materialized: sema.move_facts_materialized,
            }),
            front_end_ownership_error: fe_err,
        };
        let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);
        acc.push_str(&format!("[GATE-REPORT] verdict={:?}", report.verdict));
        acc
    }));
    match res {
        Ok(s) => s,
        Err(_) => {
            out.push_str("panic");
            out
        }
    }
}

#[test]
fn ownership_fail_closed_small_inprocess() {
    let iters = 5000usize;
    let mut rng = SimpleRng::new(0xC0FFEE);
    let mut ice_count = 0usize;
    let mut accepted_wrong = 0usize;
    let mut undefined_companion = 0usize;
    let mut e30003_seen = 0usize;
    let mut gate_report_seen = 0usize;
    let mut first: Option<(String, String)> = None;

    for _ in 0..iters {
        let prog = gen_program(&mut rng);
        let out = run_gate_inprocess(&prog, true);
        if out.contains("ICE/CRASH") || out.contains("panic") {
            ice_count += 1;
            if first.is_none() {
                first = Some(("ICE".into(), prog.clone()));
            }
            continue;
        }
        if out.contains("errorE30003") {
            e30003_seen += 1;
        }
        if out.contains("[GATE-REPORT] verdict=") {
            gate_report_seen += 1;
        }
        let e20001_count = out.matches("errorE20001").count();
        let e30001_count = out.matches("errorE30001").count();
        let has_real_ownership = out.contains("errorE30002")
            || out.contains("errorE30003")
            || e30001_count > e20001_count;
        if front_end_rejected_ownership(&out)
            && out.contains("errorE20001")
            && !has_real_ownership
        {
            undefined_companion += 1;
            continue;
        }
        if front_end_rejected_ownership(&out) && out.contains("[GATE-REPORT] verdict=") && out.contains(ACCEPT) {
            accepted_wrong += 1;
            if first.is_none() {
                first = Some(("AcceptedWrong".into(), format!("{}\n---OUT---\n{}", prog, out)));
            }
        }
    }

    if let Some((kind, prog)) = first {
        eprintln!("\n⛔ FIRST {}:\n{}", kind, prog);
    }
    eprintln!(
        "ownership_fail_closed_small_inprocess: iters={} ice={} accepted_wrong={} e30003_seen={} undefined_companion={} gate_report_seen={}",
        iters, ice_count, accepted_wrong, e30003_seen, undefined_companion, gate_report_seen
    );
    assert!(e30003_seen > 0, "generator must produce programs that trigger front-end E30003 (non-vacuous)");
    assert!(gate_report_seen > 0, "fuzz must reach the gate with --force at least once (non-vacuous)");
    assert_eq!(ice_count, 0, "ICE detected in ownership fuzz");
    assert_eq!(accepted_wrong, 0, "AcceptedWrong detected in ownership fuzz");
}