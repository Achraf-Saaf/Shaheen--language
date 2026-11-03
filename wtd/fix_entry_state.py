import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''    /// Entry state: parameters are initialized; every other local is not, until
    /// an `Assign` initializes it on the path.
    fn entry_state(&self, mir: &MirFunction) -> PointState {
        let mut locals = HashMap::new();
        for id in 0..mir.locals.len() {
            let st = if id < mir.param_count {
                InitState::Init
            } else {
                InitState::Uninit
            };
            locals.insert(id, st);
        }'''
new = '''    /// Entry state: parameters are initialized; every other local is not, until
    /// an `Assign` initializes it on the path.
    ///
    /// `param_count` is not the only entry-initialized range. A carrier that
    /// lowers parameters without counting them (the AST carrier declares its
    /// parameter locals and leaves `param_count` at zero) would otherwise mark
    /// them `Uninit` and mis-model every move out of them. The entry block's
    /// leading `StorageLive` run names exactly the locals that are live on
    /// entry, so `max(param_count, storage-live prefix)` is used.
    fn entry_state(&self, mir: &MirFunction) -> PointState {
        let mut entry_initialized = mir.param_count;
        if let Some(entry) = mir.blocks.iter().find(|b| b.id == mir.entry) {
            let mut prefix = 0usize;
            for instr in &entry.instructions {
                match instr {
                    Instruction::StorageLive(local) => {
                        prefix = prefix.max(*local + 1);
                    }
                    // `Drop` is appended after the prefix by some carriers; it
                    // does not initialize anything.
                    Instruction::Drop(_, _) => {}
                    Instruction::Assign(..) => {}
                    _ => break,
                }
            }
            entry_initialized = entry_initialized.max(prefix);
        }
        let mut locals = HashMap::new();
        for id in 0..mir.locals.len() {
            let st = if id < entry_initialized {
                InitState::Init
            } else {
                InitState::Uninit
            };
            locals.insert(id, st);
        }'''
if text.count(old) != 1:
    print('ABORT: entry_state not found once', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('patched entry_state')
