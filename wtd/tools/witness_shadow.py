#!/usr/bin/env python3
# -*- coding: ascii -*-
"""Phase 0 shadow (out-of-process) -- witness reconstruction and checking.

Contract: docs/compiler/AO-WITNESS-TCB-CONTRACT-01.md (D-1..D-6 approved).
Stage: Phase 0 (shadow, monitoring only).  This tool does NOT modify the
compiler, does NOT change any verdict, and does NOT admit any witness: every
witness it emits is marked admissible=false because no I3 oracle exists yet
(contract section 7.1).

What it does
------------
1. Runs the compiler on a fixture with --dump-gate-report --dump-gate-records
   and (when the gate ACCEPTs) --dump-after <mir>.
2. Reconstructs, independently, the sub-claims that the emitted artifacts can
   support, and checks them with its own implementation (never by re-reading
   the gate's verdict).
3. Emits canonical ao-witness/1 candidate records plus a coverage/difference
   summary.

Sub-claims reconstructed (Phase 0a subset; the rest are reported as
NOT_RECONSTRUCTIBLE with the reason code the contract defines):

  OGA-DROP/record-identity          duplicate DropId on the record side
  OGA-DROP/schedule-emission-cardinality
                                    non-retired record count == drop_sites_checked
  OGA-DROP/schedule-emission-1to1   emitted Drop <-> record, by (id, place);
                                    contract rule of ownership_gate.rs:3112-3185
                                    (needs the shipping MIR dump: Accept only)

Everything else (DBLFREE state machine, MOVE/BORROW/ PROVID/NLL/UAM) needs
artifacts that the dump does not carry; they are NOT_RECONSTRUCTIBLE and are
named, not guessed.

Exit code: 0 always (this is a measurement tool; findings are in the output).
"""

import argparse
import concurrent.futures as cf
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import time

ROOT = r"A:\wtd\wtd"
TOOL_ID = "witness_shadow@0.1.0"
SKIP = ("\\target\\", "\\tmp\\", "\\.temp\\", "\\.git\\", "w64devkit",
        "clang+llvm", "\\tmp_gcc\\")
EXTS = (".sha", ".wtd")

LINE_REPORT = re.compile(r"^\[(GATE-REPORT|GATE-OBL|GATE-DIAG|GATE-INFO|GATE-STATS|GATE-REC|GATE-BLK|GATE-REC-DROP|GATE-REC-MOVE|GATE-REC-SRC)\]")

RE_REC = re.compile(
    r'^\[GATE-REC\] fn=(Some\("(?:[^"\\]|\\.)*"\)|None) locals=(\d+) '
    r'blocks=(\d+) drop_records=(\d+) move_records=(\d+)')
RE_BLK = re.compile(
    r'^\[GATE-BLK\] fn=(Some\("(?:[^"\\]|\\.)*"\)|None) idx=(\d+) '
    r'id=(\d+) self_stmts=(\d+)')
RE_DROP = re.compile(
    r'^\[GATE-REC-DROP\] fn=(Some\("(?:[^"\\]|\\.)*"\)|None) '
    r'place=(?P<place>.*?) ty=(\d+) block=(\d+) stmt=(\d+) '
    r'terminal=(true|false) fact=(?P<fact>.*?) retired=(?P<retired>.*)$')
RE_MOVE = re.compile(
    r'^\[GATE-REC-MOVE\] fn=(Some\("(?:[^"\\]|\\.)*"\)|None) '
    r'place=(?P<place>.*?) ty=(\d+) block=(\d+) stmt=(\d+) '
    r'terminal=(true|false) fact=(?P<fact>.*)$')

TOK = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:\\.|[^\'\\])*\''
                 r'|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?'
                 r'|[A-Za-z_][A-Za-z_0-9]*|[\[\]{}(),:]')


# --------------------------------------------------------------------------
# canonical form
# --------------------------------------------------------------------------
def canon(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"),
                      ensure_ascii=True)


def digest(obj_or_bytes):
    if isinstance(obj_or_bytes, (bytes, bytearray)):
        b = bytes(obj_or_bytes)
    else:
        b = canon(obj_or_bytes).encode("ascii")
    return "sha256:" + hashlib.sha256(b).hexdigest()


