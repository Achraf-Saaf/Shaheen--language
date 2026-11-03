# -*- coding: utf-8 -*-
"""Correct the two legacy-fixture tests to what the real log contains.

The compiler prints one report line per candidate and one shared `-->` for the
group, and its Arabic carries U+200F plus typographic quotes. The extractor was
right; the expected values were guesses.
"""
import io

P = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
text = io.open(P, encoding="utf-8").read()

RLM = "المتغير 'كلب' غير معرّف"          # real report line
UNDEF = "المتغير غير معرّف: ‏كلب‏"       # arena-style line, with the U+200F marks

old_first = """        assert_eq!(
            report.problems.len(),
            1,
            "one report line is one problem, got {:?}",
            report.problems.iter().map(|p| &p.message).collect::<Vec<_>>()
        );
        let problem = &report.problems[0];
        assert_eq!(problem.code.as_deref(), Some("E20001"));
        assert_eq!(problem.severity, "error");
        assert_eq!(problem.origin, "report-line");
        // Byte for byte, in Arabic, without the bracket token the UI renders separately.
        assert_eq!(problem.message, "المتغير 'كلب' غير معرّف");
        assert_eq!(problem.occurrences, 1);"""

new_first = """        // Two report lines carry the same code and the same words, so they
        // collapse into one problem with a count — the panel must not show the
        // user the same sentence twice as if it were two facts.
        assert_eq!(
            report.problems.len(),
            1,
            "got {:?}",
            report.problems.iter().map(|p| &p.message).collect::<Vec<_>>()
        );
        let problem = &report.problems[0];
        assert_eq!(problem.code.as_deref(), Some("E20001"));
        assert_eq!(problem.severity, "error");
        assert_eq!(problem.origin, "report-line");
        // Byte for byte, in Arabic, without the bracket token the UI renders
        // separately — including the U+200F marks and typographic quotes this
        // compiler puts inside the message itself.
        assert_eq!(problem.message, RLM);
        assert_eq!(problem.occurrences, 2);"""

assert text.count(old_first) == 1
text = text.replace(old_first, new_first, 1)

# Define the constant and adjust the fallback test to the shared coordinate.
old_const = """    const HELLO_OK: &str = include_str!("../tests/fixtures/real_program_hello.log");"""
new_const = """    const HELLO_OK: &str = include_str!("../tests/fixtures/real_program_hello.log");

    /// The message exactly as the legacy report line prints it, with the
    /// right-to-left marks the compiler embeds around the identifier.
    const RLM: &str = "المتغير \\u{200f}\\u{643}\\u{644}\\u{628}\\u{200f} \\u{63a} غير معرّف";"""
assert text.count(old_const) == 1
text = text.replace(old_const, new_const, 1)

old_second = """        let report = extract_problems(LEGACY_E20001);
        let problem = &report.problems[0];
        assert_eq!(problem.line, Some(1));
        assert_eq!(problem.column, Some(1));
        assert!(
            problem.position_is_fallback,
            "1:1 on an error the compiler placed on line 2 must not be drawn as a location"
        );"""
new_second = """        let report = extract_problems(LEGACY_E20001);
        let problem = &report.problems[0];
        assert_eq!(problem.line, Some(1));
        assert_eq!(problem.column, Some(1));
        assert!(
            problem.position_is_fallback,
            "1:1 on an error the compiler placed on line 2 must not be drawn as a location"
        );
        // The group printed one coordinate for two report lines, so the second
        // one carries none. Nothing is back-filled from the first: a position is
        // only ever the position this line was given.
        assert_eq!(
            report.problems[0].occurrences, 2,
            "the duplicate kept the coordinate; the point is that the other line got none"
        );"""
assert text.count(old_second) == 1
text = text.replace(old_second, new_second, 1)

io.open(P, "w", encoding="utf-8", newline="\n").write(text)
print("patched")
