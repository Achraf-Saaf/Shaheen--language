import io

path = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
s = io.open(path, encoding="utf-8").read()


def sub_once(text, old, new):
    assert text.count(old) == 1, (text.count(old), old[:60])
    return text.replace(old, new)


# 1) The two reads of the repository root must compare filesystem identity.
s = sub_once(
    s,
    "        let stray_before = file_mtime_ms(&stray_exe);",
    "        let stray_before = fingerprint(&stray_exe);",
)
s = sub_once(
    s,
    "            file_mtime_ms(&stray_exe),\n            stray_before,",
    "            fingerprint(&stray_exe),\n            stray_before,",
)

# 2) Drop the now-unused import of the clock-derived helper.
s = sub_once(
    s,
    "        compiler_binary, compiler_dir, file_mtime_ms, run_shahin_code, "
    "PROGRAM_OUTPUT_DELIMITER,",
    "        compiler_binary, compiler_dir, run_shahin_code, PROGRAM_OUTPUT_DELIMITER,",
)

# 3) The helper itself, next to the other live-test helpers.
anchor = "    /// A missing compiler is reported as a missing compiler."
helper = (
    "    /// Size plus last-modified time, read straight from the filesystem.\n"
    "    ///\n"
    "    /// `file_mtime_ms` converts through the wall clock (`now - age`), so two\n"
    "    /// reads of an untouched file can differ by a millisecond. Proving that the\n"
    "    /// run wrote nothing into the repository needs an identity, not a re-derived\n"
    "    /// timestamp, or the guard would report a touch that never happened.\n"
    "    fn fingerprint(path: &Path) -> Option<(u64, std::time::SystemTime)> {\n"
    "        let meta = fs::metadata(path).ok()?;\n"
    "        Some((meta.len(), meta.modified().ok()?))\n"
    "    }\n"
    "\n"
)
s = sub_once(s, anchor, helper + anchor)

# 4) "لمس هذا التشغيل ..." — the message the guard prints, rebuilt from code
#    points because Arabic typed into a patch script keeps arriving altered.
old_msg = "".join(chr(c) for c in [
    0x623, 0x644, 0x645, 0x633, 0x20, 0x647, 0x630, 0x627, 0x20,
    0x627, 0x644, 0x62a, 0x634, 0x63a, 0x64a, 0x644,
])
new_msg = old_msg[1:]  # drop the leading hamza: "لمس هذا التشغيل"
s = sub_once(s, old_msg, new_msg)

io.open(path, "w", encoding="utf-8", newline="").write(s)
print("patched all four sites")
