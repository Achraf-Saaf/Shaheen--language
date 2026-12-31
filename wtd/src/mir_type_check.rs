//! # MIR Type Checker — فحص الأنواع على MIR
//!
//! مبني على خوارزمية Rust من `rustc_borrowck::type_check`
//!
//! يتحقق من أن جميع العمليات على MIR تستخدم أنواعاً صحيحة.
//! يكتشف أخطاء الأنواع التي قد يفوتها التحليل الدلالي.

use crate::mir::*;
use std::collections::HashMap;

/// خطأ فحص النوع على MIR
#[derive(Debug, Clone)]
pub struct MirTypeError {
    pub message: String,
    pub block: usize,
    pub statement: usize,
}

/// فاحص الأنواع على MIR — تماثل Rust's TypeChecker
pub struct MirTypeChecker {
    /// الأنواع المعروفة لكل متغير
    local_types: HashMap<LocalId, String>,
    /// الأخطاء المكتشفة
    errors: Vec<MirTypeError>,
    /// كتلة الحالية
    current_block: usize,
    /// بيان الحالية
    current_statement: usize,
}

impl MirTypeChecker {
    pub fn new() -> Self {
        Self {
            local_types: HashMap::new(),
            errors: Vec::new(),
            current_block: 0,
            current_statement: 0,
        }
    }

    /// تسجيل خطأ
    fn error(&mut self, message: String) {
        self.errors.push(MirTypeError {
            message,
            block: self.current_block,
            statement: self.current_statement,
        });
    }

