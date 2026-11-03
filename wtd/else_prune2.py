import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old3 = '''                } else if !escape_pruned.contains(&drop_loc) {
                    new_instructions.push(instr.clone());
                }
'''
new3 = '''                } else {
                    // A drop this pass decided not to schedule (a scope-exit
                    // destruction of a value the path never initialized) is
                    // removed here, just like a `Dead` style.
                    let pruned = matches!(instr, Instruction::Drop(_, _))
                        && escape_pruned.contains(&Location {
                            block: block.id,
                            statement: stmt_idx,
                        });
                    if !pruned {
                        new_instructions.push(instr.clone());
                    }
                }
'''
if text.count(old3) != 1:
    print('ABORT c', text.count(old3))
    sys.exit(2)
text = text.replace(old3, new3)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
