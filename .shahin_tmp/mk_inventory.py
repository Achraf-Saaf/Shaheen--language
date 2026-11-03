# -*- coding: utf-8 -*-
import io, json

DATA = json.load(io.open("keywords_extract.json", encoding="utf-8"))

def fold_char(c):
    if c in u'\u0623\u0625\u0622': return u'\u0627'
    if c == u'\u0629': return u'\u0647'
    if c == u'\u0649': return u'\u064A'
    if u'\u0660' <= c <= u'\u0669': return chr(ord(c) - 0x0660 + 0x30)
    return c

def foldstr(s):
    return ''.join(fold_char(c) for c in s)

lines = ["| L | keyword literal | codepoints | maps to | reach |", "|---|---|---|---|---|"]
for e in DATA:
    k = e["key"]
    tok = e["variant"] + (("(" + e["payload"] + ")") if e["payload"] else "")
    if foldstr(k) == k:
        reach = "LIVE"
    else:
        reach = "dead-key (folds to " + foldstr(k) + ")"
    lines.append("| %d | %s | %s | Token::%s | %s |" % (e["line"], k, e["codepoints"], tok, reach))
io.open("inventory_table.md", "w", encoding="utf-8").write("\n".join(lines) + "\n")

rep = ["| keyword (L) | token | Persian-substituted form | accept/reject |", "|---|---|---|---|---|"]
live = [e for e in DATA if foldstr(e["key"]) == e["key"]]
lb = {}
for e in live:
    lb[e["key"]] = e
for k in sorted(lb):
    if u'\u064A' in k or u'\u0643' in k:
        pers = k.replace(u'\u064A', u'\u06CC').replace(u'\u0643', u'\u06A9')
        m = lb.get(pers)
        if m:
            verdict = "ACCEPT (key L%d)" % m["line"]
        else:
            verdict = "REJECT -> Identifier"
        e = lb[k]
        rep.append("| %s (L%d) | %s | %s | %s |" % (k, e["line"], e["variant"], pers, verdict))
io.open("persian_table.md", "w", encoding="utf-8").write("\n".join(rep) + "\n")
print("ok", len(DATA), len(lb))
