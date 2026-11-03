import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('/// Lattice join: equal states stay, differing states become `MaybeInit`.')
end = text.find('/// Pointwise join of two program-point states.', start)
if start < 0 or end < 0:
    print('ABORT lattice bounds')
    sys.exit(2)
text = text[:start] + '''/// Lattice join: equal states stay, differing states become `MaybeInit`.
fn join_init_state(a: InitState, b: InitState) -> InitState {
    if a == b {
        a
    } else {
        InitState::MaybeInit
    }
}

''' + text[end:]

old = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => InitState::Init,
            };'''
new = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => {
                    self.needs_flag.insert(var_id);
                    InitState::MaybeInit
                }
            };'''
if text.count(old) != 1:
    print('ABORT merge', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''                    // The join is a MAY-analysis: a value that is present on
                    // any path must still be destroyed. Pruning the site is what
                    // leaves a live owner with no destruction (the gate's
                    // missing-drop), and an unconditional destruction of a
                    // possibly-dead value is caught by the double-free check —
                    // exclusion by construction, whichever path runs.
                    InitState::MaybeInit => {
                        // fall through: drop it
                    }'''
new = '''                    // A value present on some paths only is destroyed
                    // conditionally. An unconditional destruction here would
                    // duplicate the destruction of the path that moved the value
                    // away; pruning would leave the other path leaking. The flag
                    // is the only state that keeps both paths sound, and the
                    // elaboration reports the case when no flag can express it.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
if text.count(old) != 1:
    print('ABORT style', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('reverted lattice to MaybeInit')
