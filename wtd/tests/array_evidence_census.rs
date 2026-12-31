use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const ARRAY_WRITES: &str = r#"هيكل نقطة { قيمة: عدد }
دالة رئيسية() -> عدد {
    متغير عناصر = [1, 2]
    عناصر[0] = 3
    مصفوفة_عين(عناصر, 1, 4)
    مصفوفة_كبر(عناصر, 4)
    مصفوفة_أدرج(عناصر, 1, 6)
    مصفوفة_أزل(عناصر, 1)
    مصفوفة_عكس(عناصر)
    مصفوفة_دور(عناصر)
    مصفوفة_رتب(عناصر, 0)
    متغير نقاط = [نقطة { قيمة: 0 }]
    نقاط[0].قيمة = 5
    أرجع 0
}
"#;

fn compile(work: &Path, with_census: bool, arena: bool) -> Output {
    let source = work.join("array_evidence.sha");
    fs::write(&source, ARRAY_WRITES).expect("write census fixture");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source)
        .args(["--stop-after", "mir", "--dump-gate-report"]);
    if with_census {
        command.arg("--dump-array-evidence-census");
    }
    if arena {
        command.arg("--arena");
    }
    command
        .current_dir(work)
        .env("TEMP", work)
        .env("TMP", work)
        .env("TMPDIR", work)
        .output()
        .expect("run Shahin census fixture")
}

fn output_text(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn gate_verdict(output: &Output) -> String {
    output_text(output)
        .lines()
        .find(|line| line.starts_with("[GATE-REPORT]"))
        .expect("gate report is present")
        .trim()
        .to_owned()
}

#[test]
fn census_is_opt_in_non_authoritative_and_matches_supported_array_mutations() {
    for (name, arena) in [("legacy", false), ("arena", true)] {
        let baseline = tempfile::tempdir().expect("baseline workspace");
        let measured = tempfile::tempdir().expect("census workspace");
        let baseline_output = compile(baseline.path(), false, arena);
        let measured_output = compile(measured.path(), true, arena);
        let baseline_text = output_text(&baseline_output);
        let measured_text = output_text(&measured_output);

        assert!(
            baseline_output.status.success(),
            "{name} baseline failed:\n{baseline_text}"
        );
        assert!(
            measured_output.status.success(),
            "{name} census run failed:\n{measured_text}"
        );
        assert_eq!(
            gate_verdict(&baseline_output),
            gate_verdict(&measured_output),
            "enabling the diagnostic census must not alter the gate verdict for {name}"
        );
        assert!(
            measured_text.contains("[ARRAY-EVIDENCE-CENSUS] phase=shipping"),
            "{name} must emit the opt-in census:\n{measured_text}"
        );
        assert!(
            measured_text.contains("kind=direct_set") && measured_text.contains("evidence=matched"),
            "{name} must match the directly-lowered indexed assignment:\n{measured_text}"
        );
        assert!(
            measured_text.contains("kind=box_materialization")
                && measured_text.contains("evidence=unmatched"),
            "{name} must expose set calls not linked to facts:\n{measured_text}"
        );
        for symbol in [
            "shahin_array_insert_at",
            "shahin_array_remove_at",
            "shahin_array_grow",
            "shahin_array_reverse",
            "shahin_array_rotate_left",
            "shahin_array_sort",
        ] {
            assert!(
                measured_text.contains(&format!("symbol={symbol} evidence=matched")),
                "{name} must match {symbol} to its structural fact:\n{measured_text}"
            );
        }
        assert!(
            measured_text.contains("kind=projected_field_store evidence=unlinked"),
            "{name} must expose projected field stores separately:\n{measured_text}"
        );
        // B4 (Option B / #21, PREREGISTRATION_B4 §5 — 5th stale pin, restated
        // WITH disclosure after the empirical gate passed on debug ba9ae886 +
        // release b6a9ec5a): the old `matched_facts=1` froze the Form-1
        // literal-init evidence gap. This fixture has TWO array literals
        // ([1,2] and [نقطة{قيمة:0}]) whose `shahin_array_set` calls now carry
        // Set facts, plus the inspected `عناصر[0]=3` ⇒ matched_facts=4 (was 1).
        // The census PURPOSE is unchanged and NOT weakened: it is still opt-in,
        // verdict-neutral (Accept both routes, elem Satisfied checked=4 gaps=0),
        // and still exposes an unmatched candidate (the boxed element accessor; B19
        // made the explicit setter itself a matched `Set` fact — see
        // PREREGISTRATION_B19_PIN_ADDENDUM, which moved this negative, not
        // deleted it) (`مصفوفة_عين`, the deferred
        // §4.2 sub-shape), plus the five matched array mutations, and the
        // unlinked projected_field_store (Form 2, B1).
        assert!(
            measured_text.contains("matched_facts=11")
                && measured_text.contains("unmatched_calls=1"),
            "{name} must report matched and unmatched counts:\n{measured_text}"
        );
    }
}
