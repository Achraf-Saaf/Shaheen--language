import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        // Was the local ever written (a value exists to destroy)?
        let written = mir.blocks.iter().any(|block| {'''
# actual text differs; locate the `let written` assignment generically
start = text.find('        let written = mir.blocks.iter().any(|block| {')
if start < 0:
    start = text.find('        let written = mir')
if start < 0:
    print('ABORT written not found')
    sys.exit(2)

new_block = '''        let written = mir.blocks.iter().any(|block| {'''
text = text[:start] + new_block + text[start + len(new_block):]

# insert a debug write right after the candidates check
old2 = '''        if written {
            candidates.push(local);
        }'''
new2 = '''        if std::env::var_os("SHAHIN_CAND_DBG").is_some() {
            let mut t = std::fs::read_to_string("cand_dbg.txt").unwrap_or_default();
            t.push_str(&format!(
                "fn={:?} local={} ty={} needs={} written={} scheduled={}\\n",
                mir.name,
                local,
                declaration.ty.0,
                needs_drop(&declaration.ty, semantic),
                written,
                scheduled.contains(&local)
            ));
            std::fs::write("cand_dbg.txt", t).ok();
        }
        if written {
            candidates.push(local);
        }'''
if text.count(old2) != 1:
    print('ABORT cand', text.count(old2))
    sys.exit(2)
text = text.replace(old2, new2)
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
