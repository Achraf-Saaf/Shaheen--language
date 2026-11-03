p = 'src/borrow_check.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            if same_place || whole_root {
                holders.clear();
            }'''
new = '''            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            let root_overlap = place.local() == borrow.place.local()
                && crate::polonius::borrow_place_conflicts(
                    &borrow.place,
                    place,
                    borrow.kind,
                );
            if same_place || whole_root || root_overlap {
                holders.clear();
            }'''
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('ok')
