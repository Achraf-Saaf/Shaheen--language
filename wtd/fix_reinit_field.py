import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''    /// Mark every whole-local source moved by `rvalue` as `Uninit`.
    fn apply_rvalue_moves(&self, st: &mut PointState, rvalue: &Rvalue) {'''
new = '''    /// Mark every whole-local source moved by `rvalue` as `Uninit`, and mark the
    /// fields an aggregate rebuilds into its destination `dest` as `Init`.
    fn apply_rvalue_moves_dest(&self, st: &mut PointState, rvalue: &Rvalue, dest: &Place) {
        self.apply_rvalue_moves(st, rvalue);
        if let Rvalue::StructConstruct {
            fields, struct_type, ..
        } = rvalue
        {
            // Building an aggregate re-creates every field it writes: a field
            // consumed earlier is present again after this statement. Without
            // this a re-initialized struct looks partially moved forever, and
            // its drop is expanded into a field the statement just rebuilt.
            if dest.is_simple() {
                for (name, _) in fields {
                    if let Some(field_idx) = self.find_field_index(struct_type, name) {
                        st.fields.insert((dest.local(), field_idx), InitState::Init);
                    }
                }
            }
        }
    }

    /// Mark every whole-local source moved by `rvalue` as `Uninit`.
    fn apply_rvalue_moves(&self, st: &mut PointState, rvalue: &Rvalue) {'''
if text.count(old) != 1:
    print('ABORT anchor A', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''                // I2: a move uninitializes exactly its place.
                self.apply_rvalue_moves(st, rvalue);'''
new = '''                // I2: a move uninitializes exactly its place; an aggregate
                // rebuild re-initializes the fields it writes.
                self.apply_rvalue_moves_dest(st, rvalue, place);'''
if text.count(old) != 1:
    print('ABORT anchor B', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