# --------------------------------------------------------------------------
# MIR debug-dump parser ({:#?} of MirFunction)
# --------------------------------------------------------------------------
class Node(object):
    __slots__ = ("kind", "head", "value")

    def __init__(self, kind, head=None, value=None):
        self.kind = kind      # atom | list | tuple | struct
        self.head = head      # tuple/struct variant name
        self.value = value    # atom value, list of nodes, or dict of nodes


def _tokens(text):
    return TOK.findall(text)


def _parse(toks, i):
    t = toks[i]
    if t == "[":
        out = []
        i += 1
        while toks[i] != "]":
            if toks[i] == ",":
                i += 1
                continue
            v, i = _parse(toks, i)
            out.append(v)
        return Node("list", value=out), i + 1
    if t == "(":
        out = []
        i += 1
        while toks[i] != ")":
            if toks[i] == ",":
                i += 1
                continue
            v, i = _parse(toks, i)
            out.append(v)
        return Node("tuple", head=None, value=out), i + 1
    if t[:1] in ("\"", "'"):
        return Node("atom", value=t), i + 1
    if re.fullmatch(r"-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?", t):
        return Node("atom", value=float(t) if ("." in t or "e" in t
                                               or "E" in t) else int(t)), i + 1
    if t in ("true", "false"):
        return Node("atom", value=(t == "true")), i + 1
    # identifier: tuple (Name(...)), struct (Name { ... }), or bare atom
    if i + 1 < len(toks) and toks[i + 1] == "(":
        out = []
        i += 2
        while toks[i] != ")":
            if toks[i] == ",":
                i += 1
                continue
            v, i = _parse(toks, i)
            out.append(v)
        return Node("tuple", head=t, value=out), i + 1
    if i + 1 < len(toks) and toks[i + 1] == "{":
        fields = {}
        name = None
        i += 2
        while toks[i] != "}":
            if toks[i] == ",":
                i += 1
                continue
            if i + 1 < len(toks) and toks[i + 1] == ":":
                name = toks[i]
                v, i = _parse(toks, i + 2)
                fields[name] = v
            else:                       # tuple-struct printed as struct
                v, i = _parse(toks, i)
                fields[str(len(fields))] = v
        return Node("struct", head=t, value=fields), i + 1
    return Node("atom", value=t), i + 1


def norm(n):
    if n.kind == "atom":
        return n.value
    if n.kind == "list":
        return [norm(x) for x in n.value]
    if n.kind == "tuple":
        return {"k": n.head, "a": [norm(x) for x in n.value]}
    return {"k": n.head, "f": {k: norm(v) for k, v in sorted(n.value.items())}}


def parse_mir_dump(text):
    """Return [function dict] from a Shahin MIR debug dump."""
    body = "\n".join(ln for ln in text.splitlines()
                     if not ln.lstrip().startswith(";"))
    toks = _tokens(body)
    i = 0
    funcs = []
    while i < len(toks):
        if toks[i] == "MirFunction" and i + 1 < len(toks) and toks[i + 1] == "{":
            node, i = _parse(toks, i)
            funcs.append(_function_from_node(node))
        else:
            i += 1
    return funcs


def _field(node, name, default=None):
    return node.value.get(name, default) if node.kind == "struct" else default


def _atom_int(node, default=-1):
    return node.value if node is not None and node.kind == "atom" else default


def _fn_name(node):
    """Option<String> -> str."""
    if node is None:
        return "None"
    if node.kind == "tuple" and node.head == "Some" and node.value:
        inner = node.value[0]
        if inner.kind == "atom" and isinstance(inner.value, str):
            s = inner.value
            if len(s) >= 2 and s[0] == '"' and s[-1] == '"':
                s = s[1:-1]
            return s
    return canon(norm(node))


def _place_key(node):
    return canon(norm(node))


def _drop_rec(node):
    return {
        "id": _atom_int(_field(node, "id")),
        "place": _place_key(_field(node, "place")),
        "ty": norm(_field(node, "ty")),
        "location": norm(_field(node, "location")),
        "terminal": norm(_field(node, "terminal")),
        "fact": norm(_field(node, "fact")),
        "retired": norm(_field(node, "retired")),
    }


def _move_rec(node):
    return {
        "place": _place_key(_field(node, "place")),
        "ty": norm(_field(node, "ty")),
        "location": norm(_field(node, "location")),
        "terminal": norm(_field(node, "terminal")),
        "fact": norm(_field(node, "fact")),
    }


