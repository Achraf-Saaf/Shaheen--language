#!/usr/bin/env python3
# -*- coding: ascii -*-
"""I3 oracle for W1 witnesses: lowering correspondence against the emitted IR.

The witness says (MIR side): this function schedules N destruction sites and
emits N `Instruction::Drop`s.  The oracle asks a different representation,
the generated LLVM IR text: does every scheduled site lower to a null-guarded
`shahin_free` call followed by a null store?

This is a *lowering correspondence* check, not an execution check (B-3): the
null guard means the IR cannot tell which branch runs.

Veto-only asymmetry (contract 7.2):
  VETO        the IR contradicts the witness
  PASS        the IR is consistent with the witness (never grants anything)
  UNAVAILABLE the IR is missing/unparsable (NOT counter-evidence)

Exit code: 0 always.  The verdict is in the JSON (`result`).
"""

import argparse
import glob
import hashlib
import io
import json
import os
import re
import sys

TOOL_ID = "witness_oracle_ir@0.1.0"
SCHEMA = "ao-witness-oracle-ir/1"

DEF_RE = re.compile(
    r'^define\b.*?@(?P<name>"(?:[^"\\]|\\.)*"|[-A-Za-z$._0-9]+)\s*\(',
    re.M,
)
FREE_RE = re.compile(r"call void @shahin_free\(")
GUARD_RE = re.compile(r"icmp eq i8\* .*, null")
STORE_RE = re.compile(r"store i8\* null, i8\*\*")


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def parse_ir(text):
    """name -> list of body lines. Quotes around names are stripped."""
    lines = text.splitlines()
    funcs = {}
    i = 0
    while i < len(lines):
        m = DEF_RE.match(lines[i])
        if not m:
            i += 1
            continue
        name = m.group("name")
        if name.startswith('"') and name.endswith('"'):
            name = name[1:-1]
        j = i
        while j < len(lines) and "{" not in lines[j]:
            j += 1
        # the opening brace is normally on the `define` line itself
        k = (i + 1) if j == i else (j + 1)
        body = []
        while k < len(lines) and lines[k].strip() != "}":
            body.append(lines[k])
            k += 1
        funcs[name] = body
        i = k + 1
    return funcs


def analyze_body(body):
    """Return a list of (line_index, guarded, null_store) for every free."""
    out = []
    for i, ln in enumerate(body):
        if not FREE_RE.search(ln):
            continue
        guarded = any(
            GUARD_RE.search(body[j]) for j in range(max(0, i - 6), i)
        )
        null_store = any(
            STORE_RE.search(body[j])
            for j in range(i + 1, min(len(body), i + 6))
        )
        out.append((i, guarded, null_store))
    return out


def load_manifest(path):
    m = json.load(io.open(path, encoding="ascii"))
    return m.get("body", m)


def witness_path(objects_dir, digest):
    d = digest.split(":", 1)[-1]
    return os.path.join(objects_dir, d + ".json")


