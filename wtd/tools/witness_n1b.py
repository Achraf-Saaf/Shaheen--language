#!/usr/bin/env python3
# -*- coding: ascii -*-
"""Phase 0b non-influence harness (N1b / N6) for the in-gate witness shadow.

For every fixture the compiler is run three times, in isolated working
directories, with the same arguments:

  A  shadow disabled            (no SHAHIN_WITNESS_DIR)
  B  shadow enabled             (SHAHIN_WITNESS_DIR set)
  C  shadow enabled + panic     (SHAHIN_WITNESS_DIR set,
                                 SHAHIN_WITNESS_FAULT=panic)

Then:

  N1b  A vs B: stdout, stderr, exit code and every file written to the
       working directory must be identical.  The shadow must be invisible.
  N6   A vs C: same, with the shadow forced to panic.  The `catch_unwind`
       boundary must absorb it and produce byte-identical output.

The shadow's own files live outside the working directory, so they are not
part of the compared output; they are summarised separately (manifests,
claims, local check results, disagreements, failure markers).

Exit code: 0 always (measurement tool).
"""

import argparse
import concurrent.futures as cf
import hashlib
import io
import json
import os
import shutil
import subprocess
import sys

ROOT = r"A:\wtd\wtd"
TOOL_ID = "witness_n1b@0.1.0"
SKIP = ("\\target\\", "\\tmp\\", "\\.temp\\", "\\.git\\", "w64devkit",
        "clang+llvm", "\\tmp_gcc\\")
EXTS = (".sha", ".wtd")


def corpus(extras=None):
    out = []
    for root, dirs, fs in os.walk(ROOT):
        for f in fs:
            if not f.endswith(EXTS):
                continue
            p = os.path.join(root, f)
            low = p.lower()
            if any(s in low for s in SKIP):
                continue
            out.append(p)
    if extras and os.path.isdir(extras):
        for f in os.listdir(extras):
            if f.endswith(EXTS):
                out.append(os.path.join(extras, f))
    return sorted(out)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def snapshot(dirpath):
    """path -> sha256 for every regular file under dirpath."""
    out = {}
    for root, dirs, fs in os.walk(dirpath):
        for f in fs:
            p = os.path.join(root, f)
            rel = os.path.relpath(p, dirpath).replace("\\", "/")
            try:
                out[rel] = sha256_file(p)
            except OSError:
                out[rel] = "UNREADABLE"
    return out


def sorted_line_hash(path):
    try:
        data = io.open(path, "rb").read()
    except OSError:
        return None
    lines = sorted(data.split(b"\n"))
    return hashlib.sha256(b"\n".join(lines)).hexdigest()