def _function_from_node(node):
    name = _fn_name(_field(node, "name"))
    locals_ = _field(node, "locals")
    blocks_node = _field(node, "blocks")
    drops_node = _field(node, "drop_records")
    moves_node = _field(node, "move_records")
    blocks = []
    sites = []
    if blocks_node is not None and blocks_node.kind == "list":
        for b in blocks_node.value:
            bid = _atom_int(_field(b, "id"))
            instrs = _field(b, "instructions")
            n_instr = len(instrs.value) if (instrs is not None
                                            and instrs.kind == "list") else 0
            blocks.append({"id": bid, "self_stmts": n_instr})
            if instrs is not None and instrs.kind == "list":
                for sidx, ins in enumerate(instrs.value):
                    if ins.kind == "tuple" and ins.head == "Drop" and \
                            len(ins.value) == 2:
                        sites.append({
                            "id": _atom_int(ins.value[1]),
                            "place": _place_key(ins.value[0]),
                            "block": bid,
                            "stmt": sidx,
                        })
    recs = []
    if drops_node is not None and drops_node.kind == "list":
        recs = [_drop_rec(r) for r in drops_node.value]
    mrecs = []
    if moves_node is not None and moves_node.kind == "list":
        mrecs = [_move_rec(r) for r in moves_node.value]
    return {
        "name": name,
        "locals": len(locals_.value) if (locals_ is not None
                                         and locals_.kind == "list") else 0,
        "blocks": blocks,
        "sites": sites,
        "drop_records": recs,
        "move_records": mrecs,
    }


# --------------------------------------------------------------------------
# stderr gate-artifact parser
# --------------------------------------------------------------------------
def _num(s):
    try:
        return int(s)
    except ValueError:
        return None


def parse_gate(text):
    rep = {"verdict": None, "obligations": {}, "stats": {}, "records": {},
           "blocks": {}, "drop_records": [], "move_records": [],
           "phase": None, "diag": {}}
    for raw in text.splitlines():
        s = raw.strip()
        if not LINE_REPORT.match(s):
            continue
        if s.startswith("[GATE-REPORT] verdict="):
            rep["verdict"] = s.split("verdict=", 1)[1].split()[0]
        elif s.startswith("[GATE-OBL]"):
            m = re.search(r"code=(\S+) name=.*? status=(\S+)", s)
            if m:
                rep["obligations"][m.group(1)] = m.group(2)
        elif s.startswith("[GATE-STATS]"):
            for k, v in re.findall(r"(\w+)=(-?\d+)", s):
                rep["stats"][k] = int(v)
        elif s.startswith("[GATE-DIAG]") or s.startswith("[GATE-INFO]"):
            m = re.match(r"^\[GATE-(?:DIAG|INFO)\] \[([A-Z0-9\-]+)\]", s)
            if m:
                rep["diag"][m.group(1)] = rep["diag"].get(m.group(1), 0) + 1
        elif s.startswith("[GATE-REC-SRC]"):
            m = re.search(r"phase=(\w+)", s)
            rep["phase"] = m.group(1) if m else None
        elif s.startswith("[GATE-REC] "):
            m = RE_REC.match(s)
            if m:
                rep["records"][m.group(1)] = {
                    "locals": int(m.group(2)), "blocks": int(m.group(3)),
                    "drop_records": int(m.group(4)),
                    "move_records": int(m.group(5))}
        elif s.startswith("[GATE-BLK] "):
            m = RE_BLK.match(s)
            if m:
                rep["blocks"].setdefault(m.group(1), []).append(
                    {"idx": int(m.group(2)), "id": int(m.group(3)),
                     "self_stmts": int(m.group(4))})
        elif s.startswith("[GATE-REC-DROP] "):
            m = RE_DROP.match(s)
            if m:
                rep["drop_records"].append({
                    "fn": m.group(1), "place": m.group("place").strip(),
                    "ty": int(m.group(3)), "block": int(m.group(4)),
                    "stmt": int(m.group(5)),
                    "terminal": m.group(6) == "true",
                    "fact": m.group("fact").strip(),
                    "retired": m.group("retired").strip()})
        elif s.startswith("[GATE-REC-MOVE] "):
            m = RE_MOVE.match(s)
            if m:
                rep["move_records"].append({
                    "fn": m.group(1), "place": m.group("place").strip(),
                    "ty": int(m.group(3)), "block": int(m.group(4)),
                    "stmt": int(m.group(5)),
                    "terminal": m.group(6) == "true",
                    "fact": m.group("fact").strip()})
    return rep


