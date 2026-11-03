p = 'src/borrow_check.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''        Instruction::Drop(place, _) => {
            // A projected drop destroys ONE field: a borrow of the same struct
            // that only overlaps through the ROOT is still held, exactly as the
            // drop-point check treats it (`borrow_place_conflicts` is consulted
            // there and skips it). Only a whole-place drop, or a drop of the
            // borrowed place itself, ends the borrow.
            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            if same_place || whole_root {
                holders.clear();
            }
        }'''
new = '''        Instruction::Drop(place, _) => {
            // A destruction ends the borrow when it destroys the borrowed place,
            // the whole root that holds it, or any projection that overlaps it.
            // A NON-overlapping field of the same struct leaves the borrow
            // alive, which is exactly what the drop-point check decides
            // (`borrow_place_conflicts`), so both sides agree by construction.
            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            let overlapping = place.local() == borrow.place.local()
                && crate::polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind);
            if same_place || whole_root || overlapping {
                holders.clear();
            }
        }'''
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('ok')
