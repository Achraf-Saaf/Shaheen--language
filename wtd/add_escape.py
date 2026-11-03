import sys

PATH = 'src/ast_to_mir.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''            // Insert automatic Drop instructions at the last use of each variable
            nll::insert_automatic_drops(func, self.semantic);
'''
new = '''            // Insert automatic Drop instructions at the last use of each variable
            nll::insert_automatic_drops(func, self.semantic);

            // Schedule destruction for values written into a parent local from
            // a guarded scope (the last-use walk cannot see those paths).
            // Elaboration prunes the site on any path that did not initialize it.
            nll::insert_escape_drops(func, self.semantic);
'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