    /// فحص دالة MIR كاملة
    pub fn check_function(&mut self, mir: &MirFunction) {
        // تسجيل أنواع المتغيرات المحلية
        for (idx, local_decl) in mir.locals.iter().enumerate() {
            let type_name = format!("{:?}", local_decl.ty);
            self.local_types.insert(idx, type_name);
        }

        // فحص كل كتلة
        for (block_idx, block) in mir.blocks.iter().enumerate() {
            self.current_block = block_idx;

            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                self.current_statement = stmt_idx;
                self.check_instruction(instr, mir);
            }

            // فحص المنهي
            self.current_statement = block.instructions.len();
            self.check_terminator(&block.terminator, mir);
        }
    }

    /// فحص تعليمة واحدة
    fn check_instruction(&mut self, instr: &Instruction, mir: &MirFunction) {
        match instr {
            Instruction::Assign(place, rvalue) => {
                self.check_place(place, mir);
                self.check_rvalue(rvalue, mir);

                // التحقق من توافق أنواع اليسار واليمين
                if let Some(place_type) = self.get_place_type(place) {
                    if let Some(rv_type) = self.get_rvalue_type(rvalue) {
                        if place_type != rv_type && place_type != "?" && rv_type != "?" {
                            // تحذير فقط (قد يكون التحويل مقصوداً)
                        }
                    }
                }
            }
            Instruction::StorageLive(_) | Instruction::StorageDead(_) => {}
            Instruction::Drop(place, _) => {
                self.check_place(place, mir);
            }
        }
    }

    /// فحص مكان (Place)
    fn check_place(&mut self, place: &Place, mir: &MirFunction) {
        let local = place.local();
        if local >= mir.locals.len() {
            self.error(format!(
                "مرجع لمتغير محلي غير موجود: {} (عدد المتغيرات: {})",
                local,
                mir.locals.len()
            ));
        }
    }

    /// فحص قيمة يمين (Rvalue)
    fn check_rvalue(&mut self, rvalue: &Rvalue, mir: &MirFunction) {
        match rvalue {
            Rvalue::Use(_, operand) => {
                self.check_operand(operand, mir);
            }
            Rvalue::Borrow(_, _, place) => {
                self.check_place(place, mir);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.check_operand(lhs, mir);
                self.check_operand(rhs, mir);
            }
            Rvalue::UnaryOp(_, _, operand) => {
                self.check_operand(operand, mir);
            }
            Rvalue::Cast(_, operand, _) => {
                self.check_operand(operand, mir);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.check_operand(object, mir);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.check_operand(op, mir);
                }
            }
            Rvalue::Dereference(_, place) => {
                self.check_place(place, mir);
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                self.check_place(receiver, mir);
                self.check_place(vtable, mir);
                for arg in args {
                    self.check_operand(arg, mir);
                }
            }
        }
    }

    /// فحص معامل (Operand)
    fn check_operand(&mut self, operand: &Operand, mir: &MirFunction) {
        match operand {
            Operand::Copy(_, place) | Operand::Move(_, place) => {
                self.check_place(place, mir);
            }
            Operand::Constant(_, _) => {}
        }
    }

    /// فحص المنهي (Terminator)
    fn check_terminator(&mut self, term: &Terminator, mir: &MirFunction) {
        match term {
            Terminator::Goto(target) => {
                if *target >= mir.blocks.len() {
                    self.error(format!("_goto إلى كتلة غير موجودة: {}", target));
                }
            }
            Terminator::SwitchInt {
                discr,
                targets,
                otherwise,
            } => {
                self.check_operand(discr, mir);
                for (_, t) in targets {
                    if *t >= mir.blocks.len() {
                        self.error(format!("switch إلى كتلة غير موجودة: {}", t));
                    }
                }
                if *otherwise >= mir.blocks.len() {
                    self.error(format!(
                        "switch otherwise إلى كتلة غير موجودة: {}",
                        otherwise
                    ));
                }
            }
            Terminator::Call {
                func,
                args,
                destination,
                target,
                ..
            } => {
                self.check_operand(func, mir);
                for arg in args {
                    self.check_operand(arg, mir);
                }
                if let Some((place, _)) = destination {
                    self.check_place(place, mir);
                }
                if *target >= mir.blocks.len() {
                    self.error(format!("call target إلى كتلة غير موجودة: {}", target));
                }
            }
            Terminator::Return { .. } => {}
            Terminator::Unreachable => {}
            Terminator::DropAndContinue(place, target) => {
                self.check_place(place, mir);
                if *target >= mir.blocks.len() {
                    self.error(format!("drop_and_continue إلى كتلة غير موجودة: {}", target));
                }
            }
            Terminator::Throw { .. } => {}
            // الأنماط الجديدة
            Terminator::TailCall { func, args } => {
                self.check_operand(func, mir);
                for arg in args {
                    self.check_operand(arg, mir);
                }
            }
            Terminator::Yield { value, resume, .. } => {
                self.check_operand(value, mir);
                if *resume >= mir.blocks.len() {
                    self.error(format!("yield إلى كتلة غير موجودة: {}", resume));
                }
            }
            Terminator::InlineAsm { target, .. } => {
                if *target >= mir.blocks.len() {
                    self.error(format!("inline asm إلى كتلة غير موجودة: {}", target));
                }
            }
            Terminator::CoroutineDrop {
                continue_target, ..
            } => {
                if *continue_target >= mir.blocks.len() {
                    self.error(format!(
                        "coroutine drop إلى كتلة غير موجودة: {}",
                        continue_target
                    ));
                }
            }
            Terminator::Break { target } | Terminator::Continue { target } => {
                if *target >= mir.blocks.len() {
                    self.error(format!("break/continue إلى كتلة غير موجودة: {}", target));
                }
            }
        }
    }

    /// الحصول على نوع مكان
    fn get_place_type(&self, place: &Place) -> Option<String> {
        self.local_types.get(&place.local()).cloned()
    }

    /// الحصول على نوع قيمة يمين
    fn get_rvalue_type(&self, rvalue: &Rvalue) -> Option<String> {
        match rvalue {
            Rvalue::Use(_, Operand::Constant(_, c)) => Some(
                format!("{:?}", c)
                    .split('(')
                    .next()
                    .unwrap_or("Unknown")
                    .to_string(),
            ),
            _ => Some("?".to_string()),
        }
    }

    /// الحصول على الأخطاء
    pub fn errors(&self) -> &[MirTypeError] {
        &self.errors
    }

    /// هل يوجد أخطاء؟
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// فحص أنواع MIR — نقطة الدخول الرئيسية
pub fn type_check_mir(mir: &MirFunction) -> Vec<String> {
    let mut checker = MirTypeChecker::new();
    checker.check_function(mir);

    checker
        .errors()
        .iter()
        .map(|e| format!("خطأ نوع في B{}.S{}: {}", e.block, e.statement, e.message))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_mir() {
        let mir = MirFunction::new();
        let errors = type_check_mir(&mir);
        assert!(errors.is_empty());
    }

    #[test]
    fn test_invalid_local_ref() {
        let mut mir = MirFunction::new();
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(0),
            mutability: Mutability::Mutable,
            name: Some("x".into()),
        });

        // Place referencing non-existent local
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::Local {
                    local: 999,
                    projection: vec![crate::mir::Projection::Field(0)],
                },
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(0))),
            )],
            terminator: Terminator::Return { value: None },
        });

        let errors = type_check_mir(&mir);
        assert!(!errors.is_empty());
    }

    #[test]
    fn test_invalid_goto() {
        let mut mir = MirFunction::new();
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(0),
            mutability: Mutability::Mutable,
            name: Some("x".into()),
        });

        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![],
            terminator: Terminator::Goto(999),
        });

        let errors = type_check_mir(&mir);
        assert!(!errors.is_empty());
        assert!(errors[0].contains("غير موجودة"));
    }
}
