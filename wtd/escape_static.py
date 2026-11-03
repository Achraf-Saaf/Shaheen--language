import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        // (2c) A point no edge reached during the walk: the local may already
        // be moved out there, so the destruction is conditional, never outright.'''
new = '''        // (2b) A site the escape pass scheduled after the last read is a real
        // end-of-scope destruction: the value was live there by construction, so
        // an unvisited point must NOT downgrade it to conditional (which no
        // carrier can express for a whole local).
        if self.escape_sites.contains(&location) {
            return DropStyle::Static;
        }

        // (2c) A point no edge reached during the walk: the local may already
        // be moved out there, so the destruction is conditional, never outright.'''
if text.count(old) != 1:
    print('ABORT', text.count(old))
    sys.exit(2)
text = text.replace(old, new)
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
