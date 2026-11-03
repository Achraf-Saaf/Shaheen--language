import io, sys

path = r"A:/wtd/wtd/shahin_ide/src/App.tsx"
scratch = r"A:/wtd/.shahin_tmp"

lines = io.open(path, encoding="utf-8").read().split("\n")


def load(name):
    return io.open(f"{scratch}/{name}", encoding="utf-8").read().rstrip("\n").split("\n")


def find(pred, start=0, what=""):
    for i in range(start, len(lines)):
        if pred(lines[i]):
            return i
    raise SystemExit(f"anchor not found: {what}")


def insert_before(idx, block):
    lines[idx:idx] = block


def insert_after(idx, block):
    lines[idx + 1:idx + 1] = block


def replace_range(start_idx, end_idx_exclusive, block):
    lines[start_idx:end_idx_exclusive] = block


# 1. shared types and label helpers
i = find(lambda l: l.startswith("type FileNode = {"), 0, "FileNode type")
insert_before(i, load("ide_types.tsx") + [""])

# 2. new state
i = find(lambda l: l.startswith("  const [cursor, setCursor]"), 0, "cursor state")
insert_after(i, load("ide_state.tsx"))

# 3. pane text derived values
i = find(lambda l: l.startswith("  const fileTree = useMemo"), 0, "fileTree memo")
pane_text = [
    "  const programPaneText = (() => {",
    '    if (!report) return "(لم يُشغَّل شيء بعد)";',
    "    if (report.program_stdout.trim() === \"\") {",
    "      return report.stage === \"program\"",
    "        ? \"(لم يطبع البرنامج شيئًا)\"",
    "        : \"(لا مخرجات مفصولة عن سجل المترجم)\";",
    "    }",
    "    return report.program_stdout;",
    "  })();",
    "  const paneText =",
    "    activePane === \"program\" ? programPaneText : report ? report.compiler_output : output;",
]
insert_after(i, pane_text + [""])

# 4. run + build handlers replace the old handleRun
start = find(lambda l: l.startswith("  const handleRun = async () => {"), 0, "handleRun")
end = find(lambda l: l.startswith("  useEffect(() => {"), start, "keyboard effect")
replace_range(start, end, load("ide_run.tsx") + [""])

# 5. keyboard effect must re-bind when the run controls change
i = find(lambda l: l.startswith("  }, [code, currentFile, workspaceDir, isSaving, isRunning]);"), 0, "effect deps")
lines[i] = "  }, [code, currentFile, workspaceDir, isSaving, isRunning, isBuilding, arena, compilerInfo]);"

# 6. ask the backend which compiler is on disk before anything can run
i = find(lambda l: l.strip() == "void loadDefaultWorkspace();", 0, "boot workspace call")
insert_before(i, ["    void refreshCompilerStatus();"])

# 7. arena toggle + explicit compiler build, next to the run button
i = find(lambda l: "onClick={() => void handleRun()}" in l, 0, "run button handler")
btn = find(lambda l: l.rstrip() == "          <button", 0, "run button open tag")
for j in range(i, btn, -1):
    if lines[j].rstrip() == "          <button":
        btn = j
        break
insert_before(btn, load("ide_header.tsx"))

# 8. two-pane log
start = find(lambda l: l.startswith('        <section className="flex h-48'), 0, "output pane")
end = find(lambda l: l.rstrip() == "        </section>", start, "output pane close")
replace_range(start, end + 1, load("ide_pane.tsx"))

io.open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("App.tsx spliced")