def _place_text_to_key(text):
    toks = _tokens(text)
    node, _ = _parse(toks, 0)
    return _place_key(node)


# --------------------------------------------------------------------------
# reconstruction
# --------------------------------------------------------------------------
SUB_CLAIMS = [
    ("OGA-DROP/record-identity", "W1",
     "no duplicated destruction identity on the record side"),
    ("OGA-DROP/schedule-emission-cardinality", "W1",
     "non-retired record count equals the emitted drop site count"),
    ("OGA-DROP/schedule-emission-1to1", "W1",
     "every emitted Drop is served by a record of the same identity and "
     "place, and every non-retired record is served by an emitted Drop"),
]


def not_reconstructible(reason, detail):
    return {"status": "NOT_RECONSTRUCTIBLE", "reason": reason,
            "detail": detail}


def check_fixture(exe, path, mir_dir, keep_mir=False):
    rel = os.path.relpath(path, ROOT)
    out = {"file": rel, "verdict": None, "obligations": {}, "stats": {},
           "subclaims": {}, "findings": [], "witnesses": [],
           "functions": 0, "retired_records": 0}
    mir_path = None
    with tempfile.TemporaryDirectory(dir=mir_dir) as td:
        mir_path = os.path.join(td, "m.mir")
        cmd = [exe, path, "--dump-gate-report", "--dump-gate-records",
               "--dump-after", mir_path]
        try:
            cp = subprocess.run(cmd, stdout=subprocess.DEVNULL,
                                stderr=subprocess.PIPE, cwd=ROOT,
                                timeout=180)
            err = cp.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            out["subclaims"] = {k: not_reconstructible(
                "TIMEOUT", "compiler did not finish in 180s")
                for k, _, _ in SUB_CLAIMS}
            return out
        rep = parse_gate(err)
        out["verdict"] = rep["verdict"]
        out["obligations"] = rep["obligations"]
        out["stats"] = rep["stats"]
        out["phase"] = rep["phase"]
        if rep["verdict"] is None:
            out["subclaims"] = {k: not_reconstructible(
                "NO_GATE_REPORT", "the fixture never reached the gate")
                for k, _, _ in SUB_CLAIMS}
            return out

        # record side, from the stderr artifact (available for every verdict)
        rec_by_fn = {}
        for r in rep["drop_records"]:
            rec_by_fn.setdefault(r["fn"], []).append(r)
        out["functions"] = len(rep["records"])

        # ---- record identity ----
        # The stderr artifact does not print the record id, so identity
        # duplication is only decidable on the MIR dump side.
        mir_funcs = []
        have_dump = os.path.exists(mir_path)
        parse_failed = False
        if have_dump:
            try:
                mir_funcs = parse_mir_dump(
                    io.open(mir_path, encoding="utf-8", errors="replace")
                    .read())
            except Exception as e:                       # noqa: BLE001
                parse_failed = True
                out["findings"].append({"code": "MIR_PARSE_FAIL",
                                        "detail": str(e)[:200]})
        mir_ok = bool(mir_funcs)
        # The compiler's monomorphized-function order is not stable across
        # runs (measured: test_mono_three_types.wtd).  Sorting here makes this
        # tool's output deterministic; the claim digests already are, because
        # each witness is bound to its function.
        mir_funcs.sort(key=lambda f: f["name"])
        # An artifact with zero functions (module-only fixtures) does not
        # provide evidence: the sub-claims hold vacuously.  That is recorded
        # as VACUOUS, never as coverage.
        mir_empty = have_dump and not parse_failed and not mir_ok
        out["vacuous"] = mir_empty

        if mir_ok:
            dup = []
            for f in mir_funcs:
                ids = {}
                for r in f["drop_records"]:
                    ids.setdefault(r["id"], []).append(r)
                for rid, rs in ids.items():
                    if len(rs) > 1:
                        dup.append({"fn": f["name"], "id": rid,
                                    "count": len(rs)})
            out["subclaims"]["OGA-DROP/record-identity"] = {
                "status": "FAIL" if dup else "PASS", "reason": "CHECKED",
                "detail": dup[:20]}
        elif mir_empty:
            out["subclaims"]["OGA-DROP/record-identity"] = {
                "status": "PASS", "reason": "VACUOUS",
                "vacuous": True,
                "detail": "the shipping MIR artifact has zero functions"}
        else:
            # stderr records carry no id token; report the honest reason.
            out["subclaims"]["OGA-DROP/record-identity"] = \
                not_reconstructible(
                    "ARTIFACT_UNAVAILABLE",
                    "the stderr record line does not print DropId; the "
                    "shipping MIR dump is written only when the gate ACCEPTs")

        # ---- sub-claim: cardinality ----
        total_recs = sum(len(v) for v in rec_by_fn.values())
        retired = sum(1 for r in rep["drop_records"]
                      if r["retired"] != "None")
        out["retired_records"] = retired
        live = total_recs - retired
        sites = rep["stats"].get("drop_sites_checked")
        if sites is None:
            out["subclaims"]["OGA-DROP/schedule-emission-cardinality"] = \
                not_reconstructible("NO_STATS", "GATE-STATS absent")
        else:
            ok = (live == sites)
            out["subclaims"]["OGA-DROP/schedule-emission-cardinality"] = {
                "status": "PASS" if ok else "FAIL", "reason": "CHECKED",
                "detail": {"live_records": live, "sites_checked": sites,
                           "retired": retired}}
            if not ok:
                out["findings"].append({
                    "code": "CARDINALITY_MISMATCH", "severity": "high",
                    "detail": {"live_records": live, "sites_checked": sites,
                               "retired": retired, "records": total_recs}})

        # closed: cross-check the two record artifacts when both exist
        if mir_ok:
            out["artifact_crosscheck"] = {
                "mir_records": sum(len(f["drop_records"])
                                   for f in mir_funcs),
                "stderr_records": total_recs,
                "mir_sites": sum(len(f["sites"]) for f in mir_funcs),
                "stats_sites": sites,
            }
            if sum(len(f["drop_records"]) for f in mir_funcs) != total_recs:
                out["findings"].append({
                    "code": "ARTIFACT_DISAGREE", "severity": "high",
                    "detail": out["artifact_crosscheck"]})
            if sum(len(f["sites"]) for f in mir_funcs) != sites:
                out["findings"].append({
                    "code": "SITE_COUNT_DISAGREE", "severity": "high",
                    "detail": out["artifact_crosscheck"]})

        # ---- sub-claim: 1:1 schedule/emission ----
        if mir_empty:
            out["subclaims"]["OGA-DROP/schedule-emission-1to1"] = {
                "status": "PASS", "reason": "VACUOUS", "vacuous": True,
                "detail": "the shipping MIR artifact has zero functions"}
        elif not mir_ok:
            out["subclaims"]["OGA-DROP/schedule-emission-1to1"] = \
                not_reconstructible(
                    "ARTIFACT_UNAVAILABLE",
                    "the emitted side (Instruction::Drop) is only present in "
                    "the --dump-after artifact, written only on Accept")
        else:
            gaps = []
            loc_mismatch = []
            for f in mir_funcs:
                by_id_emit = {}
                for s in f["sites"]:
                    by_id_emit.setdefault(s["id"], []).append(s)
                by_id_rec = {}
                for r in f["drop_records"]:
                    if r["retired"] is not None and r["retired"] != "None":
                        continue
                    by_id_rec.setdefault(r["id"], []).append(r)
                for rid, ss in by_id_emit.items():
                    rs = by_id_rec.get(rid, [])
                    for s in ss:
                        if not any(r["place"] == s["place"] for r in rs):
                            gaps.append({"fn": f["name"],
                                         "kind": "emitted-unserved",
                                         "id": rid, "place": s["place"],
                                         "block": s["block"],
                                         "stmt": s["stmt"]})
                for rid, rs in by_id_rec.items():
                    ss = by_id_emit.get(rid, [])
                    for r in rs:
                        if not any(s["place"] == r["place"] for s in ss):
                            gaps.append({"fn": f["name"],
                                         "kind": "record-orphan",
                                         "id": rid, "place": r["place"]})
                for rid, ss in by_id_emit.items():
                    if len(ss) > 1:
                        gaps.append({"fn": f["name"],
                                     "kind": "emit-id-reuse", "id": rid,
                                     "count": len(ss)})
                for rid, rs in by_id_rec.items():
                    if len(rs) > 1:
                        gaps.append({"fn": f["name"],
                                     "kind": "record-id-reuse", "id": rid,
                                     "count": len(rs)})
                # informational: the record location should point at an
                # emitted Drop of the same identity (the gate matches on
                # identity+place; location is a cross-check only, never a
                # contract failure)
                for rid, rs in by_id_rec.items():
                    for r in rs:
                        loc = r["location"].get("f", {})
                        matches = [(s["block"], s["stmt"])
                                   for s in by_id_emit.get(rid, [])
                                   if s["place"] == r["place"]]
                        if matches and (loc.get("block"),
                                        loc.get("statement")) not in matches:
                            loc_mismatch.append(
                                {"fn": f["name"], "id": rid,
                                 "record": [loc.get("block"),
                                            loc.get("statement")],
                                 "emitted": matches[:4]})
                # location sanity against the block table (non-retired only:
                # a retired site's block was legitimately removed, and its
                # statement is the usize::MAX sentinel)
                blk = {b["id"]: b["self_stmts"] for b in f["blocks"]}
                for r in f["drop_records"]:
                    if r["retired"] not in (None, "None"):
                        continue
                    loc = r["location"].get("f", {})
                    b, st = loc.get("block"), loc.get("statement")
                    if st == 18446744073709551615:
                        continue
                    if b not in blk or not isinstance(st, int) or \
                            st >= blk[b]:
                        gaps.append({"fn": f["name"],
                                     "kind": "location-out-of-range",
                                     "id": r["id"], "block": b, "stmt": st})

            out["subclaims"]["OGA-DROP/schedule-emission-1to1"] = {
                "status": "FAIL" if gaps else "PASS", "reason": "CHECKED",
                "detail": gaps[:20], "gap_count": len(gaps),
                "location_mismatches": loc_mismatch[:20],
                "location_mismatch_count": len(loc_mismatch)}
            if gaps:
                out["findings"].append({
                    "code": "ONE_TO_ONE_GAP", "severity": "high",
                    "detail": gaps[:20]})

            # ---- witness candidates (Phase 0: never admissible) ----
            for f in mir_funcs:
                live_recs = [r for r in f["drop_records"]
                             if r["retired"] in (None, "None")]
                payload = {
                    "function": f["name"],
                    "records": sorted(
                        [{"id": r["id"], "place": r["place"],
                          "location": r["location"], "ty": r["ty"],
                          "retired": r["retired"]} for r in live_recs],
                        key=lambda x: (x["id"], x["place"])),
                    "sites": sorted(
                        [{"id": s["id"], "place": s["place"],
                          "block": s["block"], "stmt": s["stmt"]}
                         for s in f["sites"]],
                        key=lambda x: (x["id"], x["place"], x["block"],
                                       x["stmt"])),
                }
                ctx = digest({"obligation": "OGA-DROP",
                              "sub_claim": "OGA-DROP/schedule-emission-1to1",
                              "scope": "PROGRAM", "payload": payload})
                w = {
                    "schema": "ao-witness/1",
                    "kind": "W1",
                    "claim": {
                        "obligation": "OGA-DROP",
                        "sub_claim": "OGA-DROP/schedule-emission-1to1",
                        "subject": {"function": f["name"]},
                        "context_digest": ctx,
                        "context_scope": "PROGRAM",
                    },
                    "payload": payload,
                    "producer": {"class": "TOOL", "id": TOOL_ID,
                                 "build": BUILD_DIGEST},
                    "checks": [{"checker": TOOL_ID + "/w1a",
                                "checker_digest": CHECKER_DIGEST,
                                "result": "PASS" if not gaps else "FAIL",
                                "detail_digest": digest(gaps[:20])}],
                    "oracle": {"name": "cardinality-crosscheck@0.1.0",
                               "independence": "I1",
                               "result": "INSUFFICIENT"},
                    "admissible": False,
                    "inadmissible_reason": "NO_ORACLE_I3",
                    "limits": [
                        "static only: no execution was observed",
                        "artifact: shipping MIR after the pass pipeline",
                        "does not prove exactly-once on any path (DBLFREE)",
                        "does not prove the drop executes (B-3)",
                    ],
                }
                out["witnesses"].append({"fn": f["name"],
                                         "digest": digest(w),
                                         "witness": w})
        # reconcile with the reported obligation status
        drop_status = rep["obligations"].get("OGA-DROP")
        out["reported_drop_status"] = drop_status
        bad = [k for k, v in out["subclaims"].items()
               if v["status"] == "FAIL"]
        out["agreement"] = {
            "reported": drop_status,
            "reconstructed_any_fail": bool(bad),
            "finding": (drop_status == "Satisfied" and bool(bad)),
        }
        if out["agreement"]["finding"]:
            out["findings"].append({
                "code": "SATISFIED_BUT_SHADOW_FAIL", "severity": "high",
                "detail": {"subclaims": bad, "reported": drop_status}})
        return out


