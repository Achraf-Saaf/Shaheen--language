import sys

AST = 'src/ast_to_mir.rs'
NLL = 'src/nll.rs'

# 1. remove the misplaced helper text from ast_to_mir.rs
raw = open(AST, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')
start = text.find('/// A plain `dest = source` copy/move (no aggregate rebuild, no arithmetic).')
if start < 0:
    print('ABORT: misplaced helper not found')
    sys.exit(2)
end = text.find('\n}\n', text.find('/// Does `rvalue` read `local` anywhere', start))
end = text.find('\n}\n', end + 1) + 3
removed = text[start:end]
text = text[:start] + text[end:]
out = text.replace('\n', '\r\n') if crlf else text
open(AST, 'w', encoding='utf-8', newline='').write(out)
print('removed', len(removed), 'chars from ast_to_mir')

# 2. append them to nll.rs
helper = '''
/// A plain `dest = source` copy/move (no aggregate rebuild, no arithmetic).
fn rvalue_is_plain_use(rvalue: &Rvalue) -> bool {
    matches!(rvalue, Rvalue::Use(_, _) | Rvalue::FieldAccess { .. })
}

/// Does `rvalue` read `local` anywhere (any operand, including moves)?
fn rvalue_reads(rvalue: &Rvalue, local: LocalId) -> bool {
    let reads = |op: &Operand| {
        matches!(op, Operand::Copy(_, p) | Operand::Move(_, p) if p.local() == local)
    };
    match rvalue {
        Rvalue::Use(_, op) => reads(op),
        Rvalue::BinaryOp(_, _, a, b) => reads(a) || reads(b),
        Rvalue::UnaryOp(_, _, a) => reads(a),
        Rvalue::Cast(_, op, _) => reads(op),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => place.local() == local,
        Rvalue::FieldAccess { object, .. } => reads(object),
        Rvalue::StructConstruct { fields, .. } => fields.iter().any(|(_, op)| reads(op)),
        Rvalue::VirtualCall { args, .. } => args.iter().any(|op| reads(op)),
    }
}
'''
raw = open(NLL, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')
if 'fn rvalue_reads' not in text:
    text = text.rstrip('\n') + '\n' + helper
out = text.replace('\n', '\r\n') if crlf else text
open(NLL, 'w', encoding='utf-8', newline='').write(out)
print('appended helpers to nll.rs')
