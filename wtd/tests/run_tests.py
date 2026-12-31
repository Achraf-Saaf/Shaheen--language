#!/usr/bin/env python3
import json
import os
import subprocess
import sys
from pathlib import Path


def load_testcases(path):
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def main():
    shahin_cmd = os.environ.get("SHAHIN_CMD", "shahin")

    def resolve_binary(cmd):
        import shutil

        if shutil.which(cmd):
            return cmd
        candidates = [
            str(
                Path(__file__).resolve().parents[2]
                / "target"
                / "release"
                / "shahin.exe"
            ),
            str(
                Path(__file__).resolve().parents[1]
                / "target"
                / "release"
                / "shahin.exe"
            ),
            "target/release/shahin.exe",
            "target/debug/shahin.exe",
            "shahin",
        ]
        for c in candidates:
            if Path(c).is_file():
                return c
        return cmd

    shahin_cmd = resolve_binary(shahin_cmd)
    base = Path(__file__).resolve().parent
    harness_dir = base / "harness"  # tests/harness
    inputs_dir = harness_dir / "inputs"
    testcases_path = harness_dir / "testcases.json"

    if not harness_dir.exists():
        print("Harness dir not found. Exiting.")
        sys.exit(0)
    if not testcases_path.exists():
        print("No testcases.json found. Exiting.")
        sys.exit(0)

    testcases = load_testcases(str(testcases_path))
    total = len(testcases)
    failures = []

    print(f"Running {total} Shahin test(s) using: {shahin_cmd}")
    for tc in testcases:
        tc_id = tc.get("id", "UNKNOWN")
        kind = tc.get("kind", "unit")
        input_rel = tc.get("input")
        input_path = inputs_dir / input_rel
        expected_exit = tc.get("expected_exit")
        expected_stdout = tc.get("expected_stdout")
        expected_stderr = tc.get("expected_stderr")

        if not input_path.exists():
            print(f"[{tc_id}] Input not found: {input_path}")
            failures.append((tc_id, "input-missing"))
            continue

        cmd = [shahin_cmd, str(input_path)]
        try:
            res = subprocess.run(
                cmd, capture_output=True, text=True, encoding="utf-8", timeout=60
            )
        except FileNotFoundError:
            print(f"[{tc_id}] Shahin binary not found: {shahin_cmd}")
            failures.append((tc_id, "binary-missing"))
            continue
        except subprocess.TimeoutExpired:
            print(f"[{tc_id}] Timeout running test.")
            failures.append((tc_id, "timeout"))
            continue

        ok = True
        if expected_exit is not None:
            if res.returncode != int(expected_exit):
                ok = False
        if ok and expected_stdout is not None:
            if res.stdout.strip() != expected_stdout.strip():
                ok = False
        if ok and expected_stderr is not None:
            if res.stderr.strip() != expected_stderr.strip():
                ok = False

        if ok:
            print(f"[OK] {tc_id} ({kind})")
        else:
            print(f"[FAIL] {tc_id} ({kind})")
            failures.append((tc_id, "mismatch"))

    if failures:
        print(f"\n{len(failures)}/{total} tests failed.")
        sys.exit(1)
    else:
        print("\nAll tests passed.")
        sys.exit(0)


if __name__ == "__main__":
    main()