# --------------------------------------------------------------------------
# corpus + main
# --------------------------------------------------------------------------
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


GATE_LINE_PREFIXES = ("[GATE-REPORT]", "[GATE-OBL]", "[GATE-DIAG]",
                      "[GATE-INFO]", "[GATE-STATS]")


def _gate_lines(stderr_text):
    out = []
    for ln in stderr_text.splitlines():
        s = ln.strip()
        if s.startswith(GATE_LINE_PREFIXES):
            out.append(s)
    return out


def n1_fixture(exe, path, mir_dir):
    """N1/N2: the shadow artifacts must not change any pre-existing gate line
    or the exit code."""
    rel = os.path.relpath(path, ROOT)
    res = {"file": rel, "same_lines": False, "same_exit": False,
           "a_lines": 0, "b_lines": 0, "first_diff": None,
           "exit_a": None, "exit_b": None}
    with tempfile.TemporaryDirectory(dir=mir_dir) as td:
        mir = os.path.join(td, "m.mir")
        try:
            a = subprocess.run([exe, path, "--dump-gate-report"],
                               stdout=subprocess.DEVNULL,
                               stderr=subprocess.PIPE, cwd=ROOT, timeout=180)
            b = subprocess.run([exe, path, "--dump-gate-report",
                                "--dump-gate-records", "--dump-after", mir],
                               stdout=subprocess.DEVNULL,
                               stderr=subprocess.PIPE, cwd=ROOT, timeout=180)
        except subprocess.TimeoutExpired:
            res["first_diff"] = "TIMEOUT"
            return res
        la = _gate_lines(a.stderr.decode("utf-8", "replace"))
        lb = _gate_lines(b.stderr.decode("utf-8", "replace"))
        res["a_lines"], res["b_lines"] = len(la), len(lb)
        res["same_lines"] = (la == lb)
        res["exit_a"], res["exit_b"] = a.returncode, b.returncode
        res["same_exit"] = (a.returncode == b.returncode)
        if not res["same_lines"]:
            for i in range(max(len(la), len(lb))):
                x = la[i] if i < len(la) else "<absent>"
                y = lb[i] if i < len(lb) else "<absent>"
                if x != y:
                    res["first_diff"] = {"index": i, "a": x[:300],
                                         "b": y[:300]}
                    break
    return res


