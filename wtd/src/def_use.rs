//! # Def/Use/Drop Classification — تصنيف الاستخدامات والتعريفات
//!
//! مبني على Rust's `rustc_borrowck::def_use` + `rustc_mir::visit`
//!
//! في راست: كل سياق مكان يُصنف إلى Def أو Use أو Drop
//! هذا التصنيف ضروري لتحليل liveness والملكية
//!
//! السياقات المتعددة (20+ في راست):

use crate::mir::{Instruction, LocalId, Place, Rvalue, Terminator};

// ============================================================================
// 1. سياقات التعريف (Def Contexts) — يطابق Rust's MutatingUseContext
// ============================================================================

/// سياق تعريف المتغير — يطابق Rust's MutatingUseContext
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MutatingUseContext {
    /// تخزين قيمة: `place = value`
    /// يُعرّف المكان
    Store,
    /// استدعاء دالة: `place = call(...)`
    /// يُعرّف الوجهة
    Call,
    /// استدعاء تعبيري مدمج (inline asm)
    /// يُعرّف الوجهة
    AsmOutput,
    /// yield في generator: `yield value`
    /// يُعرّف مكان التخزين المؤقت
    Yield,
    /// استعارة متغيرة: `&mut place`
    /// يُعرّف المرجع لكن يُغيّر المكان
    MutableBorrow,
    /// استعارة خام: `addr_of_mut!(place)`
    RawBorrow,
    /// إعادة وسم: `Retag(place)` لـ stacked borrows
    Retag,
    /// حذف: `drop(place)`
    Drop,
}

// ============================================================================
// 2. سياقات الاستخدام بدون تعريف (NonMutatingUse Contexts)
// ============================================================================

/// سياق استخدام غير مُغيّر — يطابق Rust's NonMutatingUseContext
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NonMutatingUseContext {
    /// استعارة مشتركة: `&place`
    SharedBorrow,
    /// استعارة وهمية: للتحليل (match guards)
    FakeBorrow,
    /// نسخ: `let x = place` (نوع Copy)
    Copy,
    /// نقل: `let x = place` (نوع Move)
    Move,
    /// تفتيش: استخدام بدون تأثير على الملكية
    /// مثال: `if place { ... }` — place يُفحص فقط
    Inspect,
    /// ذكر المكان: `let _ = place` أو `place;`
    PlaceMention,
}

// ============================================================================
// 3. سياقات الاستخدام غير المؤثر (NonUse Contexts)
// ============================================================================

/// سياق غير استخدام — يطابق Rust's NonUseContext
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NonUseContext {
    /// بدء تخزين: `StorageLive(place)`
    StorageLive,
    /// نهاية تخزين: `StorageDead(place)`
    StorageDead,
    /// وسم نوع المستخدم: `AscribeUserType(place, ...)`
    AscribeUserType,
    /// معلومات تصحيح المتغير: `VarDebugInfo(place)`
    VarDebugInfo,
}

// ============================================================================
// 4. التصنيف الرئيسي
// ============================================================================

/// تصنيف سياق المكان — يطابق Rust's PlaceContext
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceContext {
    /// استخدام مُغيّر (تعريف)
    MutatingUse(MutatingUseContext),
    /// استخدام غير مُغيّر
    NonMutatingUse(NonMutatingUseContext),
    /// غير استخدام
    NonUse(NonUseContext),
}

impl PlaceContext {
    /// هل هذا سياق يستخدم المكان؟ (Def أو Use)
    pub fn is_use(&self) -> bool {
        !matches!(self, PlaceContext::NonUse(_))
    }

    /// هل هذا سياق يُعرّف المكان؟
    pub fn is_def(&self) -> bool {
        matches!(self, PlaceContext::MutatingUse(_))
    }

    /// هل هذا سياق نقل؟
    pub fn is_move(&self) -> bool {
        matches!(
            self,
            PlaceContext::NonMutatingUse(NonMutatingUseContext::Move)
        )
    }

    /// هل هذا سياق نسخ؟
    pub fn is_copy(&self) -> bool {
        matches!(
            self,
            PlaceContext::NonMutatingUse(NonMutatingUseContext::Copy)
        )
    }

