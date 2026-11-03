# -*- coding: utf-8 -*-
import io, re, json

src = io.open(r"A:\wtd\wtd\src\lexer.rs", encoding="utf-8").read().splitlines()
pat = re.compile(r'keywords\.insert\("(.*?)",\s*(.*?)(?:\)\s*;)\s*(?://(.*))?$')
out = []
for i, line in enumerate(src, 1):
    m = pat.search(line)
    if m:
        key, toks, comment = m.group(1), m.group(2).strip(), (m.group(3) or "").strip()
        tv = re.match(r'Token::(\w+)', toks)
        variant = tv.group(1) if tv else toks
        payload = None
        pm = re.search(r'Token::Type\("(.*?)"', toks)
        if pm:
            payload = pm.group(1)
        out.append({
            "line": i,
            "key": key,
            "key_esc": key.encode('unicode_escape').decode(),
            "codepoints": " ".join("U+%04X" % ord(c) for c in key),
            "variant": variant,
            "variant_raw": toks,
            "payload": payload,
            "comment": comment,
        })
json.dump(out, io.open("keywords_extract.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print("extracted", len(out))
