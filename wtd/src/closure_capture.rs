//! # Closure Capture Analysis — تحليل التقاط closures
//!
//! مبني على خوارزمية Rust من `rustc_hir_typeck::upvar`
//!
//! يحلل كيفية التقاط closures للمتغيرات:
//! - `Move`: نقل الملكية (default في `move ||`)
//! - `Borrow`: استعارة مشتركة (`&T`)
//! - `MutBorrow`: استعارة متغيرة (`&mut T`)

use crate::ast::CaptureMode;
use crate::mir::{LocalId, Place};
use std::collections::HashSet;

/// معلومات التقاط متغير واحد
#[derive(Debug, Clone)]
pub struct CaptureInfo {
    /// المتغير المُلتقط
    pub local_id: LocalId,
    /// نمط التقاطه
    pub mode: CaptureMode,
    /// المسار الذي تم التقاطه (قد يكون حقل فقط)
    pub captured_place: Place,
    /// هل هذا التقاط ضروري؟ (يُستخدم فعلاً في closure)
    pub is_used: bool,
}

/// تحليل التقاط closure — تماثل Rust's ExprUseVisitor / upvar.rs
pub struct ClosureCaptureAnalyzer {
    /// المتغيرات المتاحة في النطاق الخارجي
    outer_scope_vars: HashSet<LocalId>,
    /// المتغيرات المقروءة داخل closure
    read_vars: HashSet<LocalId>,
    /// المتغيرات المكتوبة داخل closure
    write_vars: HashSet<LocalId>,
    /// المتغيرات المنقولة داخل closure
    moved_vars: HashSet<LocalId>,
    /// نتائج التحليل
    captures: Vec<CaptureInfo>,
}

impl ClosureCaptureAnalyzer {
    pub fn new() -> Self {
        Self {
            outer_scope_vars: HashSet::new(),
            read_vars: HashSet::new(),
            write_vars: HashSet::new(),
            moved_vars: HashSet::new(),
            captures: Vec::new(),
        }
    }

    /// تسجيل متغير في النطاق الخارجي
    pub fn add_outer_var(&mut self, local_id: LocalId) {
        self.outer_scope_vars.insert(local_id);
    }

    /// تسجيل قراءة متغير داخل closure
    pub fn record_read(&mut self, local_id: LocalId) {
        self.read_vars.insert(local_id);
    }

    /// تسجيل كتابة متغير داخل closure
    pub fn record_write(&mut self, local_id: LocalId) {
        self.write_vars.insert(local_id);
    }

    /// تسجيل نقل متغير داخل closure
    pub fn record_move(&mut self, local_id: LocalId) {
        self.moved_vars.insert(local_id);
    }

    /// تحليل التقاطات — الخوارزمية الأساسية من Rust
    ///
    /// القواعد:
    /// 1. إذا تم نقل المتغير → Move
    /// 2. إذا تم كتابته فقط (بدون قراءة) → MutBorrow
    /// 3. إذا تم كتابته وقراءته → MutBorrow
    /// 4. إذا تم قراءته فقط → Borrow
    pub fn analyze(&mut self) -> &[CaptureInfo] {
        self.captures.clear();

        // جمع جميع المتغيرات المستخدمة في closure
        let mut all_used: HashSet<LocalId> = HashSet::new();
        all_used.extend(&self.read_vars);
        all_used.extend(&self.write_vars);
        all_used.extend(&self.moved_vars);

        for &var_id in &all_used {
            // فقط المتغيرات من النطاق الخارجي
            if !self.outer_scope_vars.contains(&var_id) {
                continue;
            }

            let is_moved = self.moved_vars.contains(&var_id);
            let is_written = self.write_vars.contains(&var_id);
            let is_read = self.read_vars.contains(&var_id);

            let mode = if is_moved {
                // 1. المنقول → Move
                CaptureMode::Move
            } else if is_written {
                // 2,3. المكتوب → MutBorrow
                CaptureMode::MutBorrow
            } else if is_read {
                // 4. المقروء فقط → Borrow
                CaptureMode::Borrow
            } else {
                // افتراضي
                CaptureMode::Borrow
            };

            self.captures.push(CaptureInfo {
                local_id: var_id,
                mode,
                captured_place: Place::local_only(var_id),
                is_used: true,
            });
        }

        &self.captures
    }

    /// الحصول على التقاطات معينة
    pub fn get_capture(&self, local_id: LocalId) -> Option<&CaptureInfo> {
        self.captures.iter().find(|c| c.local_id == local_id)
    }

    /// هل يوجد تعارض التقاطات؟ (مثلاً متغير مُعارة مشتركة ومتغيرة)
    pub fn check_capture_conflicts(&self) -> Vec<String> {
        let mut errors = Vec::new();

        for (i, cap1) in self.captures.iter().enumerate() {
            for cap2 in self.captures.iter().skip(i + 1) {
                if cap1.local_id == cap2.local_id {
                    // نفس المتغير مُلتقط مرتين بأنماط مختلفة
                    if cap1.mode == CaptureMode::MutBorrow || cap2.mode == CaptureMode::MutBorrow {
                        if cap1.mode != cap2.mode {
                            errors.push(format!(
                                "تعارض التقاط: المتغير {} مُلتقط كـ {:?} و {:?}",
                                cap1.local_id, cap1.mode, cap2.mode
                            ));
                        }
                    }
                }
            }
        }

        // فحص تعارض move مع borrow
        for cap in &self.captures {
            if cap.mode == CaptureMode::Move {
                // إذا تم نقله، لا يجب أن يكون هناك استعارة أخرى
                for other in &self.captures {
                    if other.local_id == cap.local_id && other.mode != CaptureMode::Move {
                        errors.push(format!(
                            "تعارض التقاط: المتغير {} تم نقله ولكن أيضاً مُعارة بـ {:?}",
                            cap.local_id, other.mode
                        ));
                    }
                }
            }
        }

        errors
    }

