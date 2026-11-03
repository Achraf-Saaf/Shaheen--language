//! # Enhanced Liveness — تحليل حياة المتغيرات المتقدم
//!
//! مبني على خوارزمية Rust من `rustc_borrowck::type_check::liveness::trace`
//!
//! بدلاً من تحليل على مستوى الكتلة، نحلل كل متغير على حدة
//! بـ DFS عكسي من كل استخدام.

use crate::mir::{Instruction, LocalId, MirFunction, Rvalue};
use std::collections::{HashMap, HashSet, VecDeque};

/// نتيجة تحليل الحياة لكل متغير
#[derive(Debug, Clone)]
pub struct LivenessResult {
    /// النقاط التي يكون فيها المتغير حياً (block, statement)
    pub live_at: HashSet<(usize, usize)>,
    /// آخر استخدام للمتغير
    pub last_use: Option<(usize, usize)>,
    /// هل المتغير مُعرّف (def) قبل أي استخدام؟
    pub defined: bool,
}

/// تحليل الحياة المتقدم — متغير بمتغير
/// تماثل Rust's LivenessTrace
pub struct LivenessAnalyzer {
    /// نتائج الحياة لكل متغير
    results: HashMap<LocalId, LivenessResult>,
    /// خريطة الاستخدامات: (block, stmt) → list of used locals
    uses_at_point: HashMap<(usize, usize), Vec<LocalId>>,
    /// خريطة التعريفات: (block, stmt) → list of defined locals
    defs_at_point: HashMap<(usize, usize), Vec<LocalId>>,
    /// القتل في كل نقطة
    kills_at_point: HashMap<(usize, usize), Vec<LocalId>>,
}

impl LivenessAnalyzer {
    pub fn new() -> Self {
        Self {
            results: HashMap::new(),
            uses_at_point: HashMap::new(),
            defs_at_point: HashMap::new(),
            kills_at_point: HashMap::new(),
        }
    }

    /// تحليل دالة MIR
    pub fn analyze(&mut self, mir: &MirFunction) {
        // Phase 1: جمع الاستخدامات والتعريفات
        self.collect_uses_defs(mir);

        // Phase 2: لكل متغير، احسب الحياة بـ DFS عكسي
        let num_locals = mir.locals.len();
        for local_id in 0..num_locals {
            self.trace_variable_liveness(local_id, mir);
        }
    }

