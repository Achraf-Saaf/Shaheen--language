#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Layer-aware classifier for `cargo test` logs (P0.1: stop conflating layers).

A red run mixes three different things:

  harness-health  the toolchain/OS/LLVM/paging file failed, the language did not;
  pin             a frozen evidence baseline moved (MEASURED/BASELINE/golden);
  language        a behavioural control failed on the language itself.

This tool reads one or more saved cargo logs and reports that split, with the
evidence that produced each label. It never edits anything.

Usage:
  python tools/test_log_layers.py LOG [LOG ...] [--json OUT] [--strict]

Exit code: 0 always, unless --strict (1 when a record is unclassified or a log
produced no `test result:` line at all).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, OrderedDict
from pathlib import Path

HEALTH_SIGNATURES = [
    (re.compile(r"os error 1455", re.I), "paging-file-exhausted"),
    (re.compile(r"paging file is too small", re.I), "paging-file-exhausted"),
    (re.compile(r"the process cannot access the file", re.I), "file-lock"),
    (re.compile(r"access is denied", re.I), "access-denied"),
    (re.compile(r"the system cannot find the (file|path)", re.I), "missing-path"),
    (re.compile(r"cannot find the file specified", re.I), "missing-path"),
    (re.compile(r"no such file or directory", re.I), "missing-path"),
    (re.compile(r"link\s*:\s*fatal error", re.I), "linker"),
    (re.compile(r"lld-link|llc\.exe|clang\.exe", re.I), "toolchain-binary"),
    (re.compile(r"error: linking with", re.I), "linker"),
    (re.compile(r"failed to run custom build command", re.I), "build-script"),
    (re.compile(r"internal compiler error", re.I), "rustc-ice"),
    (re.compile(r"only metadata stub found", re.I), "rustc-metadata"),
    (re.compile(r"invalid metadata files", re.I), "rustc-metadata"),
    (re.compile(r"crate `test` required to be available", re.I), "rustc-sysroot"),
    (re.compile(r"could not execute process", re.I), "missing-binary"),
    (re.compile(r"CARGO_BIN_EXE", re.I), "missing-binary"),
    (re.compile(r"test timed out|timed out waiting", re.I), "timeout"),
]

PIN_SIGNATURES = [
    (re.compile(r"\bMEASURED\b", re.I), "MEASURED-pin"),
    (re.compile(r"\bBASELINE\b", re.I), "BASELINE-pin"),
    (re.compile(r"re-measured", re.I), "re-measured-pin"),
    (re.compile(r"expected\.(mir|ll|json)", re.I), "golden-file"),
    (re.compile(r"\bgolden\b", re.I), "golden"),
    (re.compile(r"\bpin(ned)?\b", re.I), "pin-wording"),
    (re.compile(r"\bledger\b", re.I), "ledger"),
]

# Targets whose whole purpose is to pin evidence. A health signature still wins:
# a missing llc inside a pin target is a harness fault, not a moved baseline.
PIN_TARGETS = {
    "m5_diagnostic_surface_baseline": "M5 surface pin",
    "phase4_gate_corpus_coverage": "phase4 corpus-verdict pin",
    "golden_test": "MIR/LLVM golden pin",
    "golden_ownership": "ownership golden pin",
    "sh_unification_01_parity_v2": "legacy/arena observation pin",
    "sh_selfhost_separator_01": "self-host separator pin",
}

LANGUAGE_SIGNATURES = [
    (re.compile(r"must_fail|must_fail_with|must_accept", re.I), "control-expectation"),
    (re.compile(r"\bverdict\b", re.I), "gate-verdict"),
    (re.compile(r"assertion `left == right` failed", re.I), "value-mismatch"),
    (re.compile(r"panicked at tests[\\/]", re.I), "test-panic"),
]

RUNNING_RE = re.compile(r"^\s*Running\s+.*\((.+)\)\s*$", re.MULTILINE)
FAILED_TEST_RE = re.compile(r"^test (.+?) \.\.\. FAILED\s*$", re.MULTILINE)
BLOCK_RE = re.compile(
    r"^---- (.+?) stdout ----\s*$", re.MULTILINE
)
COMPILE_RE = re.compile(
    r"could not compile `[^`]+` \((?:test|bin|lib) \"([^\"]+)\"\)", re.MULTILINE
)
RESULT_RE = re.compile(
    r"^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed;", re.MULTILINE
)


