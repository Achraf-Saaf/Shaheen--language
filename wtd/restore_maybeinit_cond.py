import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''                    // The join is a MAY-analysis: a value that may be present
                    // on any path must still be destroyed somewhere. Pruning
                    // this site is what leaves a live value with no drop; the
                    // destruction itself is idempotent (a projected residual is
                    // kept, not re-expanded).
                    InitState::MaybeInit => {
                        // fall through: drop it
                    }'''
new = '''                    // A value that is present on some paths only is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
if text.count(old) != 1:
    print('ABORT style anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
