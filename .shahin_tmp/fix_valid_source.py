import io

path = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
s = io.open(path, encoding="utf-8").read()

start = s.find("    const VALID_SOURCE")
assert start > 0, "anchor missing"
end = s.find('";', start) + 2
assert 0 < end - start < 500, (end - start)

BS = chr(92)
Q = chr(34)
NL = BS + "n"      # Rust newline escape inside the string
DQ = BS + Q        # Rust quote escape inside the string


def w(*codes):
    """Arabic word from code points, so this script itself holds no Arabic text."""
    return "".join(chr(c) for c in codes)


DALLA = w(0x62f, 0x627, 0x644, 0x629)                       # "function"
RAISY = w(0x627, 0x644, 0x631, 0x626, 0x64a, 0x633, 0x64a)  # "main"
FARIGH = w(0x641, 0x627, 0x631, 0x63a)                      # "void"
TABE3 = w(0x627, 0x637, 0x628, 0x639) + "_" + w(0x646, 0x635)  # "print_text"

good = (
    "    const VALID_SOURCE: &str = " + Q
    + DALLA + " " + RAISY + "() -> " + FARIGH + " {" + NL
    + "    " + TABE3 + "(" + DQ + "IDE-LIVE-OK" + DQ + ")" + NL
    + "}" + NL + Q + ";"
)

out = s[:start] + good + s[end:]
io.open(path, "w", encoding="utf-8", newline="").write(out)

line = [l for l in out.split("\n") if l.lstrip().startswith("const VALID_SOURCE")][0]
print("chars:", len(line), "lines holding the marker:",
      len([l for l in out.split("\n") if "IDE-LIVE-OK" in l]))
print(line.encode("unicode_escape").decode("ascii"))
