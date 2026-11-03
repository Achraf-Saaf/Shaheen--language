# -*- coding: utf-8 -*-
import io, json

entries = json.load(io.open("keywords_extract.json", encoding="utf-8"))

def fold_char(c):
    if c in u'\u0623\u0625\u0622':  # أ إ آ
        return u'\u0627'
    if c == u'\u0629':  # ة
        return u'\u0647'
    if c == u'\u0649':  # ى
        return u'\u064A'
    if u'\u0660' <= c <= u'\u0669':  # Arabic-Indic digits
        return chr(ord(c) - 0x0660 + 0x30)
    return c

def fold(s):
    return ''.join(fold_char(c) for c in s)

out = io.open("analysis_out.txt", "w", encoding="utf-8")
def P(*a):
    print(*a, file=out)

def esc(s):
    return s.encode('unicode_escape').decode()

total = len(entries)
dk = {}
for e in entries:
    dk.setdefault(e["key"], []).append(e)
P("insert lines:", total, "| distinct key literals:", len(dk))
arabic_keys = [k for k in dk if any(u'\u0600' <= c <= u'\u06ff' for c in k)]
latin_keys = [k for k in dk if all(ord(c) < 128 for c in k)]
P("distinct arabic-script keys:", len(arabic_keys), "| distinct ascii keys:", len(latin_keys))
P("distinct token variants:", len({e['variant'] for e in entries}))
P("variants:", ", ".join(sorted({e['variant'] for e in entries})))
P("")
P("== EXACT-KEY DUPLICATES (same literal inserted twice) ==")
for k, es in dk.items():
    if len(es) > 1:
        P(esc(k), "lines", [e['line'] for e in es], "variants", {e['variant'] for e in es})
P("")
P("== DEAD KEYS (key != fold(key); unmatchable by lookup of folded input) ==")
dead = [e for e in entries if fold(e["key"]) != e["key"]]
for e in dead:
    tgt = fold(e["key"])
    hit = dk.get(tgt)
    hits = ("-> live key at lines %s (%s)" % ([x['line'] for x in hit], hit[0]['variant'])) if hit else "-> folded form NOT in table"
    P("line %d %s (fold=%s) %s %s" % (e['line'], esc(e['key']), esc(tgt), e['variant'], hits))
live = [e for e in entries if fold(e["key"]) == e["key"]]
P("live (fixed-point) keys:", len(live), "of", len(entries))
P("")
P("== COLLISION GROUPS: distinct table keys sharing one folded form ==")
grp = {}
for k in dk:
    grp.setdefault(fold(k), []).append(k)
for f, ks in sorted(grp.items(), key=lambda kv: -len(kv[1])):
    if len(ks) > 1:
        info = []
        for k in ks:
            e = dk[k][0]
            tag = "(DEAD)" if fold(k) != k else "(LIVE)"
            info.append("%s[L%d,%s,%s]" % (esc(k), e['line'], e['variant'], tag))
        variants = {dk[k][0]['variant'] for k in ks}
        flag = "  *** DIFFERENT VARIANTS ***" if len(variants) > 1 else ""
        P("fold=%s : %s%s" % (esc(f), " ; ".join(info), flag))
P("")
P("== PERSIAN ASYMMETRY: LIVE keys containing Arabic yeh U+064A or kaf U+0643 ==")
live_by_fold = {}
for e in live:
    live_by_fold[e["key"]] = e
rows = []
for k in sorted(live_by_fold):
    if u'\u064A' in k or u'\u0643' in k:
        pers = k.replace(u'\u064A', u'\u06CC').replace(u'\u0643', u'\u06A9')
        m = live_by_fold.get(pers)
        rows.append((k, live_by_fold[k]['line'], live_by_fold[k]['variant'], pers,
                     ("ACCEPT via line %d (%s)" % (m['line'], m['variant'])) if m else "REJECT -> Token::Identifier"))
for r in rows:
    P("key L%-4d %-26s (%-9s) persian %-26s : %s" % (r[1], esc(r[0]), r[2], esc(r[3]), r[4]))
P("total live keys with ي/ك:", len(rows))
acc = sum(1 for r in rows if r[4].startswith("ACCEPT"))
P("accept persian:", acc, "| reject persian:", len(rows) - acc)
P("")
P("== TABLE KEYS ALREADY CONTAINING PERSIAN ي(U+06CC)/ك(U+06A9) ==")
for k, es in dk.items():
    pcs = [c for c in k if c in u'\u06CC\u06A9']
    if pcs:
        e = es[0]
        P("L%d %s -> %s | codepoints: %s" % (e['line'], esc(k), e['variant'], " ".join("U+%04X" % ord(c) for c in k)))
P("")
P("== SPECIAL: alef-wasla U+0671 / harakat-in-key / tatweel-in-key ==")
for k, es in dk.items():
    e = es[0]
    if u'\u0671' in k:
        P("alef-wasla key: L%d %s (%s)" % (e['line'], esc(k), e['variant']))
    if any(u'\u064B' <= c <= u'\u065F' for c in k):
        P("haraka-in-key: L%d %s (%s) - reachable ONLY if user types the diacritic (read_identifier keeps haraka)" %
          (e['line'], esc(k), e['variant']))
    if u'\u0640' in k:
        P("tatweel-in-key: L%d %s (%s)" % (e['line'], esc(k), e['variant']))
P("")
P("== SYNONYM FAMILIES: variant(+payload) -> all table keys ==")
fam = {}
for e in entries:
    keyv = e['variant'] + (":"+esc(e['payload']) if e['payload'] else "")
    fam.setdefault(keyv, []).append((e['line'], e['key']))
for v, lst in sorted(fam.items(), key=lambda kv: -len(kv[1])):
    P("%-22s x%d : %s" % (v, len(lst), ", ".join("L%d:%s" % (l, esc(k)) for l, k in lst)))
out.close()
print("done", total)
