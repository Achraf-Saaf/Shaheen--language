import sys

PATH = 'src/borrow_check.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        Instruction::Drop(place, _) => {
            // A projected drop destroys ONE field; the borrow of another field
            // of the same struct stays alive, exactly as the drop-point check
            // treats it (`borrow_place_conflicts` is consulted there). Only a
            // whole-place drop, or a drop of the borrowed place itself, ends the
            // borrow.
            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            if same_place || whole_root {
                holders.clear();
            }
        }'''
new = '''        Instruction::Drop(place, _) => {
            // A destruction ends the borrow exactly when the drop-point check
            // would have called it a conflict. Using a narrower rule here made
            // the holder set disagree with that check (a borrow "live" through a
            // holder that had already been destroyed), which surfaced as a
            // false dangling-reference.
            if crate::polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind) {
                holders.clear();
            }
        }'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('reverted borrow root')
