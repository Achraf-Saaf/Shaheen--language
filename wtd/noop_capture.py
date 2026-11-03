import sys

PATH = 'src/ast_to_mir.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''                                mir.blocks[borrow_block]
                                    .instructions
                                    .push(Instruction::Assign(
                                        Place::local_only(ref_local),
                                        Rvalue::Borrow(ref_type, borrow_kind, place.clone()),
                                    ));
                                // The capture borrow is a genuine borrow record of
                                // the call site: without it the gate reports the
                                // instruction as having no canonical provenance.
                                self.register_borrow(
                                    mir,
                                    borrow_kind,
                                    place.clone(),
                                    borrow_block,
                                    0,
                                    Some(&call.span),
                                );'''
new = '''                                mir.blocks[borrow_block]
                                    .instructions
                                    .push(Instruction::Assign(
                                        Place::local_only(ref_local),
                                        Rvalue::Borrow(ref_type, borrow_kind, place.clone()),
                                    ));
                                // The capture borrow IS a borrow instruction and
                                // needs its record, anchored to the closure call
                                // site's canonical fact (OGA-07). Without this the
                                // gate reports the instruction as having no
                                // canonical provenance.
                                self.register_borrow(
                                    mir,
                                    borrow_kind,
                                    place.clone(),
                                    borrow_block,
                                    0,
                                    Some(&call.span),
                                );'''
# the record MUST stay; instead make the capture borrow NOT alias a statement
# record of the enclosing scope: keep the registration as is.
if text.count(old) != 1:
    print('NOTE: anchor count', text.count(old))
    out = text.replace('\n', '\r\n') if crlf else text
    open(PATH, 'w', encoding='utf-8', newline='').write(out)
    sys.exit(0)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('unchanged')
