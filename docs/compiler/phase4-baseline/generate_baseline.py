#!/usr/bin/env python3
"""Phase-4 M0 baseline generator (read-only over measurements).

Reads the 33 CLI runs (`.temp/phase4/runs`) and the library/LSP probe records
(`.temp/phase4/records`) and freezes two TSVs under `docs/compiler/phase4-baseline/`:

  d-verdict.tsv : per fixture verdict surface (exit codes, lib ok, LSP count,
                  parse/arena/walk/legacy outcomes) + the D-1 pre-decision note.
  d-diag.tsv    : per fixture/route diagnostic identity and position, in the
                  schema available *before* the structured-diagnostic migration.

Schema notes (v1, pre-M1):
  * `route` is one of: parse, default, arena, walk, lib, lsp.
  * `line`/`col` are 0-based. default positions come from the rendered
    `--> file:line:col` (1-based in the text; converted here), LSP positions are
    already 0-based UTF-16. Everything else has no measured position.
  * `span_kind` is `synthetic` (legacy structural position), `real` (resolved
    source span), or `none` (no position exposed).
  * `byte_start`/`byte_end` are intentionally empty in v1: no route exposes byte
    spans in its diagnostic surface yet. They are filled when M1/M4 land.

Run from the repo root:
    python docs/compiler/phase4-baseline/generate_baseline.py
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[3]
PHASE4 = ROOT / ".temp" / "phase4"
OUT = ROOT / "docs" / "compiler" / "phase4-baseline"

FIXTURES = [
    "01_valid",
    "02_syntax_missing_brace",
    "03_illegal_token",
    "04_undefined_name",
    "05_use_after_move",
    "06_import_main",
    "06_mod",
    "07_stdlib_extern",
    "08_arabic_variant",
    "09_bool_return",
    "10_type_mismatch",
]


def read_exit(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace").strip()
    except FileNotFoundError:
        return "MISSING"


def read_record(fixture: str) -> dict[str, str]:
    path = PHASE4 / "records" / f"{fixture}.probe.txt"
    out: dict[str, str] = {}
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return out
    for line in text.splitlines():
        if "=" in line and not line.startswith(" "):
            k, _, v = line.partition("=")
            out[k] = v
    return out


def split_diags(value: str) -> list[str]:
    value = value.strip()
    if not value:
        return []
    return [p.strip() for p in value.split(" | ") if p.strip()]


def parse_default(stream: str) -> list[tuple[str, str, str, str, str]]:
    """(code, message, line0, col0, span_kind) from the legacy renderer."""
    rows = []
    lines = stream.splitlines()
    for i, line in enumerate(lines):
        m = re.match(r"^\[error(E\d+)\]\s*(.*)$", line.strip())
        if not m:
            continue
        code = m.group(1)
        msg = m.group(2).strip()
        line0 = col0 = ""
        for j in range(i + 1, min(i + 4, len(lines))):
            loc = re.search(r"-->\s+.*:(\d+):(\d+)\s*$", lines[j])
            if loc:
                line0 = str(max(0, int(loc.group(1)) - 1))
                col0 = str(max(0, int(loc.group(2)) - 1))
                break
        rows.append((code, msg, line0, col0, "synthetic" if line0 else "none"))
    return rows


def parse_lsp(items: str) -> list[tuple[str, str, str, str, str]]:
    rows = []
    for item in split_diags(items):
        m = re.match(r"^\[([^\]]+)\]\s*(.*?)\s+(\d+):(\d+)-(\d+):(\d+)$", item)
        if m:
            rows.append((m.group(1), m.group(2), m.group(3), m.group(4), "real"))
        else:
            rows.append(("NONE", item, "", "", "none"))
    return rows


def first_walk_message(value: str) -> str:
    for line in value.splitlines():
        s = line.strip()
        if s and not s.startswith("✓"):
            return s
    return ""


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)

    verdict_rows = [
        (
            "fixture",
            "default_exit",
            "arena_exit",
            "compare_exit",
            "lib_ok",
            "lsp_count",
            "parse_errors",
            "arena_valid",
            "walk_valid",
            "legacy_errors",
            "note",
        )
    ]
    diag_rows = [
        (
            "fixture",
            "route",
            "code",
            "message",
            "line",
            "col",
            "span_kind",
            "byte_start",
            "byte_end",
        )
    ]

    for fixture in FIXTURES:
        rec = read_record(fixture)
        runs = PHASE4 / "runs" / fixture
        default_exit = read_exit(runs / "default" / "exit.txt")
        arena_exit = read_exit(runs / "arena" / "exit.txt")
        compare_exit = read_exit(runs / "compare" / "exit.txt")

        note = ""
        if fixture == "02_syntax_missing_brace":
            note = (
                "D-1 pre-decision: default/arena exit 0/0 today; after M1 "
                "1/1 with E10003 at byte 87..88 (opening brace)"
            )

        verdict_rows.append(
            (
                fixture,
                default_exit,
                arena_exit,
                compare_exit,
                rec.get("lib.ok", "MISSING"),
                rec.get("lsp.count", "MISSING"),
                rec.get("parse.errors", "MISSING"),
                rec.get("arena.valid", "MISSING"),
                rec.get("walk.valid", "MISSING"),
                rec.get("legacy.errors", "MISSING"),
                note,
            )
        )

        for msg in split_diags(rec.get("parse.messages", "")):
            diag_rows.append((fixture, "parse", "NONE", msg, "", "", "none", "", ""))

        stdout = ""
        try:
            stdout = (runs / "default" / "stdout.txt").read_text(
                encoding="utf-8", errors="replace"
            )
        except FileNotFoundError:
            pass
        for code, msg, line0, col0, kind in parse_default(stdout):
            diag_rows.append((fixture, "default", code, msg, line0, col0, kind, "", ""))

        for msg in split_diags(rec.get("arena.diags", "")):
            code = "NONE"
            body = msg
            if ":" in msg:
                head, _, tail = msg.partition(":")
                if head.strip() in ("None", "Some"):
                    body = tail.strip()
                    code = head.strip()
            diag_rows.append((fixture, "arena", code, body, "", "", "none", "", ""))

        if rec.get("walk.valid") == "false":
            msg = first_walk_message(rec.get("walk.diags", ""))
            if msg:
                diag_rows.append((fixture, "walk", "NONE", msg, "", "", "none", "", ""))

        for msg in split_diags(rec.get("lib.messages", "")):
            diag_rows.append((fixture, "lib", "NONE", msg, "", "", "none", "", ""))

        for code, msg, line0, col0, kind in parse_lsp(rec.get("lsp.items", "")):
            diag_rows.append((fixture, "lsp", code, msg, line0, col0, kind, "", ""))

    def write_tsv(path: Path, rows: list[tuple[str, ...]]) -> None:
        with path.open("w", encoding="utf-8", newline="\n") as fh:
            for row in rows:
                fh.write("\t".join(str(c).replace("\t", " ").replace("\n", " ") for c in row))
                fh.write("\n")

    write_tsv(OUT / "d-verdict.tsv", verdict_rows)
    write_tsv(OUT / "d-diag.tsv", diag_rows)
    print(f"wrote {OUT / 'd-verdict.tsv'} ({len(verdict_rows) - 1} fixtures)")
    print(f"wrote {OUT / 'd-diag.tsv'} ({len(diag_rows) - 1} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
