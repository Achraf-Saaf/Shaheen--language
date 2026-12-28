#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Source-mutation gate (P0.2): a checker that cannot fail is not a checker.

This is a *deliberate, catalogued* mutation runner for compiler source code:

  * every mutation is one exact `find` -> `replace` pair in one file;
  * `find` must occur exactly `occurrences` times (default 1) or nothing runs;
  * the mutation runs one or more killer test targets (`cargo test ...`);
  * the mutation is KILLED iff a name from `killer_tests` appears as
    `test <name> ... FAILED` in the captured output;
  * the source is restored in a `finally` block and its SHA-256 must equal the
    pre-run value byte-for-byte;
  * exit code 0 only when every selected mutation was killed AND restored.

It is NOT an automatic mutant generator (that is `cargo-mutants`' job). It is the
gate that keeps the hand-frozen controls honest: each entry below must keep dying
when its defect is re-introduced.

Usage:
  python tools/source_mutation_gate.py --list
  python tools/source_mutation_gate.py --verify-only
  python tools/source_mutation_gate.py --run [--only NAME ...] [--dry-run]

Manifest: tools/mutations/slice-2026-12-14.json
Report:   target/mutation_gate/report.json (never inside the tracked tree)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_MANIFEST = REPO_ROOT / "tools" / "mutations" / "slice-2026-12-14.json"
REPORT_DIR = REPO_ROOT / "target" / "mutation_gate"

FAILED_TEST_RE = re.compile(r"^test (.+?) \.\.\. FAILED\s*$", re.MULTILINE)
RESULT_RE = re.compile(
    r"^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed;", re.MULTILINE
)
# Node test-runner TAP output (`--test-reporter=tap`): failures are
# `not ok N - <name>` and totals are `# pass N` / `# fail N`.
NODE_FAILED_TEST_RE = re.compile(r"^not ok \d+ - (.+?)\s*$", re.MULTILINE)
NODE_TOTAL_RE = re.compile(r"^# (pass|fail) (\d+)\s*$", re.MULTILINE)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def normalize_newlines(text: str) -> str:
    return text.replace("\r\n", "\n")


def read_source_text(path: Path) -> str:
    # Decode raw bytes and normalize CRLF -> LF so anchors match regardless of
    # the working tree's line endings.
    return normalize_newlines(path.read_bytes().decode("utf-8"))


def read_manifest(path: Path) -> list[dict]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if data.get("schema") != 1:
        raise SystemExit(f"unsupported manifest schema in {path}")
    return data["mutations"]


def check_occurrences(entry: dict, text: str) -> int:
    expected = int(entry.get("occurrences", 1))
    found = text.count(normalize_newlines(entry["find"]))
    if found != expected:
        raise SystemExit(
            f"[{entry['name']}] `find` occurs {found} time(s), manifest says "
            f"{expected}. Refusing to mutate a stale anchor."
        )
    return found


def parse_failed_tests(output: str) -> set[str]:
    return set(FAILED_TEST_RE.findall(output))


def parse_result_totals(output: str) -> tuple[int, int]:
    passed = failed = 0
    for _, p, f in RESULT_RE.findall(output):
        passed += int(p)
        failed += int(f)
    return passed, failed


def run_entry(entry: dict, *, dry_run: bool) -> dict:
    path = REPO_ROOT / entry["file"]
    original = path.read_bytes()
    before_sha = sha256_bytes(original)
    text = read_source_text(path)
    find = normalize_newlines(entry["find"])
    replace = normalize_newlines(entry["replace"])
    check_occurrences(entry, text)

    record = {
        "name": entry["name"],
        "file": entry["file"],
        "source_sha256_before": before_sha,
        "killer_tests": entry["killer_tests"],
        "note": entry.get("note", ""),
        "killed": False,
        "matched_killers": [],
        "failed_tests": [],
        "passed": None,
        "failed": None,
        "exit_code": None,
        "restored_sha256": None,
        "restore_ok": False,
        "seconds": 0.0,
        "log": None,
    }
    if dry_run:
        record["dry_run"] = True
        record["restore_ok"] = True
        print(f"  [dry-run] {entry['name']}: {entry['file']} anchor OK")
        return record

    mutated = text.replace(find, replace, -1)
    if mutated == text:
        raise SystemExit(f"[{entry['name']}] replacement changed nothing")
    path.write_bytes(mutated.encode("utf-8"))

    # `runner` defaults to cargo; "node" entries carry a `node` argv array
    # and an optional repo-relative `cwd` (P4/S4 frontend mutations).
    runner = entry.get("runner", "cargo")
    if runner == "node":
        cmd = ["node", "--test-reporter=tap", *entry.get("node", [])]
        run_cwd = REPO_ROOT / entry.get("cwd", "shahin_ide")
    elif runner == "cargo":
        cmd = ["cargo", *entry.get("cargo", ["test", "--offline", "-j", "2"])]
        run_cwd = REPO_ROOT
    else:
        raise SystemExit(f"[{entry['name']}] unknown runner: {runner}")
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    log_path = REPORT_DIR / f"{entry['name']}.log"
    started = time.time()
    try:
        proc = subprocess.run(
            cmd,
            cwd=run_cwd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        output = (proc.stdout or "") + "\n" + (proc.stderr or "")
        log_path.write_text(output, encoding="utf-8")
        record["exit_code"] = proc.returncode
        record["log"] = str(log_path.relative_to(REPO_ROOT))
        if runner == "node":
            totals = {k: int(v) for k, v in NODE_TOTAL_RE.findall(output)}
            passed, failed = totals.get("pass", 0), totals.get("fail", 0)
            record["passed"], record["failed"] = passed, failed
            failed_tests = set(NODE_FAILED_TEST_RE.findall(output))
        else:
            passed, failed = parse_result_totals(output)
            record["passed"], record["failed"] = passed, failed
            failed_tests = parse_failed_tests(output)
        record["failed_tests"] = sorted(failed_tests)
        matched = [
            t
            for t in entry["killer_tests"]
            if any(ft == t or ft.endswith("::" + t) for ft in failed_tests)
        ]
        record["matched_killers"] = matched
        record["killed"] = bool(matched) and failed >= 1
    finally:
        path.write_bytes(original)
        after_sha = sha256_bytes(path.read_bytes())
        record["restored_sha256"] = after_sha
        record["restore_ok"] = after_sha == before_sha
        record["seconds"] = round(time.time() - started, 1)

    if not record["restore_ok"]:
        raise SystemExit(
            f"[{entry['name']}] RESTORE FAILED: {after_sha} != {before_sha}. "
            f"Restore {entry['file']} by hand before doing anything else."
        )
    return record


def print_record(record: dict) -> None:
    if record.get("dry_run"):
        print(f"  {'DRY-RUN':<8} {record['name']:<34} anchor OK")
        return
    status = "KILLED" if record["killed"] else "SURVIVED"
    print(
        f"  {status:<8} {record['name']:<34} "
        f"failed={record['failed']} killers={record['matched_killers']} "
        f"restore={'ok' if record['restore_ok'] else 'FAILED'} "
        f"({record['seconds']}s)"
    )
    if not record["killed"] and record["failed_tests"]:
        print(f"           failed tests: {', '.join(record['failed_tests'][:6])}")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", default=str(DEFAULT_MANIFEST))
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--run", action="store_true")
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--only", action="append", default=[])
    parser.add_argument("--json-out", default=str(REPORT_DIR / "report.json"))
    args = parser.parse_args(argv)

    manifest = Path(args.manifest)
    if not manifest.is_absolute():
        manifest = (REPO_ROOT / manifest).resolve()
    mutations = read_manifest(manifest)

    if args.only:
        wanted = set(args.only)
        mutations = [m for m in mutations if m["name"] in wanted]
        missing = wanted - {m["name"] for m in mutations}
        if missing:
            raise SystemExit(f"unknown mutation name(s): {sorted(missing)}")

    if args.list:
        for m in mutations:
            print(f"{m['name']:<34} {m['file']:<24} killers={m['killer_tests']}")
        return 0

    if args.verify_only:
        ok = True
        for m in mutations:
            path = REPO_ROOT / m["file"]
            text = read_source_text(path)
            found = text.count(normalize_newlines(m["find"]))
            expected = int(m.get("occurrences", 1))
            marker = "OK" if found == expected else "STALE"
            if found != expected:
                ok = False
            print(
                f"  {marker:<5} {m['name']:<34} anchor={found}/{expected} "
                f"{m['file']}"
            )
        return 0 if ok else 1

    if not args.run:
        parser.error("choose --list, --verify-only or --run")

    print(f"manifest: {manifest}")
    print(f"mutations: {len(mutations)}")
    records = []
    for m in mutations:
        print(f"\n>>> {m['name']}: {m['file']}")
        records.append(run_entry(m, dry_run=args.dry_run))
        print_record(records[-1])

    out = Path(args.json_out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps({"manifest": str(manifest), "records": records}, indent=2),
        encoding="utf-8",
    )

    killed = sum(1 for r in records if r["killed"])
    restored = sum(1 for r in records if r["restore_ok"])
    dry = sum(1 for r in records if r.get("dry_run"))
    print(
        f"\nsummary: killed {killed}/{len(records) - dry}, "
        f"restored {restored}/{len(records)}, dry-run {dry}, report={out}"
    )
    if dry:
        return 0
    return 0 if killed == len(records) and restored == len(records) else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    raise SystemExit(main(sys.argv[1:]))
