import io

path = r"A:/wtd/wtd/shahin_ide/src-tauri/src/lib.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")
scratch = r"A:/wtd/.shahin_tmp"


def load(name):
    return io.open(f"{scratch}/{name}", encoding="utf-8").read().rstrip("\n").split("\n")


def find(pred, start=0, what=""):
    for i in range(start, len(lines)):
        if pred(lines[i]):
            return i
    raise SystemExit("anchor not found: " + what)


# 1. helper, next to the other log-reading helpers
i = find(lambda l: l.startswith("fn append_section"), 0, "append_section")
lines[i:i] = load("mojibake_fn.rs") + [""]

# 2. use it in the run report, right after the "no output" guard
i = find(lambda l: l.strip().startswith("compiler_output.push_str("), 0, "empty-log push")
assert lines[i + 1].strip() == "}", repr(lines[i + 1])
lines[i + 2:i + 2] = load("mojibake_warn.rs") + [""]

# 3. tests
i = find(
    lambda l: l.strip()
    == "use super::{split_program_output, LogSplit, PROGRAM_OUTPUT_DELIMITER};",
    0,
    "test imports",
)
lines[i] = "    use super::{looks_mojibake, split_program_output, LogSplit, PROGRAM_OUTPUT_DELIMITER};"

i = find(lambda l: l.strip() == "fn a_longer_rule_is_not_a_delimiter() {", 0, "longer rule test")
assert lines[i - 1].strip() == "#[test]", repr(lines[i - 1])
new_tests = [
    "    #[test]",
    "    fn mojibake_arabic_is_named_and_real_arabic_is_not() {",
    '        assert!(looks_mojibake(REAL_PROGRAM_LOG), "this captured log came from a mis-encoded build");',
    '        assert!(!looks_mojibake("error: expected an arrow at line 3"));',
    '        assert!(!looks_mojibake("\u0627\u0643\u062a\u0645\u0644 \u0627\u0644\u062a\u062d\u0644\u064a\u0644 \u0628\u0646\u062c\u0627\u062d"));',
    "    }",
    "",
    "    #[test]",
]
lines[i - 1:i] = new_tests

io.open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("lib.rs spliced: helper + warning + tests")
