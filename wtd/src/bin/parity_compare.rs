//! SH-UNIFICATION-01 — المرحلة 0b / الشريحة 3: مقارن تكافؤ Observable أمين.
//!
//! Faithful observable-parity comparator (measurement tooling only).
//!
//! Reads TWO `Observable` JSON contracts captured by the SHIPPING emitter
//! (`shahin --dump-observable <path>`, one per route: default/legacy and
//! `--arena`) and compares them with the PRODUCTION comparator
//! `shahin::parity_observable::compare_observable`. It decides nothing about
//! compilation and changes no verdict — it is a pure read-only measurement
//! sibling to `--compare` (which measures the semantic verdict axis, runs the
//! arena `OwnershipPass`, and prints `ownership: RUN`).
//!
//! Why a separate bin (additive, lowest risk): the faithful instrument is the
//! shipping emitter itself (pre-reg Addendum A, H1′), proven faithful and inert
//! in Slice 2 (T1′/T2′/T3′ + T9/T9add all green). This bin reuses the verified
//! production comparator rather than re-implementing comparison in a script
//! (which would risk instrument artifacts). It touches neither `main.rs` nor
//! the frozen `--compare`/G2 harness.
//!
//! Usage: `parity_compare <legacy.json> <arena.json>`
//! Exit:  0 = full-contract MATCH
//!        1 = divergence (CONTRACT-DIFF, or VERDICT-SPLIT when gate verdicts differ)
//!        2 = NOT-OBSERVED (one/both sides absent: pre-gate failure or parse error)
//!
//! C1 (pre-reg §2.3): a route that fails before the gate writes no JSON. That is
//! recorded as NOT-OBSERVED with the per-side reason, NEVER as agreement and
//! never blind-skipped.

use shahin::parity_observable::{compare_observable, Observable};
use std::io::Read;

fn load(path: &str) -> Result<Observable, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("open {path}: {e}"))?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|e| format!("read {path}: {e}"))?;
    serde_json::from_str::<Observable>(&text).map_err(|e| format!("parse {path}: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: parity_compare <legacy.json> <arena.json>");
        std::process::exit(2);
    }

    let legacy = load(&args[1]);
    let arena = load(&args[2]);

    match (legacy, arena) {
        (Ok(l), Ok(a)) => {
            let diffs = compare_observable(&l, &a);
            println!(
                "[PARITY-OBS] program={} legacy_verdict={} arena_verdict={} divergences={}",
                l.program,
                l.gate_verdict,
                a.gate_verdict,
                diffs.len()
            );
            if diffs.is_empty() {
                println!("[PARITY-OBS] outcome=MATCH");
                std::process::exit(0);
            }
            for d in &diffs {
                println!(
                    "[PARITY-OBS] divergence section={} detail={}",
                    d.section, d.detail
                );
            }
            let verdict_split = diffs.iter().any(|d| d.section == "gate-verdict");
            let sections: Vec<&str> = diffs.iter().map(|d| d.section.as_str()).collect();
            println!(
                "[PARITY-OBS] outcome={} verdict_split={} sections={}",
                if verdict_split {
                    "VERDICT-SPLIT"
                } else {
                    "CONTRACT-DIFF"
                },
                verdict_split,
                sections.join(",")
            );
            std::process::exit(1);
        }
        (l, a) => {
            // NOT-OBSERVED: at least one route did not reach the gate (no JSON)
            // or its JSON could not be parsed. Report each side honestly.
            let lmsg = match l {
                Ok(o) => format!("observed:{}", o.gate_verdict),
                Err(e) => format!("absent:{e}"),
            };
            let amsg = match a {
                Ok(o) => format!("observed:{}", o.gate_verdict),
                Err(e) => format!("absent:{e}"),
            };
            println!("[PARITY-OBS] outcome=NOT-OBSERVED legacy={lmsg} arena={amsg}");
            std::process::exit(2);
        }
    }
}
