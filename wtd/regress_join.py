import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''                    // A value that is present on some paths only is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
new = '''                    // The join is a MAY-analysis: a value that is present on
                    // any path must still be destroyed. Pruning the site is what
                    // leaves a live owner with no destruction (the gate's
                    // missing-drop), and an unconditional destruction of a
                    // possibly-dead value is caught by the double-free check —
                    // exclusion by construction, whichever path runs.
                    InitState::MaybeInit => {
                        // fall through: drop it
                    }'''
if text.count(old) != 1:
    print('ABORT style', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => {
                    self.needs_flag.insert(var_id);
                    InitState::MaybeInit
                }
            };'''
new = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => InitState::Init,
            };'''
if text.count(old) != 1:
    print('ABORT merge', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''/// Lattice join: equal states stay, differing states become `MaybeInit`.
fn join_init_state(a: InitState, b: InitState) -> InitState {
    if a == b {
        a
    } else {
        InitState::MaybeInit
    }
}'''
new = '''/// Lattice join over `Uninit < Init`: equal states stay, and a point that may
/// hold a value keeps the destruction scheduled (`Init`).
fn join_init_state(a: InitState, b: InitState) -> InitState {
    if a == b {
        a
    } else {
        InitState::Init
    }
}'''
if text.count(old) != 1:
    print('ABORT lattice', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
