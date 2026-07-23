//! IR Diff Tool — مقارنة مرحلتين من الترجمة
//!
//! الاستخدام:
//!   shahin build file.sha --diff-mir     # يظهر تغييرات MIR قبل/بعد التحسين
//!   shahin build file.sha --diff-ssa     # يظهر تغييرات SSA بعد البناء/التدمير
//!   shahin build file.sha --diff-all     # كل الفروقات

use crate::mir::MirFunction;

/// نتيجة المقارنة بين IRs
#[derive(Debug, Default)]
pub struct IrDiff {
    pub blocks_added: Vec<(usize, String)>,
    pub blocks_removed: Vec<(usize, String)>,
    pub instructions_changed: Vec<(usize, usize, String, String)>,
    pub terminators_changed: Vec<(usize, String, String)>,
    pub locals_changed: Vec<(String, String)>,
}

impl IrDiff {
    pub fn has_changes(&self) -> bool {
        !self.blocks_added.is_empty()
            || !self.blocks_removed.is_empty()
            || !self.instructions_changed.is_empty()
            || !self.terminators_changed.is_empty()
            || !self.locals_changed.is_empty()
    }

    pub fn print(&self, label_a: &str, label_b: &str) {
        if !self.has_changes() {
            println!("  ✅ لا تغييرات بين '{}' و '{}'", label_a, label_b);
            return;
        }
        println!("  ── Diff: {} → {} ──", label_a, label_b);
        for (id, name) in &self.blocks_added {
            println!("    + Block {} ({} new)", id, name);
        }
        for (id, name) in &self.blocks_removed {
            println!("    - Block {} ({})", id, name);
        }
        for (b, i, old, new) in &self.instructions_changed {
            println!("    ~ B{}:{}: {} → {}", b, i, old, new);
        }
        for (b, old, new) in &self.terminators_changed {
            println!("    ~ B{} terminator: {} → {}", b, old, new);
        }
    }
}

/// مقارنة two MirFunctions وإرجاع الفروقات
pub fn diff_mir_functions(before: &MirFunction, after: &MirFunction, _name: &str) -> IrDiff {
    let mut diff = IrDiff::default();

    let b_blocks = &before.blocks;
    let a_blocks = &after.blocks;

    // مقارنة عدد الـ blocks
    if a_blocks.len() > b_blocks.len() {
        for i in b_blocks.len()..a_blocks.len() {
            if let Some(block) = a_blocks.get(i) {
                let term_desc = format!("{:?}", block.terminator);
                diff.blocks_added.push((i, term_desc));
            }
        }
    } else if b_blocks.len() > a_blocks.len() {
        for i in a_blocks.len()..b_blocks.len() {
            if let Some(block) = b_blocks.get(i) {
                let term_desc = format!("{:?}", block.terminator);
                diff.blocks_removed.push((i, term_desc));
            }
        }
    }

    // مقارنة التعليمات في كل block
    let min_blocks = b_blocks.len().min(a_blocks.len());
    for bi in 0..min_blocks {
        let b_instrs = &b_blocks[bi].instructions;
        let a_instrs = &a_blocks[bi].instructions;
        let min_instrs = b_instrs.len().min(a_instrs.len());

        for ii in 0..min_instrs {
            let b_str = format!("{:?}", b_instrs[ii]);
            let a_str = format!("{:?}", a_instrs[ii]);
            if b_str != a_str {
                diff.instructions_changed.push((bi, ii, b_str, a_str));
            }
        }

        // مقارنة الـ terminators
        let b_term = format!("{:?}", b_blocks[bi].terminator);
        let a_term = format!("{:?}", a_blocks[bi].terminator);
        if b_term != a_term {
            diff.terminators_changed.push((bi, b_term, a_term));
        }
    }

    diff
}

/// مقارنة جميع الدوال بين مرحلتين
pub fn diff_mir_pipeline(
    before: &[MirFunction],
    after: &[MirFunction],
) -> Vec<(String, IrDiff)> {
    let mut results = Vec::new();
    let total = before.len().max(after.len());
    for i in 0..total {
        let name = before
            .get(i)
            .and_then(|f| f.name.clone())
            .or_else(|| after.get(i).and_then(|f| f.name.clone()))
            .unwrap_or_else(|| format!("<func_{}>", i));
        let b = before.get(i).cloned().unwrap_or_default();
        let a = after.get(i).cloned().unwrap_or_default();
        let diff = diff_mir_functions(&b, &a, &name);
        results.push((name, diff));
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::*;

    #[test]
    fn test_diff_no_changes() {
        let mut f = MirFunction::new();
        f.name = Some("test".to_string());
        let entry = f.add_block();
        f.entry = entry;
        if let Some(b) = f.blocks.get_mut(entry) {
            b.terminator = Terminator::Return { value: None };
        }
        let diff = diff_mir_functions(&f, &f, "test");
        assert!(!diff.has_changes());
    }

    #[test]
    fn test_diff_block_added() {
        let mut before = MirFunction::new();
        before.name = Some("test".to_string());
        let e = before.add_block();
        before.entry = e;
        if let Some(b) = before.blocks.get_mut(e) {
            b.terminator = Terminator::Return { value: None };
        }

        let mut after = before.clone();
        let b1 = after.add_block();
        if let Some(b) = after.blocks.get_mut(b1) {
            b.terminator = Terminator::Goto(e);
        }

        let diff = diff_mir_functions(&before, &after, "test");
        assert!(diff.has_changes());
        assert_eq!(diff.blocks_added.len(), 1);
    }

    #[test]
    fn test_diff_instruction_changed() {
        let mut before = MirFunction::new();
        before.name = Some("test".to_string());
        before.add_local(TypeId(1), Mutability::Immutable, None);
        let e = before.add_block();
        before.entry = e;
        if let Some(b) = before.blocks.get_mut(e) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Return { value: None };
        }

        let mut after = before.clone();
        if let Some(b) = after.blocks.get_mut(e) {
            b.instructions[0] = Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            );
        }

        let diff = diff_mir_functions(&before, &after, "test");
        assert!(diff.has_changes());
        assert_eq!(diff.instructions_changed.len(), 1);
    }
}