    /// هل هذا سياق استعارة؟
    pub fn is_borrow(&self) -> bool {
        matches!(
            self,
            PlaceContext::MutatingUse(MutatingUseContext::MutableBorrow)
                | PlaceContext::NonMutatingUse(NonMutatingUseContext::SharedBorrow)
                | PlaceContext::NonMutatingUse(NonMutatingUseContext::FakeBorrow)
                | PlaceContext::MutatingUse(MutatingUseContext::RawBorrow)
        )
    }

    /// هل هذا سياق حذف؟
    pub fn is_drop(&self) -> bool {
        matches!(self, PlaceContext::MutatingUse(MutatingUseContext::Drop))
    }

    /// هل هذا سياق تخزين؟ (StorageLive/StorageDead)
    pub fn is_storage(&self) -> bool {
        matches!(
            self,
            PlaceContext::NonUse(NonUseContext::StorageLive)
                | PlaceContext::NonUse(NonUseContext::StorageDead)
        )
    }
}

// ============================================================================
// 5. مُصنّف التعليمات — يحوّل كل تعليمة إلى سياقات مكان
// ============================================================================

/// سياق مكان مُكتشف
#[derive(Debug, Clone)]
pub struct ClassifiedPlaceContext {
    pub place: Place,
    pub context: PlaceContext,
    pub block_id: usize,
    pub stmt_idx: usize,
}

/// مُصنّف الاستخدامات — يحلل كل تعليمة ويصنّف كل استخدام مكان
pub struct DefUseClassifier {
    /// جميع سياقات المكان المكتشفة
    pub contexts: Vec<ClassifiedPlaceContext>,
    /// متغيرات مُعرّفة في كل نقطة
    pub defs: Vec<(usize, usize, LocalId)>,
    /// متغيرات مستخدمة في كل نقطة
    pub uses: Vec<(usize, usize, LocalId)>,
    /// متغيرات محذوفة في كل نقطة
    pub drops: Vec<(usize, usize, LocalId)>,
}

impl DefUseClassifier {
    pub fn new() -> Self {
        Self {
            contexts: Vec::new(),
            defs: Vec::new(),
            uses: Vec::new(),
            drops: Vec::new(),
        }
    }