def run_once(exe, fixture, cwd, wit_dir, fault):
    env = dict(os.environ)
    if wit_dir is None:
        env.pop("SHAHIN_WITNESS_DIR", None)
    else:
        env["SHAHIN_WITNESS_DIR"] = wit_dir
    if fault:
        env["SHAHIN_WITNESS_FAULT"] = "panic"
    else:
        env.pop("SHAHIN_WITNESS_FAULT", None)
    os.makedirs(cwd, exist_ok=True)
    try:
        proc = subprocess.run(
            [exe, fixture, "--dump-gate-report"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            cwd=cwd,
            env=env,
            timeout=300,
        )
        return {
            "stdout": proc.stdout,
            "stderr": proc.stderr,
            "exit": proc.returncode,
            "timeout": False,
            "files": snapshot(cwd),
        }
    except subprocess.TimeoutExpired:
        return {"stdout": b"", "stderr": b"", "exit": None,
                "timeout": True, "files": snapshot(cwd)}


def verdict_of(stderr_bytes):
    for line in stderr_bytes.decode("utf-8", "replace").splitlines():
        s = line.strip()
        if s.startswith("[GATE-REPORT]"):
            i = s.find("verdict=")
            if i >= 0:
                return s[i + 8:].split()[0]
    return "NONE"


def compare(a, b, extra=""):
    """Return a list of human-readable differences."""
    diffs = []
    if a["timeout"] or b["timeout"]:
        diffs.append("timeout " + extra)
        return diffs
    if a["exit"] != b["exit"]:
        diffs.append("exit %s != %s" % (a["exit"], b["exit"]))
    if a["stdout"] != b["stdout"]:
        diffs.append("stdout differs (%d vs %d bytes)"
                     % (len(a["stdout"]), len(b["stdout"])))
    if a["stderr"] != b["stderr"]:
        la = a["stderr"].decode("utf-8", "replace").splitlines()
        lb = b["stderr"].decode("utf-8", "replace").splitlines()
        first = None
        for i in range(min(len(la), len(lb))):
            if la[i] != lb[i]:
                first = "line %d: %r != %r" % (i + 1, la[i][:160], lb[i][:160])
                break
        if first is None:
            first = "length %d != %d" % (len(la), len(lb))
        diffs.append("stderr differs: " + first)
    if set(a["files"]) != set(b["files"]):
        only_a = sorted(set(a["files"]) - set(b["files"]))
        only_b = sorted(set(b["files"]) - set(a["files"]))
        diffs.append("file set differs (only A: %s; only B: %s)"
                     % (only_a[:5], only_b[:5]))
    else:
        for name in sorted(a["files"]):
            if a["files"][name] != b["files"][name]:
                diffs.append("file changed: %s" % name)
    return diffs


def fixture_job(job):
    (idx, path, exe, out_root, wid) = job
    rel = os.path.relpath(path, ROOT)
    slug = "%04d" % idx
    base = os.path.join(out_root, "runs", slug)
    wit_b = os.path.join(out_root, "wit", wid, slug)
    wit_c = os.path.join(out_root, "wits", wid, slug)
    # a stale witness dir would make new-index attribution wrong
    shutil.rmtree(wit_b, ignore_errors=True)
    shutil.rmtree(wit_c, ignore_errors=True)

    a = run_once(exe, path, os.path.join(base, "a"), None, False)
    before_b = set(os.listdir(os.path.join(out_root, "wit", wid))) \
        if os.path.isdir(os.path.join(out_root, "wit", wid)) else set()
    b = run_once(exe, path, os.path.join(base, "b"), wit_b, False)
    after_b = set(os.listdir(os.path.join(out_root, "wit", wid))) \
        if os.path.isdir(os.path.join(out_root, "wit", wid)) else set()
    c = run_once(exe, path, os.path.join(base, "c"), wit_c, True)

    row = {
        "file": rel,
        "verdict": verdict_of(b["stderr"]),
        "verdict_a": verdict_of(a["stderr"]),
        "n1b_diffs": compare(a, b),
        "n6_diffs": compare(a, c),
        "b_index_new": sorted(after_b - before_b),
        "c_failures": len(snapshot(os.path.join(wit_c, "failures")))
        if os.path.isdir(os.path.join(wit_c, "failures")) else 0,
    }
    # F-ORDER-1 makes raw IR bytes unstable across separate runs; report the
    # order-insensitive hash as the substantive check.
    for name in sorted(b["files"]):
        if name.endswith(".ll"):
            pa = os.path.join(base, "a", name.replace("/", os.sep))
            pb = os.path.join(base, "b", name.replace("/", os.sep))
            pc = os.path.join(base, "c", name.replace("/", os.sep))
            row["ll_sorted_a"] = sorted_line_hash(pa)
            row["ll_sorted_b"] = sorted_line_hash(pb)
            row["ll_sorted_c"] = sorted_line_hash(pc)
            row["ll_raw_a"] = a["files"].get(name)
            row["ll_raw_b"] = b["files"].get(name)
            row["ll_raw_c"] = c["files"].get(name)
            break
    return row


def collect_manifests(out_root, limit=100000):
    """Read every manifest produced under out_root/wit."""
    rows = []
    base = os.path.join(out_root, "wit")
    if not os.path.isdir(base):
        return rows
    for root, dirs, fs in os.walk(base):
        for f in fs:
            if not f.endswith(".json"):
                continue
            if os.path.basename(root) != "index":
                continue
            p = os.path.join(root, f)
            try:
                m = json.load(io.open(p, encoding="ascii"))
            except Exception:
                rows.append({"path": p, "error": "UNREADABLE"})
                continue
            body = m.get("body", {})
            counts = body.get("counts", {})
            claims = body.get("claims", [])
            rows.append({
                "path": p,
                "compilation_id": m.get("compilation_id"),
                "verdict": body.get("verdict"),
                "counts": counts,
                "claims": len(claims),
                "fails": sum(1 for c in claims if c.get("local_check") != "PASS"),
                "disagreements": len(body.get("disagreements", [])),
                "drop_status": next((o.get("status") for o in body.get("obligations", [])
                                     if o.get("code") == "OGA-DROP"), None),
            })
            if len(rows) >= limit:
                return rows
    return rows


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--extras", default=None)
    ap.add_argument("--limit", type=int, default=0)
    args = ap.parse_args(argv)

    files = corpus(args.extras)
    if args.limit:
        files = files[:args.limit]
    os.makedirs(args.out, exist_ok=True)
    for sub in ("runs", "wit", "wits"):
        os.makedirs(os.path.join(args.out, sub), exist_ok=True)

    jobs = [(i, p, args.exe, args.out, "w%02d" % (i % args.jobs))
            for i, p in enumerate(files)]
    for i in range(args.jobs):
        os.makedirs(os.path.join(args.out, "wit", "w%02d" % i), exist_ok=True)
        os.makedirs(os.path.join(args.out, "wits", "w%02d" % i), exist_ok=True)

    rows = []
    t0 = __import__("time").time()
    with cf.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for n, row in enumerate(ex.map(fixture_job, jobs), 1):
            rows.append(row)
            if n % 25 == 0 or n == len(jobs):
                el = __import__("time").time() - t0
                sys.stderr.write("  %d/%d %.0fs\n" % (n, len(jobs), el))
                sys.stderr.flush()

    manifests = collect_manifests(args.out)
    by_verdict = {}
    for r in manifests:
        key = str(r.get("verdict"))
        by_verdict[key] = by_verdict.get(key, 0) + 1
    claims = sum(r.get("claims", 0) for r in manifests)
    fails = sum(r.get("fails", 0) for r in manifests)
    disagreements = sum(r.get("disagreements", 0) for r in manifests)
    objects = 0
    base = os.path.join(args.out, "wit")
    for root, dirs, fs in os.walk(base):
        if os.path.basename(root) == "objects":
            objects += len(fs)

    summary = {
        "tool": TOOL_ID,
        "exe": args.exe,
        "exe_sha256": sha256_file(args.exe),
        "fixtures_total": len(rows),
        "n1b_pass": sum(1 for r in rows if not r["n1b_diffs"]),
        "n1b_fail": sum(1 for r in rows if r["n1b_diffs"]),
        "n6_pass": sum(1 for r in rows if not r["n6_diffs"]),
        "n6_fail": sum(1 for r in rows if r["n6_diffs"]),
        "rows_with_ll": sum(1 for r in rows if "ll_sorted_b" in r),
        "ll_sorted_equal_ab": sum(1 for r in rows if r.get("ll_sorted_a") is not None
                                  and r.get("ll_sorted_a") == r.get("ll_sorted_b")),
        "ll_sorted_equal_ac": sum(1 for r in rows if r.get("ll_sorted_a") is not None
                                  and r.get("ll_sorted_a") == r.get("ll_sorted_c")),
        "ll_raw_equal_ab": sum(1 for r in rows if r.get("ll_raw_a") is not None
                               and r.get("ll_raw_a") == r.get("ll_raw_b")),
        "witness": {
            "manifests": len(manifests),
            "by_verdict": by_verdict,
            "claims": claims,
            "local_check_failures": fails,
            "disagreements": disagreements,
            "objects": objects,
            "failures_forced": sum(r["c_failures"] for r in rows),
        },
        "violations": [r for r in rows if r["n1b_diffs"] or r["n6_diffs"]],
        "rows": rows,
    }
    with io.open(os.path.join(args.out, "summary.json"), "w",
                 encoding="ascii", newline="\n") as fh:
        fh.write(json.dumps(summary, indent=1, sort_keys=True) + "\n")
    slim = dict(summary)
    slim.pop("rows")
    sys.stdout.write(json.dumps(slim, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
