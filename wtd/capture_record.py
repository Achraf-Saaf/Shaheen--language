import sys

PATH = 'src/ast_to_mir.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old_anchor = '''                                // The capture borrow is a genuine borrow record of
                                // the call site: without it the gate reports the
                                // instruction as having no canonical provenance.
                                self.register_borrow(
                                    mir,
                                    borrow_kind,
                                    place.clone(),
                                    borrow_block,
                                    0,
                                    Some(&call.span),
                                );
'''
if text.count(old_anchor) != 1:
    print('ABORT: capture registration not found', text.count(old_anchor))
    sys.exit(2)
text = text.replace(old_anchor, '')

# Register the capture borrow ONE STEP EARLIER, through a span the fact
# materializer records for the capture name itself.
tail = '''                                args.push(Operand::Copy(ref_type, Place::local_only(ref_local)));'''
new_tail = '''                                self.register_borrow(
                                    mir,
                                    borrow_kind,
                                    Place::local_only(local_id),
                                    borrow_block,
                                    0,
                                    Some(call.span),
                                );

                                args.push(Operand::Copy(ref_type, Place::local_only(ref_local)));'''
if text.count(tail) != 1:
    print('ABORT: capture tail not found', text.count(tail))
    sys.exit(2)
text = text.replace(tail, new_tail)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('patched')