def run_n1(exe, args):
    mir_dir = os.path.join(args.out, "mir")
    os.makedirs(mir_dir, exist_ok=True)
    fs = corpus(args.extras)
    if args.only:
        fs = [p for p in fs if args.only in p]
    if args.limit:
        fs = fs[:args.limit]
    print("N1 fixtures=%d" % len(fs), flush=True)
    res = []

    def one(p):
        return n1_fixture(exe, p, mir_dir)

    with cf.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for r in ex.map(one, fs):
            res.append(r)
    res.sort(key=lambda r: r["file"])
    bad = [r for r in res if not r["same_lines"] or not r["same_exit"]]
    summary = {"test": "N1/N2", "fixtures": len(res),
               "reached_gate": sum(1 for r in res if r["a_lines"]),
               "line_diffs": sum(1 for r in res if not r["same_lines"]),
               "exit_diffs": sum(1 for r in res if not r["same_exit"]),
               "mismatches": bad[:50]}
    with io.open(os.path.join(args.out, "n1.json"), "w", encoding="ascii",
                 newline="\n") as fh:
        fh.write(json.dumps({"summary": summary, "rows": res},
                            indent=1, sort_keys=True) + "\n")
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--only", default=None,
                    help="substring filter on the fixture path")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--keep-mir", action="store_true")
    ap.add_argument("--mode", choices=("shadow", "n1"), default="shadow")
    ap.add_argument("--extras", default=None,
                    help="optional extra directory of .sha/.wtd fixtures")
    args = ap.parse_args()

    exe = os.path.abspath(args.exe)
    os.makedirs(args.out, exist_ok=True)
    if args.mode == "n1":
        return run_n1(exe, args)
    mir_dir = os.path.join(args.out, "mir")
    os.makedirs(mir_dir, exist_ok=True)
    global BUILD_DIGEST, CHECKER_DIGEST
    BUILD_DIGEST = digest(io.open(exe, "rb").read())
    CHECKER_DIGEST = digest(io.open(os.path.abspath(__file__), "rb").read())

    fs = corpus(args.extras)
    if args.only:
        fs = [p for p in fs if args.only in p]
    if args.limit:
        fs = fs[:args.limit]
    print("fixtures=%d exe=%s" % (len(fs), exe), flush=True)
    t0 = time.time()
    res = []

    def one(p):
        return check_fixture(exe, p, mir_dir, args.keep_mir)

    with cf.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        futs = {ex.submit(one, p): p for p in fs}
        for i, fu in enumerate(cf.as_completed(futs), 1):
            try:
                res.append(fu.result())
            except Exception as e:                       # noqa: BLE001
                res.append({"file": os.path.relpath(futs[fu], ROOT),
                            "error": repr(e)[:300]})
            if i % 25 == 0:
                print("  %d/%d %.0fs" % (i, len(fs), time.time() - t0),
                      flush=True)

    res.sort(key=lambda r: r["file"])
    with io.open(os.path.join(args.out, "shadow0.json"), "w",
                 encoding="ascii", newline="\n") as fh:
        fh.write(canon({"tool": TOOL_ID, "build": BUILD_DIGEST,
                        "checker": CHECKER_DIGEST,
                        "fixtures": res}))

    # aggregate
    agg = {k: {"PASS": 0, "FAIL": 0, "NOT_RECONSTRUCTIBLE": 0}
           for k, _, _ in SUB_CLAIMS}
    reasons = {}
    findings = {}
    reached = 0
    verdicts = {}
    agree_rows = []
    for r in res:
        if "error" in r:
            findings["TOOL_ERROR"] = findings.get("TOOL_ERROR", 0) + 1
            continue
        if r.get("verdict") is None:
            findings["NO_GATE_REPORT"] = findings.get("NO_GATE_REPORT", 0) + 1
            continue
        reached += 1
        verdicts[r["verdict"]] = verdicts.get(r["verdict"], 0) + 1
        for k, v in r.get("subclaims", {}).items():
            agg[k][v["status"]] += 1
            if v["status"] == "NOT_RECONSTRUCTIBLE":
                key = k + " :: " + str(v.get("reason"))
                reasons[key] = reasons.get(key, 0) + 1
        for f in r.get("findings", []):
            findings[f["code"]] = findings.get(f["code"], 0) + 1
        agg_agree = r.get("agreement", {})
        agree_rows.append((r["file"], r.get("reported_drop_status"),
                           agg_agree.get("reconstructed_any_fail")))

    summary = {
        "tool": TOOL_ID,
        "build": BUILD_DIGEST,
        "fixtures_total": len(fs),
        "reached_gate": reached,
        "verdicts": verdicts,
        "subclaim_counts": agg,
        "not_reconstructible_reasons": reasons,
        "finding_counts": findings,
        "satisfied_but_shadow_fail": [
            f for f, st, bad in agree_rows if st == "Satisfied" and bad],
        "reported_satisfied": sum(1 for _, st, _ in agree_rows
                                  if st == "Satisfied"),
    }
    with io.open(os.path.join(args.out, "summary.json"), "w",
                 encoding="ascii", newline="\n") as fh:
        fh.write(json.dumps(summary, indent=2, sort_keys=True) + "\n")

    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
