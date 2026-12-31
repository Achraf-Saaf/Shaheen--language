#!/usr/bin/env python3
# -*- coding: ascii -*-
"""Mutation harness for the I3 oracle (contract 7.3).

A checker that cannot fail is not a checker.  This harness takes one real
(witness, emitted IR) pair and produces known-bad variants; the oracle must
classify every one of them exactly as expected:

  intact pair                      -> PASS
  1 free call removed              -> VETO
  null guard removed              -> VETO
  null store removed              -> VETO
  function definition removed     -> VETO
  IR with no function definitions -> UNAVAILABLE (not VETO)
  witness with an extra record    -> VETO
  witness with zero records       -> VETO

Every IR mutation is applied INSIDE the witness's own function, so the test
cannot pass by damaging an unrelated function.

Exit code: 0 always; the result is `all_pass` in the JSON.
"""

import argparse
import hashlib
import io
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import witness_oracle_ir as oracle  # noqa: E402

TOOL_ID = "witness_oracle_mutate@0.1.0"
FREE_RE = re.compile(r"call void @shahin_free\(")
GUARD_RE = re.compile(r"^\s*%\d+ = icmp eq i8\* .*, null", re.M)
STORE_RE = re.compile(r"^\s*store i8\* null, i8\*\* ", re.M)


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


def load_json(path):
    return json.load(io.open(path, encoding="ascii"))


def find_pair(manifest_path, objects_dir):
    body = oracle.load_manifest(manifest_path)
    for c in body.get("claims", []):
        if c.get("obligation") != "OGA-DROP":
            continue
        p = oracle.witness_path(objects_dir, c.get("witness_digest", ""))
        if not os.path.isfile(p):
            continue
        w = load_json(p)
        if len(w.get("payload", {}).get("records", [])) > 0:
            return c, w
    return None, None


def write_manifest(path, claims):
    doc = {"schema": "ao-witness-manifest/1",
           "compilation_id": "sha256:mutant",
           "body": {"claims": claims}}
    io.open(path, "w", encoding="ascii", newline="\n").write(
        json.dumps(doc, sort_keys=True, separators=(",", ":")) + "\n")


def install_witness(objects_dir, w):
    b = json.dumps(w, sort_keys=True, separators=(",", ":")).encode("ascii")
    digest = sha256_bytes(b)
    io.open(os.path.join(objects_dir, digest + ".json"), "wb").write(b)
    return "sha256:" + digest


def function_span(text, name):
    m = re.search(r"^define\b[^\n]*@" + re.escape(name) + r"\s*\([^\n]*\{\n",
                  text, re.M)
    if not m:
        return None
    end = text.find("\n}\n", m.end())
    if end < 0:
        return None
    return (m.start(), end + 3)


def delete_line(text, start, end):
    line_end = text.find("\n", start)
    if line_end < 0:
        line_end = len(text)
    return text[:start] + text[line_end + 1:]


def remove_free(text, span):
    s, e = span
    m = FREE_RE.search(text, s, e)
    if not m:
        return None
    return delete_line(text, m.start(), e)


def remove_guard(text, span):
    s, e = span
    mf = FREE_RE.search(text, s, e)
    if not mf:
        return None
    guards = list(GUARD_RE.finditer(text, s, mf.start()))
    if not guards:
        return None
    return delete_line(text, guards[-1].start(), e)


def remove_store(text, span):
    s, e = span
    mf = FREE_RE.search(text, s, e)
    if not mf:
        return None
    ms = STORE_RE.search(text, mf.end(), e)
    if not ms:
        return None
    return delete_line(text, ms.start(), e)


