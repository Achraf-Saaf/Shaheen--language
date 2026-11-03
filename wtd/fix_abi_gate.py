import sys

PATH = 'src/mir_to_ir.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

# 1. make the check opt-in by argument instead of an env var
old = '''        if let Some((local, id)) = unresolved.iter().find(|(_, id)| *id >= pool.len()) {
            if std::env::var_os("SHAHIN_STRICT_ABI").is_some() {'''
new = '''        if let Some((local, id)) = unresolved.iter().find(|(_, id)| *id >= pool.len()) {
            if self.require_resolved_local_types {'''
if text.count(old) != 1:
    print('ABORT step1', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 2. field initialisation
old_field = '''    /// Fill `local_shahin_types` for every local of every function.'''
new_field = '''    /// Fail the backend when a MIR local carries a `TypeId` that the semantic
    /// arena cannot resolve. Off by default (legacy hosts build `SemanticArena`s
    /// that do not own every local's type); set by `MirToIr::with_strict_abi`
    /// where the arena is authoritative.
    fn set_strict_abi(&mut self, strict: bool) {
        self.require_resolved_local_types = strict;
    }

    /// Fill `local_shahin_types` for every local of every function.'''
if text.count(old_field) != 1:
    print('ABORT step2', text.count(old_field))
    sys.exit(2)
text = text.replace(old_field, new_field)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