    /// تحليل MIR لاكتشاف التقاطات — يستخدم المتغيرات الخارجية المحددة مسبقاً
    /// يعيد أخطاء عدم التطابق بين التحليل الدلالي والـ MIR
    pub fn analyze_mir(
        &mut self,
        mir: &crate::mir::MirFunction,
        expected_captures: &[CaptureInfo],
    ) -> Vec<String> {
        // تحليل كل تعليمة في الـ MIR
        for block in &mir.blocks {
            for instr in &block.instructions {
                self.analyze_instruction(instr);
            }
        }

        // تحليل الأنماط
        let actual = self.analyze();

        // مقارنة مع المتوقع
        let mut mismatches = Vec::new();
        for expected in expected_captures {
            let found = actual.iter().find(|a| a.local_id == expected.local_id);
            match found {
                Some(actual_cap) => {
                    if actual_cap.mode != expected.mode {
                        mismatches.push(format!(
                            "المتغير {}: نمط الالتقاط المتوقع {:?} لكن الـ MIR يظهر {:?}",
                            expected.local_id, expected.mode, actual_cap.mode
                        ));
                    }
                }
                None => {
                    mismatches.push(format!(
                        "المتغير {} مُلتقط دلالياً لكنه غير مستخدم في الـ MIR",
                        expected.local_id
                    ));
                }
            }
        }
        for actual in actual {
            if !expected_captures
                .iter()
                .any(|e| e.local_id == actual.local_id)
            {
                mismatches.push(format!(
                    "المتغير {} مستخدم في الـ MIR لكنه غير مُلتقط دلالياً",
                    actual.local_id
                ));
            }
        }

        mismatches
    }

    fn analyze_instruction(&mut self, instr: &crate::mir::Instruction) {
        match instr {
            crate::mir::Instruction::Assign(place, rvalue) => {
                // الكتابة إلى place
                self.record_write(place.local());
                // قراءة من rvalue
                self.analyze_rvalue(rvalue);
            }
            crate::mir::Instruction::Drop(place, _) => {
                self.record_move(place.local());
            }
            _ => {}
        }
    }

    fn analyze_rvalue(&mut self, rvalue: &crate::mir::Rvalue) {
        match rvalue {
            crate::mir::Rvalue::Use(_, operand) => {
                self.analyze_operand(operand);
            }
            crate::mir::Rvalue::Borrow(_, _, place) => {
                self.record_read(place.local());
            }
            crate::mir::Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.analyze_operand(lhs);
                self.analyze_operand(rhs);
            }
            crate::mir::Rvalue::UnaryOp(_, _, operand) => {
                self.analyze_operand(operand);
            }
            crate::mir::Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                if let crate::mir::Operand::Copy(_, place) | crate::mir::Operand::Move(_, place) =
                    object
                {
                    self.record_read(place.local());
                }
            }
            crate::mir::Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.analyze_operand(op);
                }
            }
            _ => {}
        }
    }

    fn analyze_operand(&mut self, operand: &crate::mir::Operand) {
        match operand {
            crate::mir::Operand::Copy(_, place) => {
                self.record_read(place.local());
            }
            crate::mir::Operand::Move(_, place) => {
                self.record_move(place.local());
            }
            crate::mir::Operand::Constant(_, _) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_only_capture() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.record_read(0);

        let captures = analyzer.analyze();
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].mode, CaptureMode::Borrow);
    }

    #[test]
    fn test_write_capture() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.record_write(0);

        let captures = analyzer.analyze();
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].mode, CaptureMode::MutBorrow);
    }

    #[test]
    fn test_move_capture() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.record_move(0);

        let captures = analyzer.analyze();
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].mode, CaptureMode::Move);
    }

    #[test]
    fn test_read_and_write_capture() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.record_read(0);
        analyzer.record_write(0);

        let captures = analyzer.analyze();
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].mode, CaptureMode::MutBorrow);
    }

    #[test]
    fn test_no_conflict_same_mode() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.record_read(0);

        analyzer.analyze();
        let conflicts = analyzer.check_capture_conflicts();
        assert!(conflicts.is_empty());
    }

    #[test]
    fn test_multiple_vars() {
        let mut analyzer = ClosureCaptureAnalyzer::new();
        analyzer.add_outer_var(0);
        analyzer.add_outer_var(1);
        analyzer.add_outer_var(2);
        analyzer.record_read(0);
        analyzer.record_write(1);
        analyzer.record_move(2);

        let captures = analyzer.analyze();
        assert_eq!(captures.len(), 3);
    }
}
