import glob, re, os

paths = []
for pat in ("tests/**/*.sha", "examples/**/*.sha", "src/stdlib/**/*.sha"):
    paths += [p.replace(os.sep, "/") for p in glob.glob(pat, recursive=True)]

rust_text = []
for pat in ("tests/**/*.rs", "src/**/*.rs"):
    for p in glob.glob(pat, recursive=True):
        if "rust-1.94.1" in p:
            continue
        try:
            rust_text.append(open(p, encoding="utf-8", errors="replace").read())
        except Exception:
            pass
blob = "\n".join(rust_text)

names = set(re.findall(r"([A-Za-z0-9_.\-/٠-٩\u0600-\u06FF]+\.sha)", blob))
sha = [p for p in paths if p.endswith(".sha") and "rust-1.94.1" not in p]
print("fixtures:", len(sha))
refd = [p for p in sha if os.path.basename(p) in names or p in names]
print("referenced-by-name:", len(refd), "orphan:", len(sha) - len(refd))

by_dir = {}
for p in sha:
    by_dir.setdefault(os.path.dirname(p), []).append(p)
for d in sorted(by_dir):
    items = by_dir[d]
    leaf = d.split("/")[-1]
    hits = sum(1 for p in items if os.path.basename(p) in names)
    dir_wired = leaf in blob
    print("%4d  %-38s wired_by_name=%-3d dir_token_present=%s"
          % (len(items), d.encode("ascii", "replace").decode(), hits, dir_wired))
