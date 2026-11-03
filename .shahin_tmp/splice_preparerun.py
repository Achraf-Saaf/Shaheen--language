import io

path = r"A:/wtd/wtd/shahin_ide/src-tauri/src/lib.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")
new_fn = io.open(r"A:/wtd/.shahin_tmp/prepare_run_dir.rs", encoding="utf-8").read().rstrip("\n").split("\n")


def find(pred, start=0, what=""):
    for i in range(start, len(lines)):
        if pred(lines[i]):
            return i
    raise SystemExit("anchor not found: " + what)


i = find(lambda l: l.startswith("fn prepare_run_dir("), 0, "prepare_run_dir")
start = i
while lines[start - 1].lstrip().startswith("///"):
    start -= 1
end = find(lambda l: l == "}", i, "function close")
lines[start:end + 1] = new_fn

# call site: the staged stdlib comes from the compiler directory
i = find(lambda l: "let work_dir = prepare_run_dir(" in l, 0, "call site")
lines[i] = "    let work_dir = prepare_run_dir(&workspace_dir, &file_path, &compiler)?;"

io.open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("prepare_run_dir replaced")
