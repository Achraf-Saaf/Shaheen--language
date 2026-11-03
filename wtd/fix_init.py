import re
import sys

targets = {
    'src/alias_analysis.rs': [118, 165],
    'src/mir_canonicalize.rs': [770],
    'src/mir_cfg.rs': [435],
    'src/ownership_gate.rs': [8714],
}

for path, lines in targets.items():
    s = open(path, encoding='utf-8', newline='').read()
    crlf = '\r\n' in s
    text = s.replace('\r\n', '\n')
    ls = text.split('\n')
    for ln in lines:
        # find the MirFunction { ... } initializer near this line
        for i in range(ln - 1, min(len(ls), ln + 80)):
            if re.search(r'\bMirFunction\s*\{', ls[i]):
                indent = re.match(r'\s*', ls[i]).group(0) + '    '
                ls.insert(i + 1, indent + 'escape_drop_sites: Default::default(),')
                break
        else:
            print('NOT FOUND initializer for', path, ln)
    text = '\n'.join(ls)
    out = text.replace('\n', '\r\n') if crlf else text
    open(path, 'w', encoding='utf-8', newline='').write(out)
    print('patched', path)