def oracle_function(w, funcs):
    claim = w.get("claim", {})
    subject = claim.get("subject", {})
    fn_key = subject.get("function", "")
    sub = claim.get("sub_claim", "")
    records = w.get("payload", {}).get("records", [])
    n = len(records)
    if not fn_key.startswith("fn:") or fn_key.startswith("fn:@"):
        return {"subject": fn_key, "sub_claim": sub, "records": n,
                "result": "UNAVAILABLE", "code": "NO_NAME_MAPPING",
                "detail": "the subject has no IR-visible function name"}
    name = fn_key[3:]
    body = funcs.get(name)
    if body is None:
        return {"subject": fn_key, "sub_claim": sub, "records": n,
                "result": "VETO", "code": "FUNCTION_NOT_IN_IR",
                "detail": "the witness names a function the IR does not define"}
    frees = analyze_body(body)
    guarded = [f for f in frees if f[1] and f[2]]
    unguarded = [f for f in frees if not f[1]]
    no_store = [f for f in frees if f[1] and not f[2]]
    base = {"subject": fn_key, "sub_claim": sub, "records": n,
            "frees": len(frees), "guarded_frees": len(guarded)}
    if unguarded:
        base.update(result="VETO", code="UNGUARDED_FREE",
                    detail="%d free call(s) are not null-guarded" % len(unguarded))
        return base
    if no_store:
        base.update(result="VETO", code="MISSING_NULL_STORE",
                    detail="%d guarded free(s) do not null the slot" % len(no_store))
        return base
    if n > 0 and len(guarded) == 0:
        base.update(result="VETO", code="NO_LOWERED_FREE",
                    detail="%d scheduled site(s) but no guarded free in the IR" % n)
        return base
    if len(guarded) < n:
        base.update(result="VETO", code="FEWER_FREES_THAN_SITES",
                    detail="%d guarded free(s) < %d scheduled site(s)"
                           % (len(guarded), n))
        return base
    if n == 0 and len(guarded) > 0:
        base.update(result="VETO", code="UNSCHEDULED_FREE",
                    detail="%d guarded free(s) with no scheduled site"
                           % len(guarded))
        return base
    note = ""
    if len(guarded) > n:
        note = " (field expansion: %d frees for %d records)" % (len(guarded), n)
    base.update(result="PASS", code="CONSISTENT",
                detail="consistent" + note)
    return base


def run(manifest_path, objects_dir, ir_path):
    out = {"schema": SCHEMA, "tool": TOOL_ID, "ir": ir_path,
           "witnesses": [], "result": "UNAVAILABLE", "code": None}
    if not os.path.isfile(ir_path):
        out["code"] = "IR_MISSING"
        out["detail"] = "no emitted IR for this compilation"
        return out
    out["ir_sha256"] = sha256_file(ir_path)
    try:
        text = io.open(ir_path, encoding="utf-8", errors="replace").read()
    except OSError as e:
        out["code"] = "IR_UNREADABLE"
        out["detail"] = str(e)
        return out
    funcs = parse_ir(text)
    if not funcs:
        out["code"] = "IR_UNPARSABLE"
        out["detail"] = "no function definition found"
        return out

    body = load_manifest(manifest_path)
    verdicts = []
    for c in body.get("claims", []):
        if c.get("obligation") != "OGA-DROP":
            continue
        p = witness_path(objects_dir, c.get("witness_digest", ""))
        try:
            w = json.load(io.open(p, encoding="ascii"))
        except Exception:
            out["witnesses"].append({
                "subject": c.get("subject"), "sub_claim": c.get("sub_claim"),
                "result": "UNAVAILABLE", "code": "WITNESS_UNREADABLE"})
            verdicts.append("UNAVAILABLE")
            continue
        r = oracle_function(w, funcs)
        r["witness_digest"] = c.get("witness_digest")
        out["witnesses"].append(r)
        verdicts.append(r["result"])

    if not verdicts:
        out["code"] = "NO_W1_WITNESSES"
        return out
    if "VETO" in verdicts:
        out["result"] = "VETO"
        out["code"] = "CONTRADICTED"
    elif all(v == "PASS" for v in verdicts):
        out["result"] = "PASS"
        out["code"] = "CONSISTENT"
    else:
        out["result"] = "UNAVAILABLE"
        out["code"] = "PARTIAL"
    out["counts"] = {
        "witnesses": len(verdicts),
        "pass": verdicts.count("PASS"),
        "veto": verdicts.count("VETO"),
        "unavailable": verdicts.count("UNAVAILABLE"),
    }
    return out


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--objects", required=True)
    ap.add_argument("--ir", required=True)
    ap.add_argument("--out", default=None)
    args = ap.parse_args(argv)
    res = run(args.manifest, args.objects, args.ir)
    text = json.dumps(res, indent=1, sort_keys=True) + "\n"
    if args.out:
        io.open(args.out, "w", encoding="ascii", newline="\n").write(text)
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