def first_match(text: str, table) -> tuple[str, str] | None:
    for pattern, label in table:
        if pattern.search(text):
            return label, pattern.pattern
    return None


def parse_log(path: Path) -> dict:
    text = path.read_text(encoding="utf-8", errors="replace")
    results = RESULT_RE.findall(text)
    passed = sum(int(p) for _, p, _ in results)
    failed = sum(int(f) for _, _, f in results)

    blocks: "OrderedDict[str, list[str]]" = OrderedDict()
    matches = list(BLOCK_RE.finditer(text))
    for i, match in enumerate(matches):
        name = match.group(1)
        start = match.end()
        end = matches[i + 1].start() if i + 1 < len(matches) else len(text)
        segments = re.split(r"^failures:\s*$", text[start:end], maxsplit=1, flags=re.MULTILINE)
        blocks.setdefault(name, []).append(segments[0])

    failed_names = list(blocks)
    for name in FAILED_TEST_RE.findall(text):
        if name not in blocks:
            blocks[name] = [""]
        if name not in failed_names:
            failed_names.append(name)

    global_health = first_match(text, HEALTH_SIGNATURES)
    compile_targets = [(m.group(1), m.start(), m.end()) for m in COMPILE_RE.finditer(text)]

    records = []
    for name in failed_names:
        evidence = "\n".join(blocks.get(name, [""]))
        target = None
        for t in PIN_TARGETS:
            if t in name or (evidence and t in evidence):
                target = t
                break
        label, reason = "unclassified", ""
        health = first_match(evidence, HEALTH_SIGNATURES)
        if health:
            label, reason = "harness-health", health[0]
        elif target:
            label, reason = "pin", PIN_TARGETS[target]
        else:
            pin = first_match(evidence, PIN_SIGNATURES)
            if pin:
                label, reason = "pin", pin[0]
            else:
                lang = first_match(evidence, LANGUAGE_SIGNATURES)
                if lang:
                    label, reason = "language", lang[0]
        records.append(
            {"test": name, "layer": label, "evidence": reason, "target": target or ""}
        )

    for target, start, end in compile_targets:
        snippet = text[max(0, start - 2500) : end + 200]
        health = first_match(snippet, HEALTH_SIGNATURES)
        # A run that produced NO result line at all is invalid as a whole: when
        # the log carries a global resource/toolchain signature, it explains every
        # compile failure in that run (observed: os error 1455 poisoned rlibs).
        if health is None and not results:
            health = global_health
        records.append(
            {
                "test": f"<compile:{target}>",
                "layer": "harness-health" if health else "build-failure",
                "evidence": health[0] if health else "compile-error",
                "target": target,
            }
        )

    return {
        "log": str(path),
        "targets_reported": len(results),
        "cells_passed": passed,
        "cells_failed": failed,
        "records": records,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+")
    parser.add_argument("--json", default="")
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args(argv)

    all_records = []
    unclassified = 0
    no_result_lines = 0
    for raw in args.logs:
        path = Path(raw)
        if not path.is_absolute():
            path = Path.cwd() / path
        report = parse_log(path)
        if report["targets_reported"] == 0:
            no_result_lines += 1
        print(
            f"=== {path.name}: targets={report['targets_reported']} "
            f"passed={report['cells_passed']} failed={report['cells_failed']} "
            f"records={len(report['records'])}"
        )
        counts = Counter(r["layer"] for r in report["records"])
        for layer, count in counts.most_common():
            print(f"    {layer:<15} {count}")
        for record in report["records"]:
            print(
                f"    {record['layer']:<15} {record['test']:<58} "
                f"[{record['evidence']}]"
            )
        all_records.extend(report["records"])
        unclassified += sum(1 for r in report["records"] if r["layer"] == "unclassified")

    if args.json:
        out = Path(args.json)
        out.write_text(json.dumps(all_records, indent=2, ensure_ascii=False), encoding="utf-8")
        print(f"\njson: {out}")

    if args.strict and (unclassified or no_result_lines):
        print(f"\nstrict: unclassified={unclassified} no-result-lines={no_result_lines}")
        return 1
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    raise SystemExit(main(sys.argv[1:]))
