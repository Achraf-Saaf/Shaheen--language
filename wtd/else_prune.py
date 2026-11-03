import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

# 1. collect the pruned coordinates during the walk
old = '''    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {
        self.escape_sites = mir'''
new = '''    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {
        // Coordinates this pass decided to leave empty (a scope-exit
        // destruction whose value the path never initialized).
        let mut escape_pruned: std::collections::HashSet<Location> =
            std::collections::HashSet::new();
        self.escape_sites = mir'''
if text.count(old) != 1:
    print('ABORT a', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 2. record the prune where the style is computed
old = '''                    let style = self.drop_style_at(local, drop_loc);

                    match style {
                        DropStyle::Dead => {
                            // Variable is definitely moved — skip drop entirely
                        }'''
new = '''                    let style = self.drop_style_at(local, drop_loc);
                    if style == DropStyle::Dead && self.escape_sites.contains(&drop_loc) {
                        escape_pruned.insert(drop_loc);
                    }

                    match style {
                        DropStyle::Dead => {
                            // Variable is definitely moved — skip drop entirely
                        }'''
if text.count(old) != 1:
    print('ABORT b', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 3. the fallback arm honours the decision
old = '''                } else {
                    new_instructions.push(instr.clone());
                }

                let emitted = new_instructions.len() > new_idx;'''
new = '''                } else if !escape_pruned.contains(&drop_loc) {
                    new_instructions.push(instr.clone());
                }

                let emitted = new_instructions.len() > new_idx;'''
if text.count(old) != 1:
    print('ABORT c', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