    /// تصنيف MIR كامل
    pub fn classify_mir(&mut self, mir: &crate::mir::MirFunction) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            // تصنيف instructions
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                self.classify_instruction(instr, block_id, stmt_idx);
            }
            // تصنيف terminator
            self.classify_terminator(&block.terminator, block_id, block.instructions.len());
        }
    }

    /// تصنيف تعليمة واحدة
    fn classify_instruction(&mut self, instr: &Instruction, block_id: usize, stmt_idx: usize) {
        match instr {
            Instruction::Assign(place, rvalue) => {
                // Def: الوجهة
                self.add_context(
                    place.clone(),
                    PlaceContext::MutatingUse(MutatingUseContext::Store),
                    block_id,
                    stmt_idx,
                );
                self.defs.push((block_id, stmt_idx, place.local()));

                // Use: operandات Rvalue
                self.classify_rvalue(rvalue, block_id, stmt_idx);
            }
            Instruction::Drop(place, _) => {
                self.add_context(
                    place.clone(),
                    PlaceContext::MutatingUse(MutatingUseContext::Drop),
                    block_id,
                    stmt_idx,
                );
                self.drops.push((block_id, stmt_idx, place.local()));
            }
            Instruction::StorageLive(local) => {
                let place = Place::local_only(*local);
                self.add_context(
                    place,
                    PlaceContext::NonUse(NonUseContext::StorageLive),
                    block_id,
                    stmt_idx,
                );
            }
            Instruction::StorageDead(local) => {
                let place = Place::local_only(*local);
                self.add_context(
                    place,
                    PlaceContext::NonUse(NonUseContext::StorageDead),
                    block_id,
                    stmt_idx,
                );
            }
        }
    }

    /// تصنيف Rvalue
    fn classify_rvalue(&mut self, rvalue: &Rvalue, block_id: usize, stmt_idx: usize) {
        match rvalue {
            Rvalue::Use(_, operand) => {
                self.classify_operand(operand, block_id, stmt_idx, false);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.classify_operand(lhs, block_id, stmt_idx, false);
                self.classify_operand(rhs, block_id, stmt_idx, false);
            }
            Rvalue::UnaryOp(_, _, operand) => {
                self.classify_operand(operand, block_id, stmt_idx, false);
            }
            Rvalue::Borrow(_, kind, place) => {
                let ctx = match kind {
                    crate::mir::BorrowKind::Shared => {
                        PlaceContext::NonMutatingUse(NonMutatingUseContext::SharedBorrow)
                    }
                    crate::mir::BorrowKind::Mutable => {
                        PlaceContext::MutatingUse(MutatingUseContext::MutableBorrow)
                    }
                };
                self.add_context(place.clone(), ctx, block_id, stmt_idx);
                self.uses.push((block_id, stmt_idx, place.local()));
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.classify_operand(object, block_id, stmt_idx, false);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, operand) in fields {
                    self.classify_operand(operand, block_id, stmt_idx, false);
                }
            }
            Rvalue::Cast(_, operand, _) => {
                self.classify_operand(operand, block_id, stmt_idx, false);
            }
            Rvalue::Dereference(_, place) => {
                self.add_context(
                    place.clone(),
                    PlaceContext::NonMutatingUse(NonMutatingUseContext::Inspect),
                    block_id,
                    stmt_idx,
                );
                self.uses.push((block_id, stmt_idx, place.local()));
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                self.add_context(
                    receiver.clone(),
                    PlaceContext::NonMutatingUse(NonMutatingUseContext::Inspect),
                    block_id,
                    stmt_idx,
                );
                self.uses.push((block_id, stmt_idx, receiver.local()));
                self.add_context(
                    vtable.clone(),
                    PlaceContext::NonMutatingUse(NonMutatingUseContext::Inspect),
                    block_id,
                    stmt_idx,
                );
                self.uses.push((block_id, stmt_idx, vtable.local()));
                for arg in args {
                    self.classify_operand(arg, block_id, stmt_idx, false);
                }
            }
        }
    }

    /// تصنيف operand
    fn classify_operand(
        &mut self,
        operand: &crate::mir::Operand,
        block_id: usize,
        stmt_idx: usize,
        _is_move_context: bool,
    ) {
        match operand {
            crate::mir::Operand::Copy(_, place) => {
                self.add_context(
                    place.clone(),
                    PlaceContext::NonMutatingUse(NonMutatingUseContext::Copy),
                    block_id,
                    stmt_idx,
                );
                self.uses.push((block_id, stmt_idx, place.local()));
            }
            crate::mir::Operand::Move(_, place) => {
                self.add_context(
                    place.clone(),
                    PlaceContext::NonMutatingUse(NonMutatingUseContext::Move),
                    block_id,
                    stmt_idx,
                );
                self.uses.push((block_id, stmt_idx, place.local()));
            }
            crate::mir::Operand::Constant(_, _) => {}
        }
    }

    /// تصنيف terminator
    fn classify_terminator(&mut self, term: &Terminator, block_id: usize, stmt_idx: usize) {
        match term {
            Terminator::SwitchInt { discr, .. } => {
                self.classify_operand(discr, block_id, stmt_idx, false);
            }
            Terminator::Call {
                func,
                args,
                destination,
                ..
            } => {
                self.classify_operand(func, block_id, stmt_idx, false);
                for arg in args {
                    self.classify_operand(arg, block_id, stmt_idx, false);
                }
                if let Some((place, _)) = destination {
                    self.add_context(
                        place.clone(),
                        PlaceContext::MutatingUse(MutatingUseContext::Call),
                        block_id,
                        stmt_idx,
                    );
                    self.defs.push((block_id, stmt_idx, place.local()));
                }
            }
            Terminator::Return { value } => {
                if let Some(op) = value {
                    self.classify_operand(op, block_id, stmt_idx, false);
                }
            }
            Terminator::Throw { value, .. } => {
                self.classify_operand(value, block_id, stmt_idx, false);
            }
            Terminator::Yield { value, .. } => {
                self.classify_operand(value, block_id, stmt_idx, false);
            }
            Terminator::TailCall { func, args } => {
                self.classify_operand(func, block_id, stmt_idx, false);
                for arg in args {
                    self.classify_operand(arg, block_id, stmt_idx, false);
                }
            }
            Terminator::InlineAsm { operands, .. } => {
                for op in operands {
                    match op {
                        crate::mir::InlineAsmOperand::In { value, .. }
                        | crate::mir::InlineAsmOperand::InOut {
                            in_value: value, ..
                        } => {
                            self.classify_operand(value, block_id, stmt_idx, false);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn add_context(
        &mut self,
        place: Place,
        context: PlaceContext,
        block_id: usize,
        stmt_idx: usize,
    ) {
        self.contexts.push(ClassifiedPlaceContext {
            place,
            context,
            block_id,
            stmt_idx,
        });
    }

    /// الحصول على جميع Defs لـ local معين
    pub fn defs_for(&self, local: LocalId) -> Vec<(usize, usize)> {
        self.defs
            .iter()
            .filter(|(_, _, l)| *l == local)
            .map(|&(b, s, _)| (b, s))
            .collect()
    }

    /// الحصول على جميع Uses لـ local معين
    pub fn uses_for(&self, local: LocalId) -> Vec<(usize, usize)> {
        self.uses
            .iter()
            .filter(|(_, _, l)| *l == local)
            .map(|&(b, s, _)| (b, s))
            .collect()
    }

    /// هل local له استخدامات بعد نقطة معينة؟
    pub fn has_use_after(&self, local: LocalId, block: usize, stmt: usize) -> bool {
        self.uses
            .iter()
            .any(|&(b, s, l)| l == local && (b > block || (b == block && s > stmt)))
    }

    /// آخر استخدام لـ local
    pub fn last_use(&self, local: LocalId) -> Option<(usize, usize)> {
        self.uses_for(local).into_iter().max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::*;

    #[test]
    fn test_classify_assignment() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));

        let mut classifier = DefUseClassifier::new();
        classifier.classify_mir(&mir);

        assert!(!classifier.defs.is_empty());
        assert_eq!(classifier.defs[0].2, 0); // local 0 is defined
    }

    #[test]
    fn test_classify_move() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));
        mir.add_local(TypeId(0), Mutability::Mutable, Some("y".to_string()));

        let block = mir.add_block();
        // x = 42
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        // y = move x
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
        ));

        let mut classifier = DefUseClassifier::new();
        classifier.classify_mir(&mir);

        // local 1 is defined, local 0 is used (moved)
        assert!(classifier.defs.iter().any(|(_, _, l)| *l == 1));
        assert!(classifier.uses.iter().any(|(_, _, l)| *l == 0));

        // Check that the move context is classified
        assert!(classifier
            .contexts
            .iter()
            .any(|c| { c.place == Place::local_only(0) && c.context.is_move() }));
    }

    #[test]
    fn test_classify_borrow() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        // r = &x
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(0)),
        ));

        let mut classifier = DefUseClassifier::new();
        classifier.classify_mir(&mir);

        assert!(classifier
            .contexts
            .iter()
            .any(|c| { c.place == Place::local_only(0) && c.context.is_borrow() }));
    }

    #[test]
    fn test_classify_drop() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));

        let mut classifier = DefUseClassifier::new();
        classifier.classify_mir(&mir);

        assert!(classifier.drops.iter().any(|(_, _, l)| *l == 0));
        assert!(classifier.contexts.iter().any(|c| c.context.is_drop()));
    }

    #[test]
    fn test_last_use() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        // x = 1
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
        ));
        // y = copy x
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
        ));
        // z = copy x
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
        ));

        let mut classifier = DefUseClassifier::new();
        classifier.classify_mir(&mir);

        let last = classifier.last_use(0);
        assert!(last.is_some());
        assert_eq!(last.unwrap().1, 2); // statement index 2
    }

    #[test]
    fn test_place_context_properties() {
        let ctx = PlaceContext::MutatingUse(MutatingUseContext::Store);
        assert!(ctx.is_def());
        assert!(ctx.is_use());
        assert!(!ctx.is_move());
        assert!(!ctx.is_borrow());

        let ctx = PlaceContext::NonMutatingUse(NonMutatingUseContext::Move);
        assert!(ctx.is_move());
        assert!(!ctx.is_def());

        let ctx = PlaceContext::NonUse(NonUseContext::StorageDead);
        assert!(!ctx.is_use());
        assert!(ctx.is_storage());
    }
}