def remove_definition(text, name):
    span = function_span(text, name)
    if span is None:
        return None
    s, e = span
    return text[:s] + text[e:]


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--objects", required=True)
    ap.add_argument("--ir", required=True)
    ap.add_argument("--out", default=None)
    args = ap.parse_args(argv)

    work = os.path.join(os.path.dirname(os.path.abspath(args.out or
                                                       args.manifest)), "mut")
    os.makedirs(work, exist_ok=True)
    mobj = os.path.join(work, "objects")
    os.makedirs(mobj, exist_ok=True)

    claim, witness = find_pair(args.manifest, args.objects)
    if witness is None:
        res = {"tool": TOOL_ID, "all_pass": False,
               "error": "no OGA-DROP witness with a non-empty payload"}
        sys.stdout.write(json.dumps(res, indent=1, sort_keys=True) + "\n")
        return 0

    ir_text = io.open(args.ir, encoding="utf-8", errors="replace").read()
    fn_key = witness["claim"]["subject"]["function"]
    fn_name = fn_key[3:]
    span = function_span(ir_text, fn_name)
    if span is None:
        res = {"tool": TOOL_ID, "all_pass": False,
               "error": "the witness function is not in the IR: " + fn_name}
        sys.stdout.write(json.dumps(res, indent=1, sort_keys=True) + "\n")
        return 0

    def apply(ir_name, text, w_digest):
        p = os.path.join(work, ir_name)
        io.open(p, "w", encoding="utf-8", newline="\n").write(text)
        mp = os.path.join(work, "manifest.json")
        write_manifest(mp, [{
            "obligation": "OGA-DROP",
            "sub_claim": witness["claim"]["sub_claim"],
            "subject": fn_key,
            "witness_digest": w_digest,
        }])
        r = oracle.run(mp, mobj, p)
        code = r.get("code")
        for w in r.get("witnesses", []):
            if w.get("subject") == fn_key:
                code = w.get("code")
                break
        return {"result": r.get("result"), "code": code}

    intact_digest = install_witness(mobj, witness)
    mutants = []

    def add(mid, kind, expected, text, w_digest, ir_name):
        got = apply(ir_name, text, w_digest)
        mutants.append({
            "id": mid, "kind": kind, "expected": expected,
            "actual": got,
            "pass": got["result"] == expected,
        })

    add("M5", "intact pair", "PASS", ir_text, intact_digest, "m5.ll")

    t = remove_free(ir_text, span)
    add("M1", "one free call removed", "VETO",
        t if t is not None else ir_text, intact_digest, "m1.ll")

    t = remove_guard(ir_text, span)
    add("M2", "null guard removed", "VETO",
        t if t is not None else ir_text, intact_digest, "m2.ll")

    t = remove_store(ir_text, span)
    add("M3", "null store removed", "VETO",
        t if t is not None else ir_text, intact_digest, "m3.ll")

    t = remove_definition(ir_text, fn_name)
    add("M4", "function definition removed", "VETO",
        t if t is not None else ir_text, intact_digest, "m4.ll")

    decls = "\n".join(ln for ln in ir_text.splitlines()
                      if ln.startswith("declare ") or ln.startswith(";"))
    add("M6", "IR without functions", "UNAVAILABLE", decls + "\n",
        intact_digest, "m6.ll")

    w_extra = json.loads(json.dumps(witness))
    extra = dict(w_extra["payload"]["records"][0])
    extra["id"] = "mutant-extra"
    extra["statement"] = extra.get("statement", 0) + 1000
    w_extra["payload"]["records"].append(extra)
    d_extra = install_witness(mobj, w_extra)
    add("M7", "witness with an extra record", "VETO",
        ir_text, d_extra, "m7.ll")

    w_zero = json.loads(json.dumps(witness))
    w_zero["payload"]["records"] = []
    d_zero = install_witness(mobj, w_zero)
    add("M8", "witness with zero records", "VETO",
        ir_text, d_zero, "m8.ll")

    res = {
        "tool": TOOL_ID,
        "fixture": args.manifest,
        "ir": args.ir,
        "subject": fn_key,
        "mutants": mutants,
        "all_pass": all(m["pass"] for m in mutants),
        "caught": sum(1 for m in mutants if m["pass"] and m["expected"] != "PASS"),
        "total_bad": sum(1 for m in mutants if m["expected"] != "PASS"),
    }
    text = json.dumps(res, indent=1, sort_keys=True) + "\n"
    if args.out:
        io.open(args.out, "w", encoding="ascii", newline="\n").write(text)
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
