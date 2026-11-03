import io

path = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
s = io.open(path, encoding="utf-8").read()

old = '''        assert!(
            !report.compiler_output.contains("IDE-LIVE-OK"),'''
assert s.count(old) == 1, s.count(old)
start = s.find(old)
end = s.find(');', start) + 2
assert end - start < 400, end - start

new = '''        // The marker deliberately is NOT asserted absent from the compiler
        // log: this compiler echoes the source and the generated IR into its
        // own log, and the literal is part of the source, so the text appears
        // there legitimately. What must hold is the structural fact — the
        // delimiters that separate the two streams are consumed by the split
        // and never survive into either pane.
        assert!(
            !report
                .compiler_output
                .lines()
                .any(|line| line == PROGRAM_OUTPUT_DELIMITER),
            "سجل المترجم لا يجوز أن يحتفظ بالسطر الفاصل الذي يفصل بين المخرجين"
        );
        assert_eq!(report.program_stdout.trim(), "IDE-LIVE-OK");'''

out = s[:start] + new + s[end:]
io.open(path, "w", encoding="utf-8", newline="").write(out)
print("replaced", end - start, "->", len(new), "chars")
