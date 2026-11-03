import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old_start = text.find('/// Lattice join: equal states stay; otherwise the LOCAL MAY HOLD A VALUE.')
old_end = text.find('/// Pointwise join of two program-point states.', old_start)
if old_start < 0 or old_end < 0:
    print('ABORT join block')
    sys.exit(2)
text = text[:old_start] + '''/// Lattice join: equal states stay, differing states become `MaybeInit`.
fn join_init_state(a: InitState, b: InitState) -> InitState {
    if a == b {
        a
    } else {
        InitState::MaybeInit
    }
}

''' + text[old_end:]

old = '''            // Same lattice rule as the CFG join: only an identical state on both
            // branches is definite; any disagreement leaves the MAY-analysis at
            // "present" so the destruction is still scheduled.
            let merged = join_init_state(then_state, else_state);
            if merged != then_state || merged != else_state {
                self.needs_flag.insert(var_id);
            }'''
new = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => {
                    self.needs_flag.insert(var_id);
                    InitState::MaybeInit
                }
            };'''
if text.count(old) != 1:
    print('ABORT merge anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''            // A field present on one branch and consumed on the other is
            // conditionally present; an absent key means "never moved here".
            let merged = if then_state == else_state {
                then_state
            } else {
                InitState::MaybeInit
            };
            self.field_init_states.insert(field_key, merged);'''
new = '''            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => InitState::MaybeInit,
            };
            self.field_init_states.insert(field_key, merged);'''
if text.count(old) != 1:
    print('ABORT field merge anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# Restore the conditional style for MaybeInit: pruning is the accepted
# fail-closed behaviour for an ambiguous whole-local (it is reported as a gap).
old = '''                    // The join is a MAY-analysis: a value that may be present
                    // on any path must still be destroyed somewhere. Pruning
                    // this site is what leaves a live value with no drop; the
                    // destruction itself is idempotent (a projected residual is
                    // kept, not re-expanded).
                    InitState::MaybeInit => {
                        // fall through: drop it
                    }'''
new = '''                    // A value that is only present on some path is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
if text.count(old) != 1:
    print('ABORT maybeinit style anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('reverted join/maybeinit')