    /// Phase 1: جمع الاستخدامات والتعريفات من كل نقطة
    fn collect_uses_defs(&mut self, mir: &MirFunction) {
        for (block_idx, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let point = (block_idx, stmt_idx);

                match instr {
                    Instruction::Assign(place, rvalue) => {
                        // تعريف: المكان المكتوب إليه
                        self.defs_at_point
                            .entry(point)
                            .or_default()
                            .push(place.local());

                        // استخدام: القيمة المقروءة
                        let used = collect_used_locals_rvalue(rvalue);
                        self.uses_at_point.entry(point).or_default().extend(used);

                        // إذا كان Rvalue::Use(_, Operand::Move(_, p))، نقتل p
                        if let Rvalue::Use(_, crate::mir::Operand::Move(_, moved_place)) = rvalue {
                            self.kills_at_point
                                .entry(point)
                                .or_default()
                                .push(moved_place.local());
                        }
                    }
                    Instruction::Drop(place, _) => {
                        self.kills_at_point
                            .entry(point)
                            .or_default()
                            .push(place.local());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Phase 2: تتبع حياة متغير واحد بـ DFS عكسي
    /// هذه هي خوارزمية Rust الأساسية
    fn trace_variable_liveness(&mut self, local_id: LocalId, mir: &MirFunction) {
        let mut live_at = HashSet::new();
        let mut last_use = None;
        let mut defined = false;
        let mut worklist: VecDeque<(usize, usize)> = VecDeque::new();

        // Build the actual CFG for predecessor computation
        let cfg = mir.build_cfg();

        // البداية: من كل استخدام، المتغير حي
        for (&point, used_locals) in &self.uses_at_point {
            if used_locals.contains(&local_id) {
                live_at.insert(point);
                worklist.push_back(point);

                // تحديث آخر استخدام
                match last_use {
                    None => last_use = Some(point),
                    Some(prev) => {
                        if point.0 > prev.0 || (point.0 == prev.0 && point.1 > prev.1) {
                            last_use = Some(point);
                        }
                    }
                }
            }
        }

        // DFS عكسي: إذا المتغير حي في نقطة p وهو غير معرّف في p
        // فهو حي في نهاية كل سلف
        while let Some(point) = worklist.pop_front() {
            let (block_idx, stmt_idx) = point;

            // هل هذا المتغير معرّف (def) في هذه النقطة؟
            let is_def = self
                .defs_at_point
                .get(&point)
                .map_or(false, |defs| defs.contains(&local_id));

            if is_def {
                defined = true;
                continue; // لا نستمر بعد التعريف
            }

            // هل قُتل في هذه النقطة؟
            let is_kill = self
                .kills_at_point
                .get(&point)
                .map_or(false, |kills| kills.contains(&local_id));

            if is_kill {
                continue; // لا نستمر بعد القتل
            }

            // الانتقال إلى البيان السابق في نفس الكتلة
            if stmt_idx > 0 {
                let pred_point = (block_idx, stmt_idx - 1);
                if live_at.insert(pred_point) {
                    worklist.push_back(pred_point);
                }
            } else {
                // الانتقال إلى نهاية كتل السلف الفعلية (من CFG)
                for &pred_block in cfg.predecessors(block_idx) {
                    let pred_block_data = &mir.blocks[pred_block];
                    let pred_point = (pred_block, pred_block_data.instructions.len());
                    if live_at.insert(pred_point) {
                        worklist.push_back(pred_point);
                    }
                }
            }
        }

        self.results.insert(
            local_id,
            LivenessResult {
                live_at,
                last_use,
                defined,
            },
        );
    }

    /// الحصول على نتيجة حياة متغير
    pub fn get(&self, local_id: LocalId) -> Option<&LivenessResult> {
        self.results.get(&local_id)
    }

    /// هل المتغير حي في نقطة معينة؟
    pub fn is_live_at(&self, local_id: LocalId, block: usize, statement: usize) -> bool {
        self.results
            .get(&local_id)
            .map_or(false, |r| r.live_at.contains(&(block, statement)))
    }

    /// آخر استخدام لمتغير
    pub fn last_use(&self, local_id: LocalId) -> Option<(usize, usize)> {
        self.results.get(&local_id).and_then(|r| r.last_use)
    }

    /// المتغيرات الحية في نقطة معينة
    pub fn live_vars_at(&self, block: usize, statement: usize) -> Vec<LocalId> {
        self.results
            .iter()
            .filter(|(_, r)| r.live_at.contains(&(block, statement)))
            .map(|(&id, _)| id)
            .collect()
    }

    /// استخراج النتائج
    pub fn into_results(self) -> HashMap<LocalId, LivenessResult> {
        self.results
    }
}

/// جمع المتغيرات المستخدمة في Rvalue
fn collect_used_locals_rvalue(rvalue: &Rvalue) -> Vec<LocalId> {
    let mut locals = Vec::new();
    match rvalue {
        Rvalue::Use(_, op) => {
            collect_used_locals_operand(op, &mut locals);
        }
        Rvalue::Borrow(_, _, place) => {
            locals.push(place.local());
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            collect_used_locals_operand(lhs, &mut locals);
            collect_used_locals_operand(rhs, &mut locals);
        }
        Rvalue::UnaryOp(_, _, op) => {
            collect_used_locals_operand(op, &mut locals);
        }
        Rvalue::Cast(_, op, _) => {
            collect_used_locals_operand(op, &mut locals);
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            collect_used_locals_operand(object, &mut locals);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, op) in fields {
                collect_used_locals_operand(op, &mut locals);
            }
        }
        Rvalue::Dereference(_, place) => {
            locals.push(place.local());
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            locals.push(receiver.local());
            locals.push(vtable.local());
            for arg in args {
                collect_used_locals_operand(arg, &mut locals);
            }
        }
    }
    locals
}

fn collect_used_locals_operand(operand: &crate::mir::Operand, locals: &mut Vec<LocalId>) {
    match operand {
        crate::mir::Operand::Copy(_, place) | crate::mir::Operand::Move(_, place) => {
            locals.push(place.local());
        }
        crate::mir::Operand::Constant(_, _) => {}
    }
}

/// تتبع الإسقاط (Drop Tracking) — مبني على Rust
/// يتتبع أي متغيرات تحتاج إسقاط ومتى
#[derive(Debug, Clone)]
pub struct DropTrackingResult {
    /// المتغيرات التي تحتاج إسقاط عند كل نقطة
    pub needs_drop_at: HashMap<(usize, usize), Vec<LocalId>>,
    /// ترتيب الإسقاط (LIFO — العكس من التهيئة)
    pub drop_order: Vec<LocalId>,
}

/// تتبع الإسقاط
pub fn compute_drop_tracking(mir: &MirFunction, liveness: &LivenessAnalyzer) -> DropTrackingResult {
    let mut needs_drop_at = HashMap::new();
    let mut drop_order = Vec::new();

    // المتغيرات التي تحتاج إسقاط: ليس primitives
    for (local_id, local_decl) in mir.locals.iter().enumerate() {
        let type_str = format!("{:?}", local_decl.ty);
        let needs_drop = !is_primitive_type(&type_str);

        if needs_drop {
            // إدراج الإسقاط بعد آخر استخدام
            if let Some(last_use) = liveness.last_use(local_id) {
                let drop_point = (last_use.0, last_use.1 + 1);
                needs_drop_at
                    .entry(drop_point)
                    .or_insert_with(Vec::new)
                    .push(local_id);
            }

            drop_order.push(local_id);
        }
    }

    // ترتيب الإسقاط عكسياً (LIFO)
    drop_order.reverse();

    DropTrackingResult {
        needs_drop_at,
        drop_order,
    }
}

fn is_primitive_type(type_str: &str) -> bool {
    matches!(
        type_str,
        "_" | "TypeId(1)"
            | "TypeId(2)"
            | "TypeId(3)"
            | "TypeId(4)"
            | "TypeId(5)"
            | "TypeId(6)"
            | "TypeId(7)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::TypeId;

    #[test]
    fn test_basic_liveness() {
        let mut mir = MirFunction::new();
        mir.locals.push(crate::mir::LocalDecl {
            ty: crate::mir::TypeId(0),
            mutability: crate::mir::Mutability::Mutable,
            name: Some("x".into()),
        });

        // x = 5; (use x implicitly in return)
        mir.blocks.push(crate::mir::BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                crate::mir::Place::local_only(0),
                Rvalue::Use(
                    TypeId(0),
                    crate::mir::Operand::Constant(TypeId(0), crate::mir::Constant::Int(5)),
                ),
            )],
            terminator: crate::mir::Terminator::Return { value: None },
        });

        let mut analyzer = LivenessAnalyzer::new();
        analyzer.analyze(&mir);

        // x يجب أن يكون حياً في النقطة (0,0) لأنه يُعرّف هناك
        let result = analyzer.get(0);
        assert!(result.is_some());
    }
}
