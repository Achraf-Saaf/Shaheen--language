import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''                } else {
                    new_instructions.push(instr.clone());
                }

                let emitted = new_instructions.len() > new_idx;'''
new = '''                } else {
                    // An instruction this pass decided not to schedule (a
                    // scope-exit destruction whose value the path never
                    // initialized) is not emitted. `Dead` removed the drop.
                    if !escape_pruned.contains(&drop_loc) {
                        new_instructions.push(instr.clone());
                    }
                }

                let emitted = new_instructions.len() > new_idx;'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
