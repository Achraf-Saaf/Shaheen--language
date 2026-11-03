# -*- coding: utf-8 -*-
"""Pin the JSON contract and make the live broken-run test check the diagnostics.

The Rust serializer is what feeds the front end, so the field names are part of
the interface and belong in a test.
"""
import io

P = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
lines = io.open(P, encoding="utf-8").read().split("\n")

# --- 1. Contract test inside problem_tests, before the last test of the module.
target = "    fn a_successful_log_produces_no_problems() {"
idxs = [i for i, l in enumerate(lines) if l == target]
assert len(idxs) == 1, idxs
i = idxs[0]
assert lines[i - 1] == "    #[test]", repr(lines[i - 1])
contract = '''    /// The front end reads these keys by name. A rename here is a silent break
    /// in the browser, so the shape is pinned rather than trusted to match.
    #[test]
    fn the_json_field_names_the_front_end_reads_are_pinned() {
        let report = extract_problems(LEGACY_E20001);
        let json = serde_json::to_value(&report).expect("the report is serializable");
        let mut top: Vec<&str> = json
            .as_object()
            .expect("an object")
            .keys()
            .map(|k| k.as_str())
            .collect();
        top.sort();
        assert_eq!(top, vec!["internal_noise", "problems", "recognised"]);

        let mut fields: Vec<&str> = json["problems"][0]
            .as_object()
            .expect("a problem object")
            .keys()
            .map(|k| k.as_str())
            .collect();
        fields.sort();
        assert_eq!(
            fields,
            vec![
                "code",
                "column",
                "line",
                "message",
                "occurrences",
                "origin",
                "position_is_fallback",
                "severity"
            ]
        );
        // Nulls stay null instead of becoming a placeholder the UI cannot tell
        // apart from a real value.
        assert_eq!(json["problems"][0]["code"], "E20001");
        assert_eq!(json["problems"][0]["line"], 1);
        assert_eq!(json["problems"][0]["position_is_fallback"], true);
    }

'''
lines[i - 1:i - 1] = contract.split("\n")[:-1] if contract.endswith("\n") else contract.split("\n")

# --- 2. The live broken run must carry a readable diagnostic, not only a log.
probe = "            report.program_stdout.is_empty() || report.program_started,"
idxs = [i for i, l in enumerate(lines) if l == probe]
assert len(idxs) == 1, idxs
j = idxs[0]
# the closing `);` two lines later
assert lines[j + 1].strip().startswith('"'), repr(lines[j + 1])
assert lines[j + 2].strip() == ");", repr(lines[j + 2])
addition = '''
        // A rejected source has to arrive as a problem, not only as a wall of
        // text: the panel is what the user reads first. The arena path prints no
        // code and no position (DEBT-E2E-05), so what is asserted is that the
        // failure is expressed, not what it is expressed as.
        if report.arena {
            assert!(
                report.diagnostics.recognised && !report.diagnostics.problems.is_empty(),
                "مسار arena رفض المصدر دون أن يقرأ المحرر عنه سطرًا: {:?}",
                report.compiler_output
            );
        }'''
lines[j + 3:j + 3] = addition.split("\n")

io.open(P, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("inserted contract at", idxs, "and live assertion after line", j + 3)
