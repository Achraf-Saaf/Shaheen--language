import difflib

orig = open('src/semantic_arena.rs', encoding='utf-8', newline='').read()
exact = open('semantic_arena_head_exact.tmp.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')

ol = orig.split('\n')
el = exact.split('\n')

sm = difflib.SequenceMatcher(None, ol, el, autojunk=False)
out = el[:]
ops = [o for o in sm.get_opcodes() if o[0] != 'equal']
for tag, i1, i2, e1, e2 in reversed(ops):
    out[e1:e2] = ol[i1:i2]
recovered = '\n'.join(out)
open('semantic_arena.recovered.rs', 'w', encoding='utf-8', newline='').write(recovered)

# verification: recovered must reconstruct the exact version when pure-inserted
# lines are dropped. A pure insertion is an orig block whose lines are absent
# from the exact side; identify those by re-running against the reconstructed.
sm2 = difflib.SequenceMatcher(None, out, el, autojunk=False)
pure_ins = []
with open('recover_verify.txt', 'w', encoding='utf-8') as f:
    for tag, i1, i2, e1, e2 in sm2.get_opcodes():
        if tag == 'equal':
            continue
        f.write(f'{tag} out {i1+1}-{i2} ({i2-i1}) exact {e1+1}-{e2} ({e2-e1})\n')
        if e2 == e1:
            pure_ins.append((i1, i2))
        else:
            f.write('  !!! NON-INSERT DEVIATION\n')
            for k in range(i1, min(i2, i1 + 5)):
                f.write(f'   O: {out[k]!r}\n')
            for k in range(e1, min(e2, e1 + 5)):
                f.write(f'   E: {el[k]!r}\n')
print('pure insertions', len(pure_ins))

# clean = drop pure-inserted blocks; must equal exact
clean = [ln for k, ln in enumerate(out) if not any(a <= k < b for a, b in pure_ins)]
print('clean == exact:', clean == el)
