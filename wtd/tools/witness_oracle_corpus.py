#!/usr/bin/env python3
# -*- coding: ascii -*-
"""Run the I3 oracle over every compilation produced by the N1b harness.

Input layout (from tools/witness_n1b.py):
  <root>/runs/<slug>/b/output.exe.ll          emitted IR (run B)
  <root>/wit/w<NN>/<slug>/index/*.json        manifests (run B)

The oracle is veto-only; this tool aggregates how many W1 witnesses are
CONSISTENT, CONTRADICTED (VETO) or unverifiable (no IR / no name mapping).

Exit code: 0 always.
"""

import argparse
import glob
import io
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import witness_oracle_ir as oracle  # noqa: E402

TOOL_ID = "witness_oracle_corpus@0.1.0"


def find_manifest(root, slug):
    hits = glob.glob(os.path.join(root, "wit", "w*", slug, "index", "*.json"))
    return sorted(hits)


def find_ir(root, slug):
    p = os.path.join(root, "runs", slug, "b", "output.exe.ll")
    return p if os.path.isfile(p) else None


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--n1b", required=True, help="output root of witness_n1b.py")
    ap.add_argument("--out", required=True)
    args = ap.parse_args(argv)

    rows = []
    slugs = sorted(os.listdir(os.path.join(args.n1b, "runs")))
    for slug in slugs:
        d = os.path.join(args.n1b, "runs", slug)
        if not os.path.isdir(d):
            continue
        mans = find_manifest(args.n1b, slug)
        if not mans:
            continue
        ir = find_ir(args.n1b, slug)
        for m in mans:
            body = oracle.load_manifest(m)
            row = {
                "slug": slug,
                "compilation_id": body.get("compilation_id"),
                "verdict": body.get("verdict"),
                "ir": ir,
                "w1_claims": sum(1 for c in body.get("claims", [])
                                 if c.get("obligation") == "OGA-DROP"),
            }
            if ir is None:
                row.update(result="UNAVAILABLE", code="IR_MISSING",
                           pass_=0, veto=0, unavailable=row["w1_claims"])
            else:
                objects = os.path.join(os.path.dirname(os.path.dirname(m)),
                                       "objects")
                r = oracle.run(m, objects, ir)
                c = r.get("counts", {})
                row.update(result=r.get("result"), code=r.get("code"),
                           pass_=c.get("pass", 0), veto=c.get("veto", 0),
                           unavailable=c.get("unavailable", 0),
                           codes={w.get("code") for w in r.get("witnesses", [])})
                row["codes"] = sorted(x for x in row["codes"] if x)
            rows.append(row)

    summary = {
        "tool": TOOL_ID,
        "manifests": len(rows),
        "with_ir": sum(1 for r in rows if r["ir"]),
        "without_ir": sum(1 for r in rows if not r["ir"]),
        "pass": sum(1 for r in rows if r["result"] == "PASS"),
        "veto": sum(1 for r in rows if r["result"] == "VETO"),
        "unavailable": sum(1 for r in rows if r["result"] == "UNAVAILABLE"),
        "w1_claims": sum(r["w1_claims"] for r in rows),
        "w1_pass": sum(r.get("pass_", 0) for r in rows),
        "w1_veto": sum(r.get("veto", 0) for r in rows),
        "w1_unavailable": sum(r.get("unavailable", 0) for r in rows),
        "veto_rows": [r for r in rows if r["result"] == "VETO"],
        "rows": rows,
    }
    out = os.path.join(args.out, "oracle_summary.json")
    os.makedirs(args.out, exist_ok=True)
    io.open(out, "w", encoding="ascii", newline="\n").write(
        json.dumps(summary, indent=1, sort_keys=True) + "\n")
    slim = dict(summary)
    slim.pop("rows")
    slim.pop("veto_rows")
    sys.stdout.write(json.dumps(slim, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
