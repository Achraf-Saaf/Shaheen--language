//! # مدقق الاستعارات الموحد (Unified Borrow Checker)
//!
//! هذا هو المدخل الرئيسي لنظام الملكية المتكامل، يطابق Rust's `rustc_borrowck::lib`
//!
//! ## Pipeline (مثل راست تماماً):
//!
//! ```text
//! MIR Function
//!     │
//!     ├─ 1. بناء UniversalRegions (مناطق الدالة)
//!     ├─ 2. بناء BorrowSet (مجموعة الاستعارات)
//!     ├─ 3. بناء MoveData (بيانات النقل)
//!     ├─ 4. Drop Elaboration (تنفيذ الإسقاط)
//!     ├─ 5. تحليل NLL (Non-Lexical Lifetimes)
//!     │     ├─ Dataflow: Borrows + MaybeUninit + EverInit
//!     │     ├─ Region Inference (استنتاج المناطق)
//!     │     └─ Constraint Solving (حل القيود)
//!     ├─ 6. Polonius Analysis (تحليل Polonius)
//!     ├─ 7. Fake Borrow Checking (فحص الاستعارات الوهمية)
//!     ├─ 8. Closure Requirement Propagation
//!     ├─ 9. TypeTest Verification
//!     └─ 10. جمع الأخطاء والتشخيص
//! ```

use crate::mir::*;
use crate::nll::NllAnalyzer;
// E3.3: TypeContext import removed — uses SemanticArena + InternPool directly.
use crate::polonius::{
    self, FactDatabase, FakeBorrowKind, FakeBorrowStore, PoloniusEngine, PoloniusErrorKind,
    PoloniusNextEngine,
};
use crate::region_inference::{
    ClosureRegionRequirements, OutlivesConstraint, OutlivesConstraintSet, RegionInferenceContext,
    TypeTestChecker, UniversalRegions,
};
use std::collections::{HashMap, HashSet};

// ============================================================================
// نتيجة التحقق — تماثل Rust's BorrowCheckResult
// ============================================================================

/// نتيجة فحص الاستعارات
#[derive(Debug, Clone)]
pub struct BorrowCheckResult {
    /// هل البرنامج نظيف (لا أخطاء)؟
    pub is_clean: bool,
    /// الأخطاء المكتشفة
    pub errors: Vec<BorrowCheckError>,
    /// التحذيرات
    pub warnings: Vec<String>,
    /// إحصائيات التحليل
    pub stats: BorrowCheckStats,
}

/// خطأ في فحص الاستعارات
#[derive(Debug, Clone)]
pub struct BorrowCheckError {
    /// نوع الخطأ
    pub kind: BorrowCheckErrorKind,
    /// الموقع في الكود
    pub location: Location,
    /// الرسالة
    pub message: String,
    /// اقتراحات الإصلاح
    pub suggestions: Vec<String>,
}

/// أنواع الأخطاء
#[derive(Debug, Clone, PartialEq)]
pub enum BorrowCheckErrorKind {
    /// استخدام بعد نقل
    UseAfterMove,
    /// تعارض استعارات
    BorrowConflict,
    /// استخدام بعد حذف
    UseAfterDrop,
    /// مرجع معلق
    DanglingReference,
    /// نقل أثناء استعارة
    MoveWhileBorrowed,
    /// تعديل أثناء استعارة
    MutateWhileBorrowed,
    /// إرجاع مرجع لمتغير محلي
    ReturnReferenceToLocal,
    /// انتهاك قيد بقاء منطقة
    RegionConstraintViolation,
    /// استعارة وهمية مخالفة
    FakeBorrowViolation,
    /// استخدام متغير غير مُهيأ
    UseOfUninitialized,
    /// خطأ في النوع
    TypeError,
    /// حذف متغير عليه استعارة
    DropWhileBorrowed,
}

/// إحصائيات الفحص
#[derive(Debug, Clone)]
pub struct BorrowCheckStats {
    /// عدد المتغيرات
    pub num_locals: usize,
    /// عدد الكتل الأساسية
    pub num_blocks: usize,
    /// عدد الاستعارات
    pub num_borrows: usize,
    /// عدد المناطق العالمية
    pub num_universal_regions: usize,
    /// عدد قيود البقاء
    pub num_constraints: usize,
    /// عدد الأخطاء
    pub num_errors: usize,
    /// عدد التحذيرات
    pub num_warnings: usize,
}

// ============================================================================
// أنواع تحليل Coroutine — يطابق Rust's coroutine analysis types
// ============================================================================

/// حالة متغير في نقطة yield — يطابق Rust's LocalData في coroutine
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableYieldState {
    /// متغير مُلتقط وحّيّ (لم يُنقل) — سيتم حفظه في حالة الـ coroutine
    LiveUpvar,
    /// قد يكون حيّاً — يحتاج تحليل أكثر دقة
    MaybeLive,
    /// ميت (تم نقله أو حذفه) — لن يُحفظ
    Dead,
    /// متغير عليه borrow — لا يمكن نقله عبر yield في movable coroutine
    BorrowedAcrossYield,
}

/// حالة نقطة yield — يطابق Rust's coroutine state tracking
#[derive(Debug, Clone)]
pub struct YieldPointState {
    /// موقع نقطة Yield في MIR
    pub yield_point: Location,
    /// حالة كل متغير في هذه النقطة
    pub local_states: HashMap<usize, VariableYieldState>,
}

// ============================================================================
// المدقق الموحد — تماثل Rust's BorrowChecker
// ============================================================================

/// مدقق الاستعارات الموحد — يجمع كل التحليلات في مكان واحد
pub struct UnifiedBorrowChecker {
    /// المناطق العالمية للدالة
    universal_regions: UniversalRegions,
    /// سياق استنتاج المنطقة
    region_inference: Option<RegionInferenceContext>,
    /// محرك Polonius (محلي داخل run_polonius_analysis فقط)
    /// محرك Polonius الجديد
    #[allow(dead_code)]
    polonius_next: Option<PoloniusNextEngine>,
    /// فاحص اختبارات النوع
    type_tests: TypeTestChecker,
    /// متطلبات مناطق Closure
    closure_requirements: ClosureRegionRequirements,
    /// مخزن الاستعارات الوهمية
    fake_borrows: FakeBorrowStore,
    /// الأخطاء المكتشفة
    errors: Vec<BorrowCheckError>,
    /// التحذيرات
    warnings: Vec<String>,
    /// هل تم التشغيل؟
    has_run: bool,
}

impl UnifiedBorrowChecker {
    /// إنشاء مدقق جديد
    pub fn new() -> Self {
        Self {
            universal_regions: UniversalRegions::new(),
            region_inference: None,
            polonius_next: None,
            type_tests: TypeTestChecker::new(),
            closure_requirements: ClosureRegionRequirements::new(),
            fake_borrows: FakeBorrowStore::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            has_run: false,
        }
    }

    // ========================================================================
    // الخطوة 1: بناء المناطق العالمية
    // ========================================================================

    /// بناء UniversalRegions من توقيع الدالة
    /// هذا يمثل خطوة `replace_regions_in_mir` في راست
    pub fn build_universal_regions(&mut self, mir: &MirFunction) {
        self.universal_regions = UniversalRegions::new();

        // إضافة مناطق المعاملات
        for _ in 0..mir.param_count {
            self.universal_regions.add_early_bound_region(None);
        }

        // إضافة قيد: 'static: 'param لكل معامل
        for i in 0..mir.param_count {
            let param_region = 2 + i; // 0 = static, 1 = fn_body, 2+ = params
            self.universal_regions
                .add_outlives(self.universal_regions.fr_static, param_region);
        }
    }

    // ========================================================================
    // الخطوة 2: بناء قيود البقاء من MIR
    // ========================================================================

    /// توليد قيود البقاء من تعليمات MIR
    /// هذا يمثل خطوة `type_check` في راست
    pub fn generate_constraints(
        &mut self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
    ) -> OutlivesConstraintSet {
        let mut constraints = OutlivesConstraintSet::new();

        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                self.generate_constraints_for_instruction(
                    &mut constraints,
                    instr,
                    block_id,
                    stmt_idx,
                    mir,
                );
            }

            // توليد قيود من terminator
            self.generate_constraints_for_terminator(
                &mut constraints,
                &block.terminator,
                block_id,
                block.instructions.len(),
                mir,
                semantic,
            );
        }

        constraints
    }

    /// توليد قيود من تعليمة واحدة
    fn generate_constraints_for_instruction(
        &mut self,
        constraints: &mut OutlivesConstraintSet,
        instr: &Instruction,
        block_id: usize,
        stmt_idx: usize,
        mir: &MirFunction,
    ) {
        match instr {
            Instruction::Assign(place, rvalue) => {
                // توليد قيود من Rvalue
                self.generate_constraints_for_rvalue(
                    constraints,
                    rvalue,
                    place,
                    block_id,
                    stmt_idx,
                    mir,
                );
            }
            Instruction::Drop(place, _) => {
                // Drop ينهي جميع الاستعارات على هذا المكان
                let local = place.local();
                // إضافة قيد: كل استعارة على هذا المتغير يجب أن تنتهي قبل Drop
                for (_borrow_id, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.place.local() == local {
                        // Borrow must end before drop
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: 0, // 'static as dummy end marker
                            line: stmt_idx,
                        });
                    }
                }
            }
            Instruction::StorageLive(local) => {
                // بدء حياة المتغير — يُنهي أي borrows سابقة على نفس المتغير
                // في راست: StorageLive يبدأ نطاق جديد للمتغير
                for (_borrow_id, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.place.local() == *local && borrow.location.statement > stmt_idx {
                        // Borrow created after StorageLive — fine
                    }
                }
            }
            Instruction::StorageDead(local) => {
                // نهاية حياة المتغير — ينهي جميع borrows عليه
                for (_borrow_id, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.place.local() == *local {
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: 0,
                            line: stmt_idx,
                        });
                    }
                }
            }
        }
    }

    /// توليد قيود من Rvalue — مع تطبيق التباين (Variance) يطابق راست
    fn generate_constraints_for_rvalue(
        &mut self,
        constraints: &mut OutlivesConstraintSet,
        rvalue: &Rvalue,
        _dest: &Place,
        block_id: usize,
        stmt_idx: usize,
        mir: &MirFunction,
    ) {
        match rvalue {
            Rvalue::Borrow(_, kind, borrowed_place) => {
                // إنشاء استعارة: dest = &borrowed_place
                // القيد الأساسي: 'borrowed: 'borrow
                //
                // AO-LEGACY-BORROW-REGION-VID-COLLISION-01 (measured
                // 2026-11-10): this used `mir.borrows.len()` — the borrow
                // COUNT of the whole function — as the borrow's region id,
                // while the referent's id was the raw local number. Region
                // ids already come from two other namespaces: the universal
                // regions (0 = 'static, 1 = fn_body, 2+ = parameters) and
                // the local ids that the rest of this pass uses as
                // existential regions. In a function with exactly ONE borrow
                // the count is 1, which IS the fn_body region, so the
                // mutable-borrow invariance below compared fn_body against a
                // local id. A referent in local 0 or 1 then passed by
                // accidental identity with 'static / fn_body, and a referent
                // in local 2 or higher matched no relation and was rejected
                // with E40001 — the verdict depended on local numbering, not
                // on the program (two minimal SRP-01 witnesses prove both
                // halves). Re-base both ids ABOVE every universal region and
                // every local id, so the bookkeeping cannot alias another
                // region. These ids still carry no live points, exactly as
                // the old `borrows.len()` ids did: this repair removes the
                // aliasing, it does not add or relax an ownership rule.
                let num_universal = self.universal_regions.num_regions();
                let num_locals = mir.locals.len();
                let borrowed_local = borrowed_place.local();
                let borrowed_region = num_universal + borrowed_local;
                let borrow_index = mir
                    .borrows
                    .iter()
                    .position(|b| b.location.block == block_id && b.location.statement == stmt_idx)
                    .unwrap_or(0);
                let borrow_region = num_universal + num_locals + borrow_index;

                constraints.push(OutlivesConstraint {
                    sup: borrowed_region,
                    sub: borrow_region,
                    line: stmt_idx,
                });

                // تطبيق التباين حسب نوع الاستعارة — يطابق راست
                match kind {
                    BorrowKind::Shared => {
                        // &'a T — مغاير في 'a
                        // القيد: 'a ≤ 'borrow_region
                        // كافٍ — القيد المضاف أعلاه يغطي هذا
                        self.type_tests.add_region_outlives(
                            borrowed_region,
                            borrow_region,
                            format!(
                                "shared borrow covariant at block {}, stmt {}",
                                block_id, stmt_idx
                            ),
                        );
                    }
                    BorrowKind::Mutable => {
                        // &'a mut T — ثابت في 'a
                        // القيد: 'a = 'borrow_region (كلا الاتجاهين!)
                        // يجب إضافة القيد العكسي أيضاً
                        constraints.push(OutlivesConstraint {
                            sup: borrow_region,
                            sub: borrowed_region,
                            line: stmt_idx,
                        });

                        self.type_tests.add_region_outlives(
                            borrow_region,
                            borrowed_region,
                            format!(
                                "mutable borrow invariant (reverse) at block {}, stmt {}",
                                block_id, stmt_idx
                            ),
                        );
                    }
                }
            }
            Rvalue::Use(_, Operand::Move(_, src_place)) => {
                // نقل الملكية: dest = move src
                // ينهي أي استعارة على src
                let src_local = src_place.local();
                for (_borrow_id, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.place.local() == src_local {
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: 0, // end marker
                            line: stmt_idx,
                        });
                    }
                }
            }
            Rvalue::Use(_, Operand::Copy(_, src_place)) => {
                // نسخ القيمة: dest = copy src
                // لا ينهي borrows لكن يُولد قيد بقاء
                let src_local = src_place.local();
                for borrow in &mir.borrows {
                    if borrow.place.local() == src_local {
                        // القيد: borrow_region يجب أن يبقى حيّاً عند النسخ
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: borrow.region, // reflexive — يضمن الحياة
                            line: stmt_idx,
                        });
                    }
                }
            }
            Rvalue::Dereference(_, place) => {
                // *ptr — يجب أن ptr يشير إلى بيانات صالحة
                // ملاحظة: تمت إزالة اختبار نوع dereference لأنه استخدم LocalIds
                // كـ RegionVids مما أنتج إيجابيات خاطئة. التحقق من صحة
                // الاستعارات يُترك لنظام الملكية و borrow_check القياسي.
                let local = place.local();

                // إذا كان Dereference من mutable reference، القيد ثابت
                for borrow in &mir.borrows {
                    if borrow.place.local() == local && borrow.kind == BorrowKind::Mutable {
                        // قيد ثنائي الاتجاه للمرجع المتغير
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: local,
                            line: stmt_idx,
                        });
                        constraints.push(OutlivesConstraint {
                            sup: local,
                            sub: borrow.region,
                            line: stmt_idx,
                        });
                    }
                }
            }
            Rvalue::Cast(_, operand, _) => {
                // Cast — يحول النوع، القيد: المصدر يعيش بما فيه الكفاية
                if let Operand::Move(_, place) = operand {
                    let local = place.local();
                    for borrow in &mir.borrows {
                        if borrow.place.local() == local {
                            constraints.push(OutlivesConstraint {
                                sup: borrow.region,
                                sub: 0,
                                line: stmt_idx,
                            });
                        }
                    }
                }
            }
            Rvalue::Use(_, Operand::Constant(_, _)) => {
                // ثابت — لا يحتاج قيود
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                // عملية ثنائية — كل operand يجب أن يكون صالحاً
                self.check_operand_liveness(lhs, constraints, stmt_idx, mir);
                self.check_operand_liveness(rhs, constraints, stmt_idx, mir);
            }
            Rvalue::UnaryOp(_, _, operand) => {
                // عملية أحادية — operand يجب أن يكون صالحاً
                self.check_operand_liveness(operand, constraints, stmt_idx, mir);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                field: _,
                struct_type: _,
            } => {
                // وصول حقل — يحفظ borrows على الكائن
                // في راست: حقل من struct مُعار → القيد مغاير
                match object {
                    Operand::Move(_, place) => {
                        // نقل الكائن — ينهي borrows عليه
                        let local = place.local();
                        for borrow in &mir.borrows {
                            if borrow.place.local() == local {
                                constraints.push(OutlivesConstraint {
                                    sup: borrow.region,
                                    sub: 0,
                                    line: stmt_idx,
                                });
                            }
                        }
                    }
                    Operand::Copy(_, place) => {
                        // نسخ — يحافظ على borrows
                        let local = place.local();
                        for borrow in &mir.borrows {
                            if borrow.place.local() == local {
                                constraints.push(OutlivesConstraint {
                                    sup: borrow.region,
                                    sub: borrow.region,
                                    line: stmt_idx,
                                });
                            }
                        }
                    }
                    Operand::Constant(_, _) => {}
                }
            }
            Rvalue::StructConstruct {
                result_ty: _,
                struct_type: _,
                fields,
            } => {
                // بناء struct — كل operand يجب أن يكون صالحاً
                for (_, operand) in fields {
                    self.check_operand_liveness(operand, constraints, stmt_idx, mir);
                }
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                // VirtualCall - dynamic dispatch, check receiver, vtable, and args
                self.check_operand_liveness(
                    &Operand::Copy(TypeId(0), receiver.clone()),
                    constraints,
                    stmt_idx,
                    mir,
                );
                self.check_operand_liveness(
                    &Operand::Copy(TypeId(0), vtable.clone()),
                    constraints,
                    stmt_idx,
                    mir,
                );
                for arg in args {
                    self.check_operand_liveness(arg, constraints, stmt_idx, mir);
                }
            }
        }
    }

    /// فحص حياة operand — يولد قيود للـ borrows المستخدمة
    fn check_operand_liveness(
        &mut self,
        op: &Operand,
        constraints: &mut OutlivesConstraintSet,
        stmt_idx: usize,
        mir: &MirFunction,
    ) {
        match op {
            Operand::Move(_, place) => {
                let local = place.local();
                for borrow in &mir.borrows {
                    if borrow.place.local() == local {
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: 0,
                            line: stmt_idx,
                        });
                    }
                }
            }
            Operand::Copy(_, place) => {
                let local = place.local();
                for borrow in &mir.borrows {
                    if borrow.place.local() == local {
                        constraints.push(OutlivesConstraint {
                            sup: borrow.region,
                            sub: borrow.region,
                            line: stmt_idx,
                        });
                    }
                }
            }
            Operand::Constant(_, _) => {}
        }
    }

    /// توليد قيود من terminator
    fn generate_constraints_for_terminator(
        &mut self,
        constraints: &mut OutlivesConstraintSet,
        terminator: &Terminator,
        block_id: usize,
        stmt_idx: usize,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
    ) {
        match terminator {
            Terminator::Return { value } => {
                // إذا كان الإرجاع مرجعاً فعلاً، يجب أن يعيش أطول من الدالة.
                // مهم: مجرّد وجود استعارة على نفس المحلّي لا يعني أن الإرجاع
                // مرجع — يجب التحقق من أن نوع القيمة المُرجَعة مرجع (Ref)
                // أصلاً. بدون هذا الفحص يُصنَّف إرجاع بنية/قيمة بالقيمة
                // خطأً كإرجاع مرجع (إيجابية كاذبة).
                if let Some(Operand::Copy(ty, place)) = value {
                    let returns_reference = matches!(
                        semantic.type_id_to_shahin_type_opt(*ty),
                        Some(crate::semantic::ShahinType::Ref(_, _))
                    );
                    if returns_reference {
                        let local = place.local();
                        // التحقق: هل هذا مرجع لمتغير محلي؟
                        for borrow in &mir.borrows {
                            if borrow.place.local() == local {
                                // مرجع مُرجع: يجب أن البيانات المُشار إليها تعيش
                                self.type_tests.add_region_outlives(
                                    borrow.region,
                                    self.universal_regions.fr_fn_body,
                                    format!("return reference at block {}", block_id),
                                );
                            }
                        }
                    }
                }
            }
            Terminator::Call { args, .. } => {
                // استدعاء دالة: نقل أو استعارة المعاملات
                for arg in args {
                    if let Operand::Move(_, place) = arg {
                        let local = place.local();
                        // Move argument: end borrows on it
                        for borrow in &mir.borrows {
                            if borrow.place.local() == local {
                                constraints.push(OutlivesConstraint {
                                    sup: borrow.region,
                                    sub: 0,
                                    line: stmt_idx,
                                });
                            }
                        }
                    }
                }
            }
            // Tail Call — يطابق Rust: مثل Return للإبطال، ومثل Call للأنواع
            Terminator::TailCall { func, args } => {
                // استهلاك الدالة والمعاملات
                for op in std::iter::once(func).chain(args.iter()) {
                    if let Operand::Move(_, place) = op {
                        let local = place.local();
                        for borrow in &mir.borrows {
                            if borrow.place.local() == local {
                                constraints.push(OutlivesConstraint {
                                    sup: borrow.region,
                                    sub: 0,
                                    line: stmt_idx,
                                });
                            }
                        }
                    }
                }
                // فحص إبطال المتغيرات عند الخروج (مثل Return)
                // يُنفَّذ في run_combined_dataflow حيث borrow_liveness متاح
            }
            // Yield — يطابق Rust: التحقق من عدم وجود borrows عبر yield في coroutines قابلة للنقل
            Terminator::Yield { value, .. } => {
                // استهلاك القيمة المُرجعة
                if let Operand::Move(_, place) = value {
                    let local = place.local();
                    for borrow in &mir.borrows {
                        if borrow.place.local() == local {
                            constraints.push(OutlivesConstraint {
                                sup: borrow.region,
                                sub: 0,
                                line: stmt_idx,
                            });
                        }
                    }
                }
                // التحقق من عدم وجود borrows محلية عبر yield
                if let Some(ref coro_info) = mir.coroutine_info {
                    if coro_info.is_movable {
                        // الـ coroutines القابلة للنقل لا تستطيع حمل borrows عبر yield
                        self.check_no_borrows_across_yield(mir, block_id, stmt_idx);
                    }
                }
            }
            // Inline Assembly — يطابق Rust: استهلاك المدخلات، تعديل المخرجات
            Terminator::InlineAsm {
                operands,
                target: _,
                unwind: _,
                ..
            } => {
                for op in operands {
                    match op {
                        InlineAsmOperand::In { value, .. } => {
                            if let Operand::Move(_, place) = value {
                                let local = place.local();
                                for borrow in &mir.borrows {
                                    if borrow.place.local() == local {
                                        constraints.push(OutlivesConstraint {
                                            sup: borrow.region,
                                            sub: 0,
                                            line: stmt_idx,
                                        });
                                    }
                                }
                            }
                        }
                        InlineAsmOperand::Out { place, .. }
                        | InlineAsmOperand::InOut {
                            out_place: place, ..
                        } => {
                            if let Some(p) = place {
                                // إبطال borrows على مكان الإخراج
                                let local = p.local();
                                for borrow in &mir.borrows {
                                    if borrow.place.local() == local {
                                        constraints.push(OutlivesConstraint {
                                            sup: borrow.region,
                                            sub: 0,
                                            line: stmt_idx,
                                        });
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            // Coroutine Drop — إسقاط نهائي
            Terminator::CoroutineDrop { .. } => {
                // يُعالَج مثل Return — فحص الإبطال يُنفَّذ في run_combined_dataflow
            }
            _ => {}
        }
    }

    /// فحص الإبطالات عند الخروج من الدالة
    /// يطابق راست: يبلغ فقط إذا كان المرجع نفسه (قيمة الاستعارة) يهرب فعلاً
    /// مع قيمة الإرجاع/الذيل — لا يكفي أن الاستعارة "حيّة" عند الخروج، لأن
    /// استعارةً استُهلكت بـ `*مرجع` تُنتج قيمة منقولة/منسوخة وليست مرجعاً.
    fn check_invalidations_at_exit(
        &mut self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        block_id: usize,
        stmt_idx: usize,
        borrow_liveness: &[HashSet<usize>],
    ) {
        let block = &mir.blocks[block_id];
        let escaped = match &block.terminator {
            Terminator::Return { value } => {
                let operands: Vec<&Operand> = value.iter().collect();
                self.locals_escaping_through(mir, semantic, &operands)
            }
            Terminator::TailCall { func, args } => {
                let mut operands = vec![func];
                operands.extend(args.iter());
                self.locals_escaping_through(mir, semantic, &operands)
            }
            // إسقاط coroutine لا يُخرج أي قيمة إلى المتصل
            Terminator::CoroutineDrop { .. } => return,
            _ => return,
        };

        if escaped.is_empty() {
            return;
        }

        let location = Location {
            block: block_id,
            statement: stmt_idx,
        };

        // نتحقق فقط من borrows التي لا تزال حيّة في كتلة الخروج
        let live_borrows = &borrow_liveness[block_id];

        for &borrow_idx in live_borrows {
            let borrow = &mir.borrows[borrow_idx];
            let local = borrow.place.local();

            // المعاملات صالحة بعد الخروج (هي ملكية المتصل)
            if local < mir.param_count {
                continue;
            }

            // يجب أن تكون قيمة الاستعارة نفسها (المحلّي الحامل لها) هي
            // التي تهرب. استعارة حيّة لكن قيمتها لم تُرجع ليست مرجعاً معلقاً.
            let Some(holder) = Self::borrow_ref_local(mir, borrow) else {
                continue;
            };
            if !escaped.contains(&holder) {
                continue;
            }

            // `&*r` / `&r.حقل`: الأساس مرجع، فإن كان مشتقاً من معامل فبياناته
            // مملوكة للمتصل وليست محلية.
            if borrow
                .place
                .projection()
                .iter()
                .any(|p| matches!(p, Projection::Deref))
                && self.local_provenance_is_external(mir, local, &mut HashSet::new())
            {
                continue;
            }

            let var_name = crate::mir::local_subject_ar(
                mir.locals.get(local).and_then(|l| l.name.as_ref()),
                local,
            );

            self.errors.push(BorrowCheckError {
                kind: BorrowCheckErrorKind::ReturnReferenceToLocal,
                location,
                message: format!(
                    "مرجع معلق: الاستعارة على {} تعود إلى المتصل عبر المرجع المحلي في {}",
                    var_name,
                    borrow.location.describe_ar()
                ),
                suggestions: vec![
                    "لا تُرجع مراجع لمتغيرات محلية".to_string(),
                    "انقل الملكية بدلاً من الإقتراض".to_string(),
                    "تأكد من أن البيانات تعيش أطول من الدالة".to_string(),
                ],
            });
        }
    }

    /// جمع المحلّيات التي تتكوّن منها القيم الخارجة من الدالة.
    ///
    /// يبدأ من مواضع المعاملات المُخرَجة ثم يعود عبر النسخ/النقل إلى الخلف
    /// (Use/Cast/FieldAccess/Deref حين يحمل الناتج مرجعاً، وحقول بناء الهيكل).
    /// لا يعبر `Dereference` إلا إذا كان الناتج نفسه قد يحمل مرجعاً — ولذلك
    /// `*مرجع` الذي ينتج عدداً لا يُدخل `مرجع` في مجموعة الهاربين.
    fn locals_escaping_through(
        &self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        operands: &[&Operand],
    ) -> HashSet<LocalId> {
        let mut escaped: HashSet<LocalId> = HashSet::new();
        for op in operands {
            match op {
                Operand::Copy(_, place) | Operand::Move(_, place) => {
                    escaped.insert(place.local());
                }
                Operand::Constant(..) => {}
            }
        }
        if escaped.is_empty() {
            return escaped;
        }

        let mut changed = true;
        while changed {
            changed = false;
            for block in &mir.blocks {
                for instr in &block.instructions {
                    let Instruction::Assign(dest, rvalue) = instr else {
                        continue;
                    };
                    if !escaped.contains(&dest.local()) {
                        continue;
                    }
                    let dest_carries_ref =
                        self.local_type_may_carry_reference(mir, semantic, dest.local());
                    let mut absorb = |src: &Place, changed: &mut bool| {
                        if escaped.insert(src.local()) {
                            *changed = true;
                        }
                    };
                    match rvalue {
                        Rvalue::Use(_, Operand::Copy(_, src) | Operand::Move(_, src)) => {
                            absorb(src, &mut changed);
                        }
                        Rvalue::Cast(_, Operand::Copy(_, src) | Operand::Move(_, src), _)
                            if dest_carries_ref =>
                        {
                            absorb(src, &mut changed);
                        }
                        Rvalue::Dereference(_, src) if dest_carries_ref => {
                            absorb(src, &mut changed);
                        }
                        Rvalue::FieldAccess {
                            object: Operand::Copy(_, src) | Operand::Move(_, src),
                            ..
                        } if dest_carries_ref => {
                            absorb(src, &mut changed);
                        }
                        Rvalue::StructConstruct { fields, .. } => {
                            for (_, op) in fields {
                                if let Operand::Copy(_, src) | Operand::Move(_, src) = op {
                                    absorb(src, &mut changed);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        escaped
    }

    /// هل قد يحمل نوع هذا المحلّي مرجعاً (مباشرة أو داخل حقل/عنصر)؟
    fn local_type_may_carry_reference(
        &self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        local: LocalId,
    ) -> bool {
        mir.locals
            .get(local)
            .and_then(|decl| semantic.type_id_to_shahin_type_opt(decl.ty))
            .map(|ty| Self::shahin_type_may_carry_reference(&ty))
            .unwrap_or(true)
    }

    fn shahin_type_may_carry_reference(ty: &crate::semantic::ShahinType) -> bool {
        use crate::semantic::ShahinType;
        match ty {
            ShahinType::Ref(..) => true,
            ShahinType::Struct(_, fields) => fields
                .iter()
                .any(|(_, field_ty)| Self::shahin_type_may_carry_reference(field_ty)),
            ShahinType::Enum(_, variants) => variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|(_, field_ty)| Self::shahin_type_may_carry_reference(field_ty))
            }),
            ShahinType::Array(inner, _)
            | ShahinType::Optional(inner)
            | ShahinType::Region(inner) => Self::shahin_type_may_carry_reference(inner),
            ShahinType::Generic(_, args) => args.iter().any(Self::shahin_type_may_carry_reference),
            _ => false,
        }
    }

    /// هل قيمة هذا المحلّي مشتقة من معامل (أي أن بياناته خارج جسم الدالة)؟
    fn local_provenance_is_external(
        &self,
        mir: &MirFunction,
        local: LocalId,
        visiting: &mut HashSet<LocalId>,
    ) -> bool {
        if local < mir.param_count {
            return true;
        }
        if !visiting.insert(local) {
            return false;
        }
        for block in &mir.blocks {
            for instr in &block.instructions {
                let Instruction::Assign(dest, rvalue) = instr else {
                    continue;
                };
                if dest.local() != local {
                    continue;
                }
                match rvalue {
                    Rvalue::Use(_, Operand::Copy(_, src) | Operand::Move(_, src))
                    | Rvalue::Cast(_, Operand::Copy(_, src) | Operand::Move(_, src), _)
                    | Rvalue::Dereference(_, src) => {
                        if self.local_provenance_is_external(mir, src.local(), visiting) {
                            return true;
                        }
                    }
                    Rvalue::Borrow(_, _, place) => {
                        let base = place.local();
                        if base < mir.param_count {
                            return true;
                        }
                        let behind_deref = place
                            .projection()
                            .iter()
                            .any(|p| matches!(p, Projection::Deref));
                        if behind_deref && self.local_provenance_is_external(mir, base, visiting) {
                            return true;
                        }
                    }
                    Rvalue::FieldAccess {
                        object: Operand::Copy(_, src) | Operand::Move(_, src),
                        ..
                    } => {
                        if self.local_provenance_is_external(mir, src.local(), visiting) {
                            return true;
                        }
                    }
                    Rvalue::StructConstruct { fields, .. } => {
                        for (_, op) in fields {
                            if let Operand::Copy(_, src) | Operand::Move(_, src) = op {
                                if self.local_provenance_is_external(mir, src.local(), visiting) {
                                    return true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    }

    /// فحص عدم وجود borrows عبر yield — تحليل حقيقي يطابق راست
    ///
    /// في راست:
    /// 1. الـ coroutines القابلة للنقل (movable) لا تستطيع حمل borrows على بيانات محلية عبر yield
    ///    لأن الـ coroutine قد يُنقل في الذاكرة، مما يُبطل أي references داخلية
    /// 2. الـ coruples غير القابلة للنقل يمكنها حمل borrows لأنها لا تتحرك
    /// 3. borrows على المعاملات (upvars) مسموح بها لأنها خارج coroutine
    /// 4. نفحص كل borrow نشط في نقطة yield ونتحقق مما إذا كان على بيانات محلية
    fn check_no_borrows_across_yield(
        &mut self,
        mir: &MirFunction,
        block_id: usize,
        stmt_idx: usize,
    ) {
        // جمع المتغيرات المحلية المعلنة في هذه الدالة
        let locals_in_this_fn: HashSet<LocalId> = (mir.param_count..mir.locals.len()).collect();

        // جمع upvars (المتغيرات المُلتقطة من النطاق الخارجي)
        let upvars: HashSet<LocalId> = mir
            .coroutine_info
            .as_ref()
            .map(|ci| ci.upvars.iter().copied().collect())
            .unwrap_or_default();

        for borrow in &mir.borrows {
            let local = borrow.place.local();

            // تخطي borrows على المعاملات — مقبول
            if local < mir.param_count {
                continue;
            }

            // تخطي borrows على upvars — مقبول (بيانات خارجية)
            if upvars.contains(&local) {
                continue;
            }

            // هل هذا borrow على متغير محلي معلّن داخل الدالة؟
            if locals_in_this_fn.contains(&local) {
                // خطأ: borrow على بيانات محلية عبر yield
                let var_name = mir
                    .locals
                    .get(local)
                    .and_then(|l| l.name.as_ref())
                    .map(|s| s.as_str())
                    .unwrap_or("?");

                self.errors.push(BorrowCheckError {
                    kind: BorrowCheckErrorKind::BorrowConflict,
                    location: Location {
                        block: block_id,
                        statement: stmt_idx,
                    },
                    message: format!(
                        "لا يمكن حمل استعارة على '{}' (متغير محلي) عبر نقطة yield\
                         في coroutine قابلة للنقل — الـ coroutine قد يُنقل في الذاكرة",
                        var_name
                    ),
                    suggestions: vec![
                        format!("استخدم move(|...| ...) لنقل '{}' بدلاً من الاقتراض", var_name),
                        "أو أعد تصميم الكود لتجنب حمل borrow عبر yield".to_string(),
                        "أو استخدم pin!() مع coroutine غير قابل للنقل".to_string(),
                    ],
                });
            }

            // التحقق من المسار: إذا كان borrow على حقل من متغير محلي، فهذا أيضاً خطأ
            let Place::Local { ref projection, .. } = borrow.place;
            if !projection.is_empty() {
                // borrow على حقل — تحقق من أن الجذر محلي
                if locals_in_this_fn.contains(&local) && !upvars.contains(&local) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::BorrowConflict,
                        location: Location {
                            block: block_id,
                            statement: stmt_idx,
                        },
                        message: format!(
                            "لا يمكن حمل استعارة على حقل من متغير محلي عبر yield\
                                 في coroutine قابلة للنقل"
                        ),
                        suggestions: vec!["انقل القيمة إلى متغير جديد قبل yield".to_string()],
                    });
                }
            }
        }
    }

    /// تتبع حالة المتغيرات عبر نقاط yield — تحليل حقيقي
    ///
    /// في راست: كل متغير له حالة في كل نقطة yield:
    /// - LiveUpvar: متغير مُلتقط وحّي (لم يُنقل)
    /// - MaybeLive: قد يكون حيّاً (في فرع if)
    /// - Dead: ميت (تم نقله أو حذفه قبل yield)
    ///
    /// هذا يسمح لراست بمعرفة أي متغيرات يجب أن تُحفظ في حالة الـ coroutine
    #[allow(dead_code)]
    fn analyze_variable_states_across_yields(&mut self, mir: &MirFunction) -> Vec<YieldPointState> {
        let mut yield_states = Vec::new();

        // إذا لم يكن coroutine، لا شيء لتحليله
        let coro_info = match &mir.coroutine_info {
            Some(ci) => ci,
            None => return yield_states,
        };

        for yield_point in &coro_info.yield_points {
            let mut local_states = HashMap::new();

            // لكل متغير، تحقق من حالته في نقطة yield
            for local_id in 0..mir.locals.len() {
                let state = if local_id < mir.param_count {
                    VariableYieldState::LiveUpvar // المعاملات دائماً حيّة
                } else if coro_info.upvars.contains(&local_id) {
                    // هل تم نقل upvar؟
                    // نتحقق من خلال NLL — إذا تم نقل قبل yield فهو Dead
                    VariableYieldState::LiveUpvar // افتراضياً حيّ
                } else {
                    // متغير محلي — قد يكون حيّ أو ميت
                    // نتحقق مما إذا كان عليه borrow في نقطة yield
                    let has_borrow_at_yield = mir.borrows.iter().any(|b| {
                        b.place.local() == local_id
                            && b.location.block <= yield_point.location.block
                    });

                    if has_borrow_at_yield {
                        VariableYieldState::LiveUpvar
                    } else {
                        VariableYieldState::MaybeLive
                    }
                };

                local_states.insert(local_id, state);
            }

            yield_states.push(YieldPointState {
                yield_point: yield_point.location,
                local_states,
            });
        }

        yield_states
    }

    // ========================================================================
    // الخطوة 3: Drop Elaboration
    // ========================================================================

    /// تنفيذ الإسقاط المتقدم
    /// E3.3: Uses SemanticArena + InternPool instead of TypeContext.
    fn run_drop_elaboration(
        &self,
        mir: &mut MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        bool_type: TypeId,
    ) -> Vec<String> {
        crate::drop_elaboration::elaborate_drops(mir, semantic, bool_type)
    }

    // ========================================================================
    // الخطوة 4: تحليل NLL
    // ========================================================================

    /// تحليل Non-Lexical Lifetimes
    fn run_nll_analysis(&self, mir: &MirFunction) -> NllAnalyzer {
        let mut analyzer = NllAnalyzer::new();
        let cfg = mir.build_cfg();
        analyzer.analyze(mir, &cfg);
        analyzer
    }

    // ========================================================================
    // الخطوة 4b: تحليل البياناتي الموحد — يطابق Rust's BorrowckDomain
    //
    /// في راست: ثلاثة تحليلات تُدمج في تحليل واحد:
    /// 1. Borrow live/dead tracking (هل الاستعارة حيّة؟)
    /// 2. MaybeUninitializedPlaces (هل المكان قد يكون غير مُهيأ؟)
    /// 3. EverInitializedPlaces (هل المكان تم تهيئته مرة على الأقل؟)
    ///
    /// هذا يسمح باكتشاف:
    /// - استخدام متغير غير مُهيأ (من MaybeUninit)
    /// - نقل متغير مُعار (من BorrowLive + EverInit)
    /// - حذف متغير مُعار (من BorrowLive + Drop)
    // ========================================================================

    /// تحليل البياناتي الموحد
    ///
    /// Returns the block-entry borrow liveness map so the exit check can run
    /// AFTER region inference is solved (the exit check's region filter needs
    /// `self.region_inference`; running it here meant the filter was always
    /// skipped and every borrow live-in to a `Return` block was reported as
    /// dangling, even when it was consumed by a deref before the return).
    fn run_combined_dataflow(&mut self, mir: &MirFunction) -> Vec<HashSet<usize>> {
        let cfg = mir.build_cfg();
        let num_blocks = mir.blocks.len();

        // 1. تحليل MaybeUninitialized — هل المكان قد يكون غير مُهيأ؟
        let mut maybe_uninit: Vec<HashSet<LocalId>> = vec![HashSet::new(); num_blocks];
        self.compute_maybe_uninitialized(mir, &cfg, &mut maybe_uninit);

        // 2. تحليل EverInitialized — هل المكان تم تهيئته مرة على الأقل؟
        let mut ever_init: Vec<HashSet<LocalId>> = vec![HashSet::new(); num_blocks];
        self.compute_ever_initialized(mir, &cfg, &mut ever_init);

        // 3. تحليل BorrowLiveness — هل الاستعارة حيّة في كل نقطة؟
        let borrow_liveness = self.compute_borrow_liveness(mir, &cfg);

        // 4. دمج النتائج واكتشاف الأخطاء
        self.check_combined_dataflow_errors(mir, &maybe_uninit, &ever_init, &borrow_liveness);

        borrow_liveness
    }

    /// فحص الإبطالات عند الخروج من الدالة (بعد حل قيود المناطق).
    fn check_invalidations_at_all_exits(
        &mut self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        borrow_liveness: &[HashSet<usize>],
    ) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            match &block.terminator {
                Terminator::TailCall { .. } | Terminator::CoroutineDrop { .. } => {
                    self.check_invalidations_at_exit(mir, semantic, block_id, 0, borrow_liveness);
                }
                Terminator::Return { .. } => {
                    self.check_invalidations_at_exit(
                        mir,
                        semantic,
                        block_id,
                        block.instructions.len(),
                        borrow_liveness,
                    );
                }
                _ => {}
            }
        }
    }

    /// تحليل MaybeUninitializedPlaces
    /// يتتبع أي متغيرات قد تكون غير مُهيأة في كل كتلة
    /// Initialize بالمعاملات (المُهيأة تلقائياً) ثم propagate القيود
    fn compute_maybe_uninitialized(
        &self,
        mir: &MirFunction,
        cfg: &crate::mir::ControlFlowGraph,
        maybe_uninit: &mut Vec<HashSet<LocalId>>,
    ) {
        // البداية: المعاملات مُهيأة، الباقي غير مُهيأ — فقط بلوك الدخول
        // بلوكات أخرى تبدأ فارغة ويتم نشرها عبر CFG
        for local_id in mir.param_count..mir.locals.len() {
            maybe_uninit[mir.entry].insert(local_id);
        }

        // تمرير حتى الثبات
        let mut changed = true;
        let mut iterations = 0;
        let max_iter = mir.blocks.len() * 2; // Worst case convergence for worklist

        while changed && iterations < max_iter {
            changed = false;
            iterations += 1;

            for block_id in 0..mir.blocks.len() {
                let mut state = maybe_uninit[block_id].clone();

                // تطبيق instructions
                for instr in &mir.blocks[block_id].instructions {
                    match instr {
                        Instruction::Assign(place, _) => {
                            // تهيئة المكان — يزالة من MaybeUninit
                            state.remove(&place.local());
                        }
                        Instruction::Drop(place, _) => {
                            // حذف المكان — يُرجع إلى MaybeUninit
                            state.insert(place.local());
                        }
                        Instruction::StorageLive(local) => {
                            state.remove(local);
                        }
                        Instruction::StorageDead(_) => {
                            // StorageDead لا يُعيد إلى MaybeUninit لاستخدام NLL/Polonius
                        }
                    }
                }

                // Handle terminator effects (e.g., Call writes to destination)
                if let Terminator::Call {
                    destination: Some((dest, _)),
                    ..
                } = &mir.blocks[block_id].terminator
                {
                    state.remove(&dest.local());
                }

                // نشر إلى الخلفاء — يجب استخدام union (not intersection)
                // متغير غير مُهيأ إذا كان غير مُهيأ في أي مسار (union)
                // هذا يطابق راست: MaybeUninitializedPlaces uses union as meet operator
                for succ in cfg.successors(block_id) {
                    let old_len = maybe_uninit[*succ].len();
                    maybe_uninit[*succ] = maybe_uninit[*succ].union(&state).copied().collect();
                    if maybe_uninit[*succ].len() != old_len {
                        changed = true;
                    }
                }
            }
        }
    }

    /// تحليل EverInitializedPlaces
    /// يتتبع أي متغيرات تم تهيئتها مرة على الأقل في كل كتلة
    fn compute_ever_initialized(
        &self,
        mir: &MirFunction,
        cfg: &crate::mir::ControlFlowGraph,
        ever_init: &mut Vec<HashSet<LocalId>>,
    ) {
        // المعاملات مُهيأة دائماً
        for block_id in 0..mir.blocks.len() {
            for local_id in 0..mir.param_count {
                ever_init[block_id].insert(local_id);
            }
        }

        // تمرير حتى الثبات
        let mut changed = true;
        let mut iterations = 0;
        let max_iter = mir.blocks.len() * 2;
        while changed && iterations < max_iter {
            changed = false;
            iterations += 1;

            for block_id in 0..mir.blocks.len() {
                let mut state = ever_init[block_id].clone();

                // تطبيق instructions
                for instr in &mir.blocks[block_id].instructions {
                    match instr {
                        Instruction::Assign(place, _) => {
                            // تهيئة — يضاف إلى EverInit
                            if !state.contains(&place.local()) {
                                state.insert(place.local());
                            }
                        }
                        _ => {}
                    }
                }

                // نشر إلى الخلفاء (union)
                for succ in cfg.successors(block_id) {
                    let old_len = ever_init[*succ].len();
                    ever_init[*succ] = ever_init[*succ].union(&state).copied().collect();
                    if ever_init[*succ].len() != old_len {
                        changed = true;
                    }
                }
            }
        }
    }

    /// تحليل Borrow Liveness — تتبع حياة الاستعارات في كل كتلة
    /// يطابق راست: Borrows are KILLED when the borrowed place is overwritten,
    /// dropped, or StorageDead. They are PROPAGATED to successors otherwise.
    fn compute_borrow_liveness(
        &self,
        mir: &MirFunction,
        cfg: &crate::mir::ControlFlowGraph,
    ) -> Vec<HashSet<usize>> {
        let num_blocks = mir.blocks.len();
        let mut borrow_live: Vec<HashSet<usize>> = vec![HashSet::new(); num_blocks];

        // الاستعارات حيّة في الكتلة التي تم إنشاؤها فيها
        for (borrow_idx, borrow) in mir.borrows.iter().enumerate() {
            if borrow.location.block < num_blocks {
                borrow_live[borrow.location.block].insert(borrow_idx);
            }
        }

        // نشر إلى جميع الكتل مع القتل
        let mut changed = true;
        let mut iterations = 0;
        let max_iter = num_blocks * 2;
        while changed && iterations < max_iter {
            changed = false;
            iterations += 1;

            for block_id in 0..num_blocks {
                let mut state = borrow_live[block_id].clone();

                // تطبيق instructions — اقتتل borrows عند الكتابة/الحذف
                for instr in &mir.blocks[block_id].instructions {
                    match instr {
                        Instruction::Assign(place, _) => {
                            // كتابة على مكان = اقتتل borrows عليه
                            let killed =
                                Self::kill_borrows_on_place(&state, &mir.borrows, place, mir);
                            for kill in killed {
                                state.remove(&kill);
                            }
                        }
                        Instruction::Drop(place, _) => {
                            let killed =
                                Self::kill_borrows_on_place(&state, &mir.borrows, place, mir);
                            for kill in killed {
                                state.remove(&kill);
                            }
                        }
                        Instruction::StorageDead(local) => {
                            // StorageDead يقتل جميع borrows على هذا المتغير
                            state.retain(|&borrow_idx| {
                                mir.borrows[borrow_idx].place.local() != *local
                            });
                        }
                        _ => {}
                    }
                }

                // نشر إلى الخلفاء (بعد القتل)
                for succ in cfg.successors(block_id) {
                    for &borrow_idx in &state {
                        if !borrow_live[*succ].contains(&borrow_idx) {
                            borrow_live[*succ].insert(borrow_idx);
                            changed = true;
                        }
                    }
                }
            }
        }

        borrow_live
    }

    /// يقتل borrows على مكان معين — يطابق راست's kill_borrows_on_place
    /// إذا الكتابة/الحذف يتعارض مع المقترض Place، يُقتل الـ borrow
    fn kill_borrows_on_place(
        live_borrows: &HashSet<usize>,
        borrows: &[crate::mir::BorrowData],
        place: &Place,
        _mir: &MirFunction,
    ) -> Vec<usize> {
        let mut killed = Vec::new();
        for &borrow_idx in live_borrows {
            let borrow = &borrows[borrow_idx];
            // الـ borrow يُقتل إذا كان المكان المكتوب/المحذوف
            // يتعارض مع المكان المقترض
            if crate::polonius::places_conflict_mir(
                &borrow.place,
                place,
                crate::ownership::AccessDepth::Deep,
                crate::ownership::PlaceConflictBias::Overlap,
            ) {
                killed.push(borrow_idx);
            }
        }
        killed
    }

    /// إرجاع المحلّي المؤقّت الذي يخزّن قيمة الاستعارة (المرجع) لهذه الاستعارة،
    /// مشتقّاً من موقع إنشائها (`_t = &_src`). يُستخدم لإنهاء عمر الاستعارة
    /// عند موت تخزين مؤقّتها (`StorageDead`).
    fn borrow_ref_local(mir: &MirFunction, borrow: &crate::mir::BorrowData) -> Option<LocalId> {
        let blk = mir.blocks.get(borrow.location.block)?;
        let ins = blk.instructions.get(borrow.location.statement)?;
        match ins {
            Instruction::Assign(place, Rvalue::Borrow(_, _, _)) => Some(place.local()),
            _ => None,
        }
    }

    /// فحص أخطاء البياناتي الموحد — يطابق راست
    /// يجمع MaybeUninit + BorrowLive + EverInit لاكتشاف:
    /// 1. استخدام متغير غير مُهيأ
    /// 2. نقل متغير مُعار
    /// 3. drop متغير مُعار
    fn check_combined_dataflow_errors(
        &mut self,
        mir: &MirFunction,
        maybe_uninit: &[HashSet<LocalId>],
        _ever_init: &[HashSet<LocalId>],
        borrow_liveness: &[HashSet<usize>],
    ) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            // Per-instruction tracking of uninitialized state within the block
            let mut state: HashSet<LocalId> = maybe_uninit[block_id].clone();
            // تتبّع لكل تعليمة للاستعارات الحيّة داخل الكتلة.
            //
            // `borrow_liveness[block_id]` هي مجموعة مدخل الكتلة. نُحسّنها
            // تعليمةً بتعليمة كي لا تُحتسب استعارة مات تخزين مؤقّتها
            // (`StorageDead`) في نفس الكتلة حيّةً عند `Drop` لاحق. بدون هذا
            // يُبلَّغ عن إسقاط مُجدول يقع بعد موت تخزين الاستعارة خطأً
            // كـ«إسقاط مع استعارة نشطة».
            let mut live_borrows: HashSet<usize> = borrow_liveness[block_id].clone();
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                match instr {
                    Instruction::Assign(place, rvalue) => {
                        self.check_uses_against_uninit(rvalue, block_id, &state, mir);
                        state.remove(&place.local());
                        // الكتابة إلى مكان تُنهي الاستعارات المتعارضة معه.
                        let killed =
                            Self::kill_borrows_on_place(&live_borrows, &mir.borrows, place, mir);
                        for bi in killed {
                            live_borrows.remove(&bi);
                        }
                    }
                    Instruction::Drop(place, _) => {
                        state.insert(place.local());
                        let live_snapshot: Vec<usize> = live_borrows.iter().copied().collect();
                        for borrow_idx in live_snapshot {
                            if borrow_idx < mir.borrows.len() {
                                let borrow = &mir.borrows[borrow_idx];
                                if borrow.place.local() == place.local() {
                                    self.errors.push(BorrowCheckError {
                                        kind: BorrowCheckErrorKind::DropWhileBorrowed,
                                        location: Location {
                                            block: block_id,
                                            statement: 0,
                                        },
                                        message: format!(
                                            "drop على '{}' الذي عليه استعارة نشطة",
                                            mir.locals
                                                .get(place.local())
                                                .and_then(|l| l.name.as_ref())
                                                .map(|s| s.as_str())
                                                .unwrap_or("?")
                                        ),
                                        suggestions: vec!["انهي الاستعارة قبل drop".to_string()],
                                    });
                                }
                            }
                        }
                        // الإسقاط يُنهي الاستعارات المتعارضة.
                        let killed =
                            Self::kill_borrows_on_place(&live_borrows, &mir.borrows, place, mir);
                        for bi in killed {
                            live_borrows.remove(&bi);
                        }
                    }
                    Instruction::StorageLive(local) => {
                        state.remove(local);
                    }
                    Instruction::StorageDead(local) => {
                        // الاستعارة تموت عند موت تخزين مؤقّت مرجعها.
                        let dead_local = *local;
                        live_borrows.retain(|&bi| {
                            let borrow = match mir.borrows.get(bi) {
                                Some(b) => b,
                                None => return false,
                            };
                            // لا تقتل استعارة أُنشئت بعد هذه النقطة.
                            let created_before = borrow.location.block < block_id
                                || (borrow.location.block == block_id
                                    && borrow.location.statement < stmt_idx);
                            if !created_before {
                                return true;
                            }
                            Self::borrow_ref_local(mir, borrow) != Some(dead_local)
                        });
                    }
                }
            }
        }
    }

    /// فحص الاستخدامات ضد MaybeUninit — يطابق راست
    /// يفحص جميع أنواع Rvalue وليس فقط Move و Dereference
    fn check_uses_against_uninit(
        &mut self,
        rvalue: &Rvalue,
        block_id: usize,
        maybe_uninit: &HashSet<LocalId>,
        mir: &MirFunction,
    ) {
        // Helper: emit error for uninit use
        let mut check_local = |local: LocalId| {
            if maybe_uninit.contains(&local) {
                self.errors.push(BorrowCheckError {
                    kind: BorrowCheckErrorKind::UseOfUninitialized,
                    location: Location {
                        block: block_id,
                        statement: 0,
                    },
                    message: format!(
                        "استخدام متغير غير مُهيأ: {}",
                        mir.locals
                            .get(local)
                            .and_then(|l| l.name.as_ref())
                            .map(|s| s.as_str())
                            .unwrap_or("?")
                    ),
                    suggestions: vec!["قم بتهيئة المتغير قبل استخدامه".to_string()],
                });
            }
        };

        // Collect all locals used in this rvalue
        match rvalue {
            Rvalue::Use(_, op) => match op {
                Operand::Move(_, place) | Operand::Copy(_, place) => {
                    check_local(place.local());
                }
                Operand::Constant(_, _) => {}
            },
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                for op in [lhs, rhs] {
                    if let Operand::Move(_, place) | Operand::Copy(_, place) = op {
                        check_local(place.local());
                    }
                }
            }
            Rvalue::UnaryOp(_, _, op) => {
                if let Operand::Move(_, place) | Operand::Copy(_, place) = op {
                    check_local(place.local());
                }
            }
            Rvalue::Cast(_, op, _) => {
                if let Operand::Move(_, place) | Operand::Copy(_, place) = op {
                    check_local(place.local());
                }
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                if let Operand::Move(_, place) | Operand::Copy(_, place) = object {
                    check_local(place.local());
                }
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    if let Operand::Move(_, place) | Operand::Copy(_, place) = op {
                        check_local(place.local());
                    }
                }
            }
            Rvalue::Borrow(_, _, place) => {
                check_local(place.local());
            }
            Rvalue::Dereference(_, place) => {
                check_local(place.local());
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                check_local(receiver.local());
                check_local(vtable.local());
                for arg in args {
                    if let Operand::Move(_, place) | Operand::Copy(_, place) = arg {
                        check_local(place.local());
                    }
                }
            }
        }
    }

    // ========================================================================
    // الخطوة 5: استنتاج المنطقة
    // ========================================================================

    /// حل قيود المنطقة
    fn solve_region_constraints(
        &mut self,
        mut constraints: OutlivesConstraintSet,
        mir: &MirFunction,
    ) {
        let universal = self.universal_regions.universal_regions();
        // Merge universal region relations (e.g., 'static: 'param) into the constraint set
        // so the solver can propagate them correctly
        for c in self.universal_regions.outlives_relations().iter() {
            constraints.push(*c);
        }
        // Dynamic allocation: use the actual number of regions from universal regions
        // plus any existential regions implied by the constraints
        let max_constraint_id = constraints
            .iter()
            .map(|c| c.sup.max(c.sub))
            .max()
            .unwrap_or(0);
        let num_vars = self
            .universal_regions
            .num_regions()
            .max(max_constraint_id + 1);

        let mut ctx = RegionInferenceContext::new(constraints, universal, num_vars);

        // إضافة نقاط الحياة للمناطق العالمية
        // Universal regions are live at ALL points in the function
        for region in 0..self.universal_regions.num_regions() {
            if self.universal_regions.is_universal(region) {
                for block in 0..mir.blocks.len() {
                    let num_stmts = mir.blocks[block].instructions.len();
                    for stmt in 0..=num_stmts {
                        ctx.add_live_point(region, block, stmt);
                    }
                }
            }
        }

        // حل القيود
        ctx.solve();

        self.region_inference = Some(ctx);
    }

    // ========================================================================
    // الخطوة 6: تحليل Polonius
    // ========================================================================

    fn run_polonius_analysis(&mut self, mir: &MirFunction, fact_db: &FactDatabase) {
        let mut engine = PoloniusEngine::new(fact_db);
        let engine_errors = engine.analyze(mir);

        // تحويل أخطاء Polonius إلى BorrowCheckErrors.
        //
        // NLL is the canonical reporter on the compiler pipeline
        // (`nll::validate_nll_with_db`), which runs on the same MIR first; the
        // lowering stage drops a borrow-check error whose message is
        // byte-identical to one NLL already reported. The conversion stays here
        // because `borrow_check` is also a public API consumed directly (and
        // tested) without the NLL channel.
        for error in engine_errors {
            // Use-after-move has one canonical channel of its own
            // (`nll::validate_move_violations`, E30003), not this one.
            if error.kind == PoloniusErrorKind::UseAfterMove {
                continue;
            }
            let kind = match error.kind {
                PoloniusErrorKind::UseAfterMove => BorrowCheckErrorKind::UseAfterMove,
                PoloniusErrorKind::BorrowConflict => BorrowCheckErrorKind::BorrowConflict,
                PoloniusErrorKind::UseAfterDrop => BorrowCheckErrorKind::UseAfterDrop,
                PoloniusErrorKind::DanglingReference => BorrowCheckErrorKind::DanglingReference,
                PoloniusErrorKind::MoveWhileBorrowed => BorrowCheckErrorKind::MoveWhileBorrowed,
                PoloniusErrorKind::MutateWhileBorrowed => BorrowCheckErrorKind::MutateWhileBorrowed,
                PoloniusErrorKind::ReturnReferenceToLocal => {
                    BorrowCheckErrorKind::ReturnReferenceToLocal
                }
            };

            self.errors.push(BorrowCheckError {
                kind,
                location: error.location,
                message: error.message.clone(),
                suggestions: error.suggestions.clone(),
            });
        }
    }

    // ========================================================================
    // الخطوة 7: فحص الاستعارات الوهمية (Fake Borrows)
    // يطابق Rust's fake borrow handling لـ match guards
    // ========================================================================

    /// إضافة استعارات وهمية لـ match guards
    pub fn add_fake_borrow_for_match(
        &mut self,
        place: Place,
        kind: FakeBorrowKind,
        location: Location,
    ) {
        self.fake_borrows.add(place, kind, location);
    }

    /// توليد استعارات وهمية تلقائياً من الأنماط — يطابق راست
    ///
    /// في راست: عندما يكون لديك match مع guard:
    /// ```ignore
    /// match x {
    ///     _ if condition(x) => { ... }
    ///     _ => {}
    /// }
    /// ```
    /// راست تُنشئ استعارة وهمية على `x` لمنع تعديله أثناء evaluation الشرط
    ///
    /// النوع:
    /// - Deep: يمنع التعديل الكامل للمكان (مثل match guard يستخدم المتغير)
    /// - Shallow: يمنع التعديل المباشر فقط (مثل guards تتحقق فقط من الحقول)
    pub fn generate_fake_borrows_from_match_guards(&mut self, mir: &MirFunction) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            // البحث عن SwitchInt التي تمثل match
            if let Terminator::SwitchInt { discr, .. } = &block.terminator {
                // هل هذا switch يتبعه guard؟
                // نتحقق مما إذا كان هناك تشعب بعد الشرط
                let mut has_guard_like_pattern = false;

                // البحث عن instruction يستخدم Discr قبل SwitchInt
                for instr in &block.instructions {
                    match instr {
                        Instruction::Assign(_, rvalue) => {
                            // إذا كان Rvalue يقرأ من مكان Discr، قد يكون guard
                            if let Rvalue::Use(_, Operand::Copy(_, p))
                            | Rvalue::Use(_, Operand::Move(_, p)) = rvalue
                            {
                                if let Operand::Copy(_, discr_place)
                                | Operand::Move(_, discr_place) = discr
                                {
                                    if p.local() == discr_place.local() {
                                        has_guard_like_pattern = true;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }

                if has_guard_like_pattern {
                    // توليد fake borrow على المكان المُفحص
                    let location = Location {
                        block: block_id,
                        statement: block.instructions.len(), // بعد instruction، قبل terminator
                    };

                    if let Operand::Copy(_, place) | Operand::Move(_, place) = discr {
                        // Deep fake borrow — يمنع التعديل الكامل
                        self.fake_borrows
                            .add(place.clone(), FakeBorrowKind::Deep, location);

                        // Shallow fake borrow على كل حقل من Discr
                        // هذا يسمح بتعديل الحقول غير المستخدمة في guard
                        self.fake_borrows
                            .add(place.clone(), FakeBorrowKind::Shallow, location);
                    }
                }
            }
        }
    }

    /// فحص انتهاكات الاستعارات الوهمية — تحليل حقيقي
    fn check_fake_borrow_violations(&mut self, mir: &MirFunction) {
        // توليد fake borrows أولاً
        self.generate_fake_borrows_from_match_guards(mir);

        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                match instr {
                    Instruction::Assign(place, rvalue) => {
                        // هل هذا تعديل (وليس إنشاء borrow)؟
                        let is_modification = !matches!(rvalue, Rvalue::Borrow(_, _, _));

                        if is_modification {
                            // Deep fake borrow: يمنع التعديل الكامل
                            if self.fake_borrows.is_deep_fake_borrowed(place, &location) {
                                self.errors.push(BorrowCheckError {
                                    kind: BorrowCheckErrorKind::FakeBorrowViolation,
                                    location,
                                    message: format!(
                                        "لا يمكن تعديل '{}' — مُعار وهمياً (عميق) في match guard",
                                        mir.locals
                                            .get(place.local())
                                            .and_then(|l| l.name.as_ref())
                                            .map(|s| s.as_str())
                                            .unwrap_or("?")
                                    ),
                                    suggestions: vec![
                                        "لا تعدل المتغير المستخدم في شرط match".to_string(),
                                        "أو انقل الشرط إلى متغير منفصل".to_string(),
                                    ],
                                });
                            }

                            // Shallow fake borrow: يمنع التعديل المباشر فقط
                            if self.fake_borrows.is_shallow_fake_borrowed(place, &location) {
                                // التعديل المباشر على الجذر ممنوع
                                // لكن تعديل الحقول الفرعية مسموح
                                let Place::Local { ref projection, .. } = place;
                                if projection.is_empty() {
                                    self.errors.push(BorrowCheckError {
                                            kind: BorrowCheckErrorKind::FakeBorrowViolation,
                                            location,
                                            message: format!(
                                                "لا يمكن تعديل '{}' مباشرة — مُعار وهمياً (ضحل) في match guard",
                                                mir.locals
                                                    .get(place.local())
                                                    .and_then(|l| l.name.as_ref())
                                                    .map(|s| s.as_str())
                                                    .unwrap_or("?")
                                            ),
                                            suggestions: vec![
                                                "تعديل الحقول الفرعية مسموح، لكن لا تعدل الجذر".to_string(),
                                            ],
                                        });
                                }
                            }
                        }
                    }
                    Instruction::Drop(place, _) => {
                        // Drop يُعامل كتعديل للغرض fake borrows
                        if self.fake_borrows.is_fake_borrowed(place, &location) {
                            self.errors.push(BorrowCheckError {
                                kind: BorrowCheckErrorKind::FakeBorrowViolation,
                                location,
                                message: format!(
                                    "لا يمكن حذف '{}' — مُعار وهمياً في match guard",
                                    mir.locals
                                        .get(place.local())
                                        .and_then(|l| l.name.as_ref())
                                        .map(|s| s.as_str())
                                        .unwrap_or("?")
                                ),
                                suggestions: vec![
                                    "لا تستخدم drop على متغير في match guard".to_string()
                                ],
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // ========================================================================
    // الخطوة 8: التحقق من TypeTests
    // ========================================================================

    fn verify_type_tests(&mut self) {
        if let Some(ref regioncx) = self.region_inference {
            let errors = self.type_tests.verify_all(regioncx);
            for msg in errors {
                self.errors.push(BorrowCheckError {
                    kind: BorrowCheckErrorKind::RegionConstraintViolation,
                    location: Location {
                        block: 0,
                        statement: 0,
                    },
                    message: msg,
                    suggestions: vec!["تأكد من أن البيانات تعيش بما فيه الكفاية".to_string()],
                });
            }
        }
    }

    // ========================================================================
    // الخطوة 9: التحقق من المناطق العالمية
    // ========================================================================

    fn verify_universal_regions(&mut self) {
        if let Some(ref regioncx) = self.region_inference {
            let errors = self.universal_regions.verify(regioncx);
            for msg in errors {
                self.errors.push(BorrowCheckError {
                    kind: BorrowCheckErrorKind::RegionConstraintViolation,
                    location: Location {
                        block: 0,
                        statement: 0,
                    },
                    message: msg,
                    suggestions: vec!["تأكد من أن المناطق العالمية محققة".to_string()],
                });
            }
        }
    }

    // ========================================================================
    // الخطوة 10: Kill Borrows on Place Overwrite
    // ========================================================================

    fn check_place_overwrites(&mut self, mir: &MirFunction) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                if let Instruction::Assign(place, rvalue) = instr {
                    // Skip if this is a borrow (not an overwrite)
                    if matches!(rvalue, Rvalue::Borrow(_, _, _)) {
                        continue;
                    }

                    // Check if any borrows conflict with this overwrite
                    let write_local = place.local();
                    for borrow in &mir.borrows {
                        if borrow.place.local() != write_local {
                            continue;
                        }

                        // Skip borrows that haven't been created yet (they come after this instruction)
                        if borrow.location.block > location.block
                            || (borrow.location.block == location.block
                                && borrow.location.statement > location.statement)
                        {
                            continue;
                        }

                        // Check if write conflicts with borrow using projection analysis
                        let conflicts =
                            polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind);

                        if conflicts {
                            // For mutable borrows, this is an error
                            // For shared borrows, writing through the parent kills the borrow
                            if borrow.kind == BorrowKind::Mutable {
                                self.errors.push(BorrowCheckError {
                                    kind: BorrowCheckErrorKind::MutateWhileBorrowed,
                                    location,
                                    message: format!(
                                        "لا يمكن تعديل المتغير {} الذي لديه استعارة متغيرة",
                                        mir.locals
                                            .get(write_local)
                                            .and_then(|l| l.name.as_ref())
                                            .map(|s| s.as_str())
                                            .unwrap_or("?")
                                    ),
                                    suggestions: vec![
                                        "انهي الاستعارة المتغيرة قبل التعديل".to_string()
                                    ],
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // ========================================================================
    // التشغيل الرئيسي — Pipeline الكامل
    // ========================================================================

    /// تشغيل الفحص الكامل — هذا هو المدخل الرئيسي
    ///
    /// يطابق `borrowck_fns` في Rust
    /// E3.3: Uses SemanticArena + InternPool instead of TypeContext.
    pub fn check(
        &mut self,
        mir: &mut MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        bool_type: TypeId,
    ) -> BorrowCheckResult {
        self.errors.clear();
        self.warnings.clear();

        // الخطوة 1: بناء المناطق العالمية
        self.build_universal_regions(mir);

        // الخطوة 2: توليد القيود من MIR
        let constraints = self.generate_constraints(mir, semantic);

        // الخطوة 3: Drop Elaboration
        // Drop elaboration is part of the safety proof. Propagate unsupported
        // MaybeInit destruction instead of allowing this pass to fail open —
        // but only for a message this pass itself PRODUCED. The carrier runs an
        // elaboration pass of its own before this one (and reports its own
        // findings); re-raising those here would reject a function twice for a
        // failure that this pass, with full per-point state, resolves.
        let drop_errors = self.run_drop_elaboration(mir, semantic, bool_type);
        for message in drop_errors {
            self.errors.push(BorrowCheckError {
                kind: BorrowCheckErrorKind::TypeError,
                location: Location {
                    block: mir.entry,
                    statement: 0,
                },
                message,
                suggestions: vec![
                    "Initialize or move the value consistently on every control-flow path".into(),
                ],
            });
        }

        // الخطوة 4: تحليل NLL
        let _nll_analyzer = self.run_nll_analysis(mir);

        // الخطوة 4b: تحليل البياناتي الموحد (Borrows + MaybeUninit + EverInit)
        let borrow_liveness = self.run_combined_dataflow(mir);

        // الخطوة 5: استنتاج المنطقة وحل القيود
        self.solve_region_constraints(constraints.clone(), mir);

        // الخطوة 5b: فحص الإبطالات عند الخروج — بعد حل المناطق حتى يكون
        // مرشّح `outlives_satisfied` متاحاً (كان يُتخطّى دائماً قبله).
        self.check_invalidations_at_all_exits(mir, semantic, &borrow_liveness);

        // الخطوة 6: تحليل Polonius (يستخدم FactDatabase)
        let fact_db = FactDatabase::build_from_mir(mir);
        self.run_polonius_analysis(mir, &fact_db);

        // الخطوة 7: فحص الاستعارات الوهمية
        self.check_fake_borrow_violations(mir);

        // الخطوة 8: التحقق من TypeTests
        self.verify_type_tests();

        // الخطوة 9: التحقق من المناطق العالمية
        self.verify_universal_regions();

        // الخطوة 10: فحص الكتابة فوق الأماكن
        self.check_place_overwrites(mir);

        // الخطوة 11: التحقق من الإرجاعات المبكرة (dangling on scope exit)
        self.check_dangling_on_return(mir);

        // الخطوة 12: التحقق من استخدام المتغيرات غير المُهيئة
        self.check_uninitialized_uses(mir);

        // الخطوة 13: التحقق من الأنواع المعتمة (impl Trait)
        self.check_opaque_types(mir);

        // الخطوة 14: التحقق من الثوابت المُرقّة
        self.check_promoted_constants(mir, semantic, bool_type);

        // الخطوة 15: التحقق من متطلبات closure
        self.check_closure_requirements();

        self.has_run = true;

        // بناء النتيجة
        let is_clean = self.errors.is_empty();
        BorrowCheckResult {
            is_clean,
            errors: self.errors.clone(),
            warnings: self.warnings.clone(),
            stats: BorrowCheckStats {
                num_locals: mir.locals.len(),
                num_blocks: mir.blocks.len(),
                num_borrows: mir.borrows.len(),
                num_universal_regions: self.universal_regions.num_regions(),
                num_constraints: constraints.len(),
                num_errors: self.errors.len(),
                num_warnings: self.warnings.len(),
            },
        }
    }

    /// التحقق من المراجع المعلقة عند الإرجاع
    fn check_dangling_on_return(&mut self, mir: &MirFunction) {
        let cfg = mir.build_cfg();
        // compute reverse reachability: for each block, which blocks can reach it
        let n_blocks = mir.blocks.len();
        let mut reaches_return: Vec<Vec<bool>> = vec![vec![false; n_blocks]; n_blocks];
        for start in 0..n_blocks {
            let mut visited = vec![false; n_blocks];
            let mut stack = vec![start];
            while let Some(b) = stack.pop() {
                if visited[b] {
                    continue;
                }
                visited[b] = true;
                reaches_return[start][b] = true;
                for &succ in cfg.successors(b) {
                    if !visited[succ] {
                        stack.push(succ);
                    }
                }
            }
        }

        for (block_id, block) in mir.blocks.iter().enumerate() {
            if let Terminator::Return { value } = &block.terminator {
                let return_place = match value {
                    Some(Operand::Copy(_, place)) | Some(Operand::Move(_, place)) => Some(place),
                    _ => None,
                };

                if let Some(place) = return_place {
                    let local = place.local();
                    for borrow in &mir.borrows {
                        if borrow.place.local() == local {
                            for (bid, b) in mir.blocks.iter().enumerate() {
                                for (sid, instr) in b.instructions.iter().enumerate() {
                                    if let Instruction::Drop(drop_place, _) = instr {
                                        if drop_place.local() == local
                                            && reaches_return[bid][block_id]
                                        {
                                            self.errors.push(BorrowCheckError {
                                                kind: BorrowCheckErrorKind::DanglingReference,
                                                location: Location {
                                                    block: block_id,
                                                    statement: block.instructions.len(),
                                                },
                                                message: format!(
                                                    "مرجع معلق: المتغير {} يُحذف في block {} stmt {} لكن يتم إرجاع مرجع له",
                                                    local, bid, sid
                                                ),
                                                suggestions: vec![
                                                    "انقل الملكية بدلاً من إرجاع مرجع".to_string(),
                                                    "تأكد من أن البيانات تعيش أطول من المرجع".to_string(),
                                                ],
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// التحقق من استخدام المتغيرات غير المُهيئة
    /// يطابق راست: يستخدم تحليل بياناتي (MaybeUninit) بدلاً من فحص خطي
    fn check_uninitialized_uses(&mut self, mir: &MirFunction) {
        // استخدم تحليل البياناتي الصحيح بدلاً من الفحص الخطي
        let cfg = mir.build_cfg();
        let num_blocks = mir.blocks.len();

        // حساب MaybeUninitialized عبر CFG (union meet)
        let mut maybe_uninit: Vec<HashSet<LocalId>> = vec![HashSet::new(); num_blocks];
        // المعاملات مُهيئة — فقط بلوك الدخول يبدأ بكل المتغيرات غير المُهيأة
        // بلوكات أخرى تبدأ فارغة ويتم نشرها عبر CFG
        for local_id in mir.param_count..mir.locals.len() {
            maybe_uninit[mir.entry].insert(local_id);
        }

        // نشر حتى الثبات
        let mut changed = true;
        let mut iterations = 0;
        while changed && iterations < num_blocks * 2 {
            changed = false;
            iterations += 1;
            for block_id in 0..num_blocks {
                let mut state = maybe_uninit[block_id].clone();
                for instr in &mir.blocks[block_id].instructions {
                    match instr {
                        Instruction::Assign(place, _) => {
                            state.remove(&place.local());
                        }
                        Instruction::Drop(place, _) => {
                            state.insert(place.local());
                        }
                        Instruction::StorageLive(l) => {
                            state.remove(l);
                        }
                        Instruction::StorageDead(_) => {} // StorageDead لا يُعيد إلى MaybeUninit
                    }
                }
                // Handle terminator effects (e.g., Call writes to destination)
                if let Terminator::Call {
                    destination: Some((dest, _)),
                    ..
                } = &mir.blocks[block_id].terminator
                {
                    state.remove(&dest.local());
                }
                for succ in cfg.successors(block_id) {
                    let old_len = maybe_uninit[*succ].len();
                    maybe_uninit[*succ] = maybe_uninit[*succ].union(&state).copied().collect();
                    if maybe_uninit[*succ].len() != old_len {
                        changed = true;
                    }
                }
            }
        }

        // الآن فحص كل استخدام ضد MaybeUninit
        for (block_id, block) in mir.blocks.iter().enumerate() {
            let mut local_uninit = maybe_uninit[block_id].clone();
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                match instr {
                    Instruction::Assign(place, rvalue) => {
                        // فحص rvalue ضد uninit
                        self.check_rvalue_init(rvalue, &local_uninit, location, mir);
                        // التهيئة تزيل من uninit
                        local_uninit.remove(&place.local());
                    }
                    Instruction::StorageLive(local) => {
                        local_uninit.remove(local);
                    }
                    Instruction::StorageDead(_) => {} // StorageDead لا يُعيد إلى MaybeUninit
                    Instruction::Drop(place, _) => {
                        local_uninit.insert(place.local());
                    }
                }
            }
            // Handle terminator effects
            if let Terminator::Call {
                destination: Some((dest, _)),
                ..
            } = &block.terminator
            {
                local_uninit.remove(&dest.local());
            }
        }
    }

    /// التحقق من تهيئة Rvalue — يفحص جميع أنواع Rvalue
    fn check_rvalue_init(
        &mut self,
        rvalue: &Rvalue,
        initialized: &HashSet<LocalId>,
        location: Location,
        mir: &MirFunction,
    ) {
        match rvalue {
            Rvalue::Use(_, op) => {
                self.check_operand_init(op, initialized, location, mir);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.check_operand_init(lhs, initialized, location, mir);
                self.check_operand_init(rhs, initialized, location, mir);
            }
            Rvalue::UnaryOp(_, _, op) => {
                self.check_operand_init(op, initialized, location, mir);
            }
            Rvalue::Cast(_, op, _) => {
                self.check_operand_init(op, initialized, location, mir);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.check_operand_init(object, initialized, location, mir);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.check_operand_init(op, initialized, location, mir);
                }
            }
            Rvalue::Borrow(_, _, place) => {
                if initialized.contains(&place.local()) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::UseOfUninitialized,
                        location,
                        message: format!(
                            "اقتراض متغير غير مُهيأ: {}",
                            mir.locals
                                .get(place.local())
                                .and_then(|l| l.name.as_ref())
                                .map(|s| s.as_str())
                                .unwrap_or("?")
                        ),
                        suggestions: vec!["قم بتهيئة المتغير قبل اقتراضه".to_string()],
                    });
                }
            }
            Rvalue::Dereference(_, place) => {
                if initialized.contains(&place.local()) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::UseOfUninitialized,
                        location,
                        message: "إلغاء إشارة لمغير غير مُهيأ".to_string(),
                        suggestions: vec!["قم بتهيئة المؤشر قبل إلغاء الإشارة".to_string()],
                    });
                }
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                if initialized.contains(&receiver.local()) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::UseOfUninitialized,
                        location,
                        message: "VirtualCall على receiver غير مُهيأ".to_string(),
                        suggestions: vec!["قم بتهيئة trait object قبل استخدامه".to_string()],
                    });
                }
                if initialized.contains(&vtable.local()) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::UseOfUninitialized,
                        location,
                        message: "VirtualCall على vtable غير مُهيأ".to_string(),
                        suggestions: vec!["قم بتهيئة vtable قبل استخدامه".to_string()],
                    });
                }
                for arg in args {
                    self.check_operand_init(arg, initialized, location, mir);
                }
            }
        }
    }

    /// التحقق من تهيئة Operand — يفحص Move AND Copy
    fn check_operand_init(
        &mut self,
        op: &Operand,
        initialized: &HashSet<LocalId>,
        location: Location,
        _mir: &MirFunction,
    ) {
        match op {
            Operand::Move(_, place) | Operand::Copy(_, place) => {
                if initialized.contains(&place.local()) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::UseOfUninitialized,
                        location,
                        message: format!(
                            "استخدام متغير غير مُهيأ: {}",
                            _mir.locals
                                .get(place.local())
                                .and_then(|l| l.name.as_ref())
                                .map(|s| s.as_str())
                                .unwrap_or("?")
                        ),
                        suggestions: vec!["قم بتهيئة المتغير قبل استخدامه".to_string()],
                    });
                }
            }
            Operand::Constant(_, _) => {}
        }
    }

    // ========================================================================
    // واجهات عامة
    // ========================================================================

    /// إضافة منطقة مبكرة الربط
    pub fn add_early_bound_region(&mut self, name: Option<String>) -> usize {
        self.universal_regions.add_early_bound_region(name)
    }

    /// إضافة اختبار بقاء نوع
    pub fn add_type_test(&mut self, regions: Vec<usize>, lower_bound: usize, origin: String) {
        self.type_tests
            .add_type_outlives(regions, lower_bound, origin);
    }

    /// إضافة متطلب closure
    pub fn add_closure_requirement(
        &mut self,
        region: usize,
        lower_bound: usize,
        point: Option<(usize, usize)>,
    ) {
        self.closure_requirements
            .add_region_requirement(region, lower_bound, point);
    }

    /// تطبيق متطلبات Closure على دالة أم
    pub fn propagate_closure_requirements(
        &self,
        parent_regioncx: &mut RegionInferenceContext,
        region_mapping: &HashMap<usize, usize>,
    ) -> Vec<String> {
        self.closure_requirements
            .apply_to_parent(parent_regioncx, region_mapping)
    }

    /// التحقق من أن الفحص نظيف
    pub fn is_clean(&self) -> bool {
        self.has_run && self.errors.is_empty()
    }

    /// الحصول على الأخطاء
    pub fn errors(&self) -> &[BorrowCheckError] {
        &self.errors
    }

    /// الحصول على تحذيرات
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    // ========================================================================
    // الخطوة 13: التحقق من الأنواع المعتمة (Opaque Types / impl Trait)
    // يطابق Rust's opaque type validation
    // ========================================================================

    /// التحقق من الأنواع المعتمة — تحليل حقيقي يطابق راست
    ///
    /// في راست:
    /// 1. كل opaque type له defining scope واحد فقط
    /// 2. في ذلك النطاق، يجب أن يكشف النوع الخفي مرة واحدة
    /// 3. جميع الاستخدامات الأخرى يجب أن تتطابق مع ذلك النوع
    /// 4. المناطق في النوع الخفي يجب أن تحقق قيود البقاء
    fn check_opaque_types(&mut self, mir: &MirFunction) {
        // جمع الاستخدامات المُعرّفة لكل opaque type
        let mut defining_uses: HashMap<usize, Vec<&OpaqueTypeDef>> = HashMap::new();
        let mut hidden_types: HashMap<usize, TypeId> = HashMap::new();

        // المرحلة 1: جمع الاستخدامات المُعرّفة واكتشاف النوع الخفي
        for opaque in &mir.opaque_types {
            if opaque.is_defining_use {
                defining_uses
                    .entry(opaque.def_id)
                    .or_insert_with(Vec::new)
                    .push(opaque);

                // اكتشاف النوع الخفي — يجب أن يكون متسقاً
                if let Some(hidden) = opaque.hidden_type {
                    if let Some(&existing) = hidden_types.get(&opaque.def_id) {
                        // خطأ: نوعان مختلفان لنفس opaque type
                        if existing != hidden {
                            self.errors.push(BorrowCheckError {
                                kind: BorrowCheckErrorKind::TypeError,
                                location: opaque.defining_location.unwrap_or(Location {
                                    block: 0,
                                    statement: 0,
                                }),
                                message: format!(
                                    "الأنواع الخفية المكتشفة لنفس النوع المعتمد '{}' غير متوافقة",
                                    opaque.name
                                ),
                                suggestions: vec![
                                    "تأكد من أن جميع الطرق المُرجعة تُرجع نفس النوع".to_string(),
                                    format!(
                                        "النوع السابق: {:?}، النوع الحالي: {:?}",
                                        existing, hidden
                                    ),
                                ],
                            });
                        }
                    } else {
                        hidden_types.insert(opaque.def_id, hidden);
                    }
                } else {
                    // خطأ: استخدام مُعرّف بدون نوع خفي
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::TypeError,
                        location: opaque.defining_location.unwrap_or(Location {
                            block: 0,
                            statement: 0,
                        }),
                        message: format!(
                            "النوع المعتمد '{}' هو استخدام مُعرّف لكنه لا يكشف عن نوع خفي",
                            opaque.name
                        ),
                        suggestions: vec![
                            "تأكد من أن هذا الاستخدام المُعرّف يكشف نوعاً محدداً".to_string()
                        ],
                    });
                }
            }
        }

        // المرحلة 2: التحقق من أن كل opaque type له استخدام مُعرّف واحد فقط
        for (_def_id, uses) in &defining_uses {
            if uses.len() > 1 {
                let opaque_name = uses[0].name.clone();
                self.errors.push(BorrowCheckError {
                    kind: BorrowCheckErrorKind::TypeError,
                    location: uses[1].defining_location.unwrap_or(Location {
                        block: 0,
                        statement: 0,
                    }),
                    message: format!(
                        "النوع المعتمد '{}' له {} استخدامات مُعرّفة — يجب أن يكون واحداً فقط",
                        opaque_name,
                        uses.len()
                    ),
                    suggestions: vec![
                        "في راست، كل impl Trait يجب أن يكون له defining scope واحد".to_string(),
                        "لا تحدد النوع الخفي في أكثر من مكان".to_string(),
                    ],
                });
            }
        }

        // المرحلة 3: التحقق من الاستخدامات غير المُعرّفة
        for opaque in &mir.opaque_types {
            if !opaque.is_defining_use {
                // هل لهذا النوع استخدام مُعرّف؟
                if !hidden_types.contains_key(&opaque.def_id) {
                    self.errors.push(BorrowCheckError {
                        kind: BorrowCheckErrorKind::TypeError,
                        location: opaque.defining_location.unwrap_or(Location {
                            block: 0,
                            statement: 0,
                        }),
                        message: format!(
                            "الاستخدام غير المُعرّف للنوع المعتمد '{}' — لا يوجد استخدام مُعرّف يحدد النوع الخفي",
                            opaque.name
                        ),
                        suggestions: vec![
                            "أضف استخداماً مُعرّفاً يحدد النوع الخفي".to_string(),
                        ],
                    });
                }
                // في استخدام غير مُعرّف: النوع الخفي إذا موجود يجب أن يتطابق
                if let (Some(hidden), Some(&def_hidden)) =
                    (opaque.hidden_type, hidden_types.get(&opaque.def_id))
                {
                    if hidden != def_hidden {
                        self.errors.push(BorrowCheckError {
                            kind: BorrowCheckErrorKind::TypeError,
                            location: opaque.defining_location.unwrap_or(Location {
                                block: 0,
                                statement: 0,
                            }),
                            message: format!(
                                "النوع المعتمد '{}' في استخدام غير مُعرّف يكشف نوعاً مختلفاً عن الاستخدام المُعرّف",
                                opaque.name
                            ),
                            suggestions: vec![
                                format!("النوع المتوقع: {:?}", def_hidden),
                                format!("النوع المكتشف: {:?}", hidden),
                            ],
                        });
                    }
                }
            }
        }

        // المرحلة 4: التحقق من قيود البقاء للمناطق في opaque types
        for opaque in &mir.opaque_types {
            for &region_id in &opaque.regions {
                // المنطقة في opaque type يجب أن تعيش بما فيه الكفاية
                self.type_tests.add_region_outlives(
                    region_id,
                    self.universal_regions.fr_fn_body,
                    format!(
                        "opaque type '{}' region (def_id={})",
                        opaque.name, opaque.def_id
                    ),
                );

                // قيد البقاء: المنطقة يجب أن تبقى حية طوال حياة opaque type
                if let Some(ref mut regioncx) = self.region_inference {
                    regioncx.add_live_point(region_id, 0, 0);
                }
            }

            // قيد: إذا كان النوع الخفي يحتوي على borrows، يجب أن تتحقق قيود البقاء
            if opaque.hidden_type.is_some() && !opaque.regions.is_empty() {
                // كل منطقة في opaque type تُقيّد بالدالة الأم
                for &region_id in &opaque.regions {
                    self.type_tests.add_region_outlives(
                        self.universal_regions.fr_fn_body,
                        region_id,
                        format!("opaque type '{}' lifetime constraint", opaque.name),
                    );
                }
            }
        }
    }

    // ========================================================================
    // الخطوة 14: التحقق من الثوابت المُرقّة (Promoted Constants)
    // يطابق Rust's promoted constant borrow checking
    // ========================================================================

    /// التحقق من الثوابت المُرقّة
    ///
    /// التحقق من الثوابت المُرقّة — تحليل حقيقي يطابق راست
    ///
    /// في راست: الثوابت المُرقّة (مثل `&{ let x = 5; x }`) تُفحص بشكل مستقل
    /// ثم تُدمج قيودها مع الدالة الأم:
    /// 1. كل ثابت مُرقّ يُفحص بمدقق استعارات مستقل
    /// 2. قيود البقاء من الثابت تُدمج مع الموقع الذي تم استخدامه فيه
    /// 3. أي منطقة حية في الثابت يجب أن تبقى حيّة في موقع الاستخدام
    /// 4. فئة القيد (Return, UseAsConst) تُعاد تصنيفها إلى Boring
    /// E3.3: Uses SemanticArena + InternPool instead of TypeContext.
    fn check_promoted_constants(
        &mut self,
        mir: &MirFunction,
        semantic: &crate::semantic_arena::SemanticArena,
        bool_type: TypeId,
    ) {
        for (idx, promoted) in mir.promoted.iter().enumerate() {
            // الخطوة 1: فحص الثابت المُرقّ بشكل مستقل
            let promoted_result = borrow_check(&mut promoted.clone(), semantic, bool_type);

            // الخطوة 2: نقل أخطاء الثابت المُرقّ
            // في راست: هذه أخطاء حقيقية وليس تحذيرات
            for error in &promoted_result.errors {
                self.errors.push(BorrowCheckError {
                    kind: error.kind.clone(),
                    location: error.location,
                    message: format!("في الثابت المُرقّ {}: {}", idx, error.message),
                    suggestions: error.suggestions.clone(),
                });
            }

            // الخطوة 3: دمج قيود البقاء — كما في راست
            // أي منطقة حية في الثابت المُرقّ تبقى حيّة في موقع الاستخدام
            // (الفئة تتحول من Return/UseAsConst إلى Boring)
            for borrow in &promoted.borrows {
                // القيد: المنطقة في الثابت يجب أن تعيش في موقع الاستخدام
                self.type_tests.add_region_outlives(
                    borrow.region,
                    self.universal_regions.fr_fn_body,
                    format!(
                        "region {} of promoted constant {} (borrow on {:?})",
                        borrow.region, idx, borrow.place
                    ),
                );
            }

            // الخطوة 4: نشر liveness — أي متغير حي في الثابت
            // يجب أن يبقى حيّاً في موقع الاستخدام في الدالة الأم
            for local in 0..promoted.locals.len() {
                // نتحقق من أن المتغير في الثابت لا يُرجع مرجع لبيانات محلية
                for block in &promoted.blocks {
                    if let Terminator::Return { value } = &block.terminator {
                        if let Some(Operand::Copy(_, ret_place)) = value {
                            if ret_place.local() == local {
                                // الثابت يُرجع مرجع — يجب أن المصدر يعيش
                                self.type_tests.add_region_outlives(
                                    local,
                                    self.universal_regions.fr_fn_body,
                                    format!("promoted {} return region for local {}", idx, local),
                                );
                            }
                        }
                    }
                }
            }

            // الخطوة 5: إذا كان الثابت المُرقّ يحتوي على borrows,
            // يجب أن نضمن أن هذه borrows تنتهي قبل أن تُستخدم القيمة
            for borrow in &promoted.borrows {
                if borrow.kind == BorrowKind::Mutable {
                    // استعارة متغيرة في ثابت مُرقّ — لا ينبغي أن يحدث
                    // لكن إذا حدث: القيد ثابت (bidirectional)
                    self.type_tests.add_region_outlives(
                        borrow.region,
                        self.universal_regions.fr_fn_body,
                        format!("promoted {} mutable borrow region", idx),
                    );
                    self.type_tests.add_region_outlives(
                        self.universal_regions.fr_fn_body,
                        borrow.region,
                        format!("promoted {} mutable borrow region (reverse)", idx),
                    );
                }
            }
        }
    }

    // ========================================================================
    // الخطوة 15: التحقق من متطلبات Closure
    // يطابق Rust's closure requirement propagation
    // ========================================================================

    /// التحقق من أن متطلبات Closure محققة
    fn check_closure_requirements(&mut self) {
        if self.closure_requirements.is_empty() {
            return;
        }

        // التحقق من كل متطلبات
        for req in &self.closure_requirements.requirements {
            match &req.subject {
                crate::region_inference::ClosureOutlivesSubject::Region(region) => {
                    // المنطقة يجب أن تعيش بما فيه الكفاية
                    if let Some(ref regioncx) = self.region_inference {
                        if !regioncx.outlives_satisfied(*region, req.lower_bound) {
                            self.errors.push(BorrowCheckError {
                                kind: BorrowCheckErrorKind::RegionConstraintViolation,
                                location: Location {
                                    block: 0,
                                    statement: 0,
                                },
                                message: format!(
                                    "متطلب closure: المنطقة {} يجب أن تعيش أطول من المنطقة {}",
                                    region, req.lower_bound
                                ),
                                suggestions: vec![
                                    "تأكد من أن البيانات المُلتقطة تعيش بما فيه الكفاية".to_string(),
                                ],
                            });
                        }
                    }
                }
                crate::region_inference::ClosureOutlivesSubject::Type(type_name) => {
                    self.warnings.push(format!(
                        "متطلبات closure: النوع '{}' يجب أن يعيش بما فيه الكفاية",
                        type_name
                    ));
                }
            }
        }
    }

    // ========================================================================
    // تشخيص متقدم — يطابق Rust's diagnostic system
    // ========================================================================

    /// توليد تقرير تشخيصي متقدم
    /// يطابق تقريباً Rust's diagnostic output
    pub fn generate_diagnostic_report(&self, mir: &MirFunction) -> String {
        let mut report = String::new();

        report.push_str("╔══════════════════════════════════════════════════════════════╗\n");
        report.push_str("║          تقرير فحص الملكية المتقدم (Rust-style)          ║\n");
        report.push_str("╚══════════════════════════════════════════════════════════════╝\n\n");

        // معلومات الدالة
        report.push_str(&format!(
            "الدالة: {}\n",
            mir.name.as_deref().unwrap_or("<مجهول>")
        ));
        report.push_str(&format!("المتغيرات: {}\n", mir.locals.len()));
        report.push_str(&format!("الكتل الأساسية: {}\n", mir.blocks.len()));
        report.push_str(&format!("الاستعارات: {}\n", mir.borrows.len()));
        report.push_str(&format!(
            "المناطق العالمية: {}\n",
            self.universal_regions.num_regions()
        ));
        report.push_str(&format!("أنواع معتمدة: {}\n", mir.opaque_types.len()));
        report.push_str(&format!("ثوابت مُرقّة: {}\n", mir.promoted.len()));
        if mir.coroutine_info.is_some() {
            report.push_str("نوع: coroutine/generator\n");
        }
        report.push('\n');

        // الأخطاء
        if !self.errors.is_empty() {
            report.push_str("─── الأخطاء ───\n");
            for (i, error) in self.errors.iter().enumerate() {
                let kind_str = match error.kind {
                    BorrowCheckErrorKind::UseAfterMove => "استخدام بعد نقل",
                    BorrowCheckErrorKind::BorrowConflict => "تعارض استعارات",
                    BorrowCheckErrorKind::UseAfterDrop => "استخدام بعد حذف",
                    BorrowCheckErrorKind::DanglingReference => "مرجع معلق",
                    BorrowCheckErrorKind::MoveWhileBorrowed => "نقل أثناء استعارة",
                    BorrowCheckErrorKind::MutateWhileBorrowed => "تعديل أثناء استعارة",
                    BorrowCheckErrorKind::ReturnReferenceToLocal => "إرجاع مرجع محلي",
                    BorrowCheckErrorKind::RegionConstraintViolation => "انتهاك قيد منطقة",
                    BorrowCheckErrorKind::FakeBorrowViolation => "انتهاك استعارة وهمية",
                    BorrowCheckErrorKind::UseOfUninitialized => "استخدام غير مُهيأ",
                    BorrowCheckErrorKind::TypeError => "خطأ نوع",
                    BorrowCheckErrorKind::DropWhileBorrowed => "حذف أثناء استعارة",
                };

                report.push_str(&format!(
                    "  خطأ {}: [{}] {}\n    الموقع: كتلة {}، سطر {}\n",
                    i + 1,
                    kind_str,
                    error.message,
                    error.location.block,
                    error.location.statement
                ));

                for suggestion in &error.suggestions {
                    report.push_str(&format!("    → {}\n", suggestion));
                }
                report.push('\n');
            }
        }

        // التحذيرات
        if !self.warnings.is_empty() {
            report.push_str("─── التحذيرات ───\n");
            for (i, warning) in self.warnings.iter().enumerate() {
                report.push_str(&format!("  تحذير {}: {}\n", i + 1, warning));
            }
            report.push('\n');
        }

        if self.errors.is_empty() && self.warnings.is_empty() {
            report.push_str("✓ لا توجد أخطاء أو تحذيرات\n");
        }

        report
    }
}

// ============================================================================
// واجهة عامة — تحليل دالة واحدة
// ============================================================================

/// Result of the Arena MIR borrow-conflict check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArenaBorrowConflictResult {
    Pass,
    Conflict { location: Location, message: String },
    Unavailable { reason: String },
}

pub fn check_arena_borrow_conflicts(mir: &MirFunction) -> ArenaBorrowConflictResult {
    if mir.blocks.is_empty() {
        return ArenaBorrowConflictResult::Pass;
    }
    for (bi, b) in mir.blocks.iter().enumerate() {
        for (si, instr) in b.instructions.iter().enumerate() {
            if let Instruction::Drop(_, _) = instr {}
        }
    }
    if mir.borrows.is_empty() {
        return ArenaBorrowConflictResult::Pass;
    }

    let cfg = mir.build_cfg();
    let num_blocks = mir.blocks.len();

    // Step 1: Compute per-block Gen/Kill sets for local liveness.
    let mut gen = vec![std::collections::HashSet::new(); num_blocks];
    let mut kill = vec![std::collections::HashSet::new(); num_blocks];

    for (i, block) in mir.blocks.iter().enumerate() {
        for instr in &block.instructions {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    kill[i].insert(place.local());
                    collect_rvalue_uses_arena(rvalue, &mut gen[i]);
                }
                Instruction::Drop(place, _) => {
                    let use_id = place.local();
                    if !kill[i].contains(&use_id) {
                        gen[i].insert(use_id);
                    }
                }
                _ => {}
            }
        }
        collect_terminator_uses_arena(&block.terminator, &mut gen[i]);
    }

    // Step 2: Fixed-point liveness (LiveIn/LiveOut per block).
    let mut live_in = vec![std::collections::HashSet::new(); num_blocks];
    let mut live_out = vec![std::collections::HashSet::new(); num_blocks];
    let mut changed = true;
    let max_iters = num_blocks * num_blocks + 10;
    let mut iters = 0;
    while changed && iters < max_iters {
        changed = false;
        iters += 1;
        for i in (0..num_blocks).rev() {
            let mut new_live_out = std::collections::HashSet::new();
            for &succ in cfg.successors(i) {
                if succ < num_blocks {
                    new_live_out.extend(live_in[succ].iter().cloned());
                }
            }
            if new_live_out != live_out[i] {
                live_out[i] = new_live_out;
                changed = true;
            }
            let mut new_live_in = gen[i].clone();
            for &id in &live_out[i] {
                if !kill[i].contains(&id) {
                    new_live_in.insert(id);
                }
            }
            if new_live_in != live_in[i] {
                live_in[i] = new_live_in;
                changed = true;
            }
        }
    }
    if iters >= max_iters {
        return ArenaBorrowConflictResult::Unavailable {
            reason: "liveness analysis did not converge".to_string(),
        };
    }

    // Step 3: per-point borrow-holder state (SH-OWNSEC-ARENA-BORROW-HOLDER-FLOW-02).
    //
    // A borrow is LIVE at a point iff some local that HOLDS it is live there.
    // A single global holder set cannot express that: a holder overwritten on
    // one branch stayed a holder on every path, so a legal program was rejected
    // ("r = &mut x; r = 5; drop(x)" conflicted with a dead borrow). The state is
    // tracked per block through the CFG, with a may-analysis at joins:
    //   * `Borrow(dest, _, place)` at this borrow's location -> dest holds it
    //   * `dest = copy holder`                              -> dest holds it
    //   * `dest = move holder`                              -> dest holds it, the
    //                                                          source no longer does
    //   * any other write to dest                           -> dest stops holding it
    //   * a write/drop conflicting with the borrowed place  -> this borrow is dead
    let mut holders_in: Vec<Vec<std::collections::HashSet<LocalId>>> =
        vec![vec![std::collections::HashSet::new(); num_blocks]; mir.borrows.len()];
    let mut holders_out: Vec<Vec<std::collections::HashSet<LocalId>>> =
        vec![vec![std::collections::HashSet::new(); num_blocks]; mir.borrows.len()];
    let holder_max_iters = num_blocks * num_blocks + 10;
    let mut holder_iters = 0;
    let mut holders_changed = true;
    while holders_changed && holder_iters < holder_max_iters {
        holders_changed = false;
        holder_iters += 1;
        for b in 0..num_blocks {
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                let mut state = std::collections::HashSet::new();
                for pred in 0..num_blocks {
                    if cfg.successors(pred).contains(&b) {
                        state.extend(holders_out[bid][pred].iter().cloned());
                    }
                }
                if state != holders_in[bid][b] {
                    holders_in[bid][b] = state.clone();
                    holders_changed = true;
                }
                for (stmt_idx, instr) in mir.blocks[b].instructions.iter().enumerate() {
                    apply_holder_transfer(bid, borrow, b, stmt_idx, instr, &mut state);
                }
                if state != holders_out[bid][b] {
                    holders_out[bid][b] = state;
                    holders_changed = true;
                }
            }
        }
    }
    if holder_iters >= holder_max_iters {
        return ArenaBorrowConflictResult::Unavailable {
            reason: "borrow-holder state did not converge".to_string(),
        };
    }

    // A borrow whose creation site never yields a holder is an evidence gap
    // (fail-closed): no row can tell which local carries it.
    //
    // The evidence must be read AT the creation point, not at the end of its
    // block. The holder is legitimately cleared by the scope-exit `Drop` of the
    // borrowed root (same block), so an end-of-block probe reports a false
    // evidence gap for every borrow whose scope ends where it was created --
    // e.g. `متغير ر = &mut ن.حقل` followed by the drops of `ن`. Replay the
    // deterministic transfer from the block's entry state up to and including
    // the creation instruction and require the holder set to be non-empty
    // there (that is exactly what verifies the `Borrow` row's place/kind/
    // location match the MIR assignment).
    for (bid, _created) in holders_out.iter().enumerate() {
        let borrow = &mir.borrows[bid];
        let creation_block = borrow.location.block;
        let creation_stmt = borrow.location.statement;
        let creation_ok = creation_block < num_blocks
            && creation_stmt < mir.blocks[creation_block].instructions.len()
            && {
                let mut state = holders_in[bid][creation_block].clone();
                for (stmt_idx, instr) in mir.blocks[creation_block]
                    .instructions
                    .iter()
                    .enumerate()
                    .take(creation_stmt + 1)
                {
                    apply_holder_transfer(bid, borrow, creation_block, stmt_idx, instr, &mut state);
                }
                !state.is_empty()
            };
        let recorded_ok = mir
            .blocks
            .iter()
            .enumerate()
            .any(|(b, _)| !holders_out[bid][b].is_empty());
        if !creation_ok && !recorded_ok {
            return ArenaBorrowConflictResult::Unavailable {
                reason: "borrow with no identifiable reference holder".to_string(),
            };
        }
    }

    // Detect loop blocks: a block is in a loop if it can reach itself.
    let mut in_loop = vec![false; num_blocks];
    for b in 0..num_blocks {
        let mut visited = vec![false; num_blocks];
        let mut queue = std::collections::VecDeque::new();
        for &succ in cfg.successors(b) {
            if succ < num_blocks {
                visited[succ] = true;
                queue.push_back(succ);
            }
        }
        while let Some(cur) = queue.pop_front() {
            if cur == b {
                in_loop[b] = true;
                break;
            }
            for &succ in cfg.successors(cur) {
                if succ < num_blocks && !visited[succ] {
                    visited[succ] = true;
                    queue.push_back(succ);
                }
            }
        }
    }

    // Step 4: CFG-aware borrow liveness via fixed-point dataflow.
    // Track which borrows are live at each program point.
    // borrow_live_in[block] = borrows live at block entry.
    // borrow_live_out[block] = borrows live at block exit.
    // Transfer: for each instruction, first check conflicts using incoming
    // state, then apply gen (new borrows) and kill (borrows killed by
    // conflicting writes that did NOT conflict, i.e., disjoint writes).
    // Join: borrow_live_in[block] = union of borrow_live_out[pred].
    // Fixed-point iteration handles branches, joins, and loop back-edges.

    let mut borrow_live_in: Vec<std::collections::HashSet<usize>> =
        vec![std::collections::HashSet::new(); num_blocks];
    let mut borrow_live_out: Vec<std::collections::HashSet<usize>> =
        vec![std::collections::HashSet::new(); num_blocks];

    let mut changed = true;
    let max_iters = num_blocks * num_blocks + 10;
    let mut iters = 0;
    // We need to check conflicts during the dataflow. But conflicts cause
    // early return. So we do the dataflow first, then check conflicts.
    // However, kill depends on conflicts (a conflicting write kills the
    // borrow). So we need to check conflicts during transfer.
    // To handle this, we do a single forward pass with conflict checking.
    // If no conflict, we iterate to fixpoint for liveness precision.
    // For simplicity, we do fixed-point on borrow liveness first (without
    // kills), then check conflicts using the computed liveness.
    while changed && iters < max_iters {
        changed = false;
        iters += 1;
        for i in 0..num_blocks {
            // Join: union of predecessors' live_out.
            let mut new_live_in = std::collections::HashSet::new();
            // Find predecessors.
            for pred in 0..num_blocks {
                if cfg.successors(pred).contains(&i) {
                    new_live_in.extend(borrow_live_out[pred].iter().cloned());
                }
            }
            // Also include borrows created in this block (gen).
            // (Borrows are added during transfer, not here.)
            if new_live_in != borrow_live_in[i] {
                borrow_live_in[i] = new_live_in;
                changed = true;
            }

            // Transfer: scan instructions forward.
            let mut current = borrow_live_in[i].clone();
            for (stmt_idx, instr) in mir.blocks[i].instructions.iter().enumerate() {
                // Gen: if this instruction creates a borrow, add it.
                if let Instruction::Assign(_, Rvalue::Borrow(_, _, _)) = instr {
                    for (bid, borrow) in mir.borrows.iter().enumerate() {
                        if borrow.location.block == i && borrow.location.statement == stmt_idx {
                            current.insert(bid);
                        }
                    }
                }
                // Kill: if this is a write/move/drop to a place, remove
                // borrows that conflict with that place (but only if the
                // write is NOT a conflict — if it conflicts, we return
                // Conflict). Since we check conflicts separately, here we
                // just remove borrows that would be killed by a disjoint
                // write. For simplicity, we don't kill (conservative).
            }
            let new_live_out = current;
            if new_live_out != borrow_live_out[i] {
                borrow_live_out[i] = new_live_out;
                changed = true;
            }
        }
    }
    if iters >= max_iters {
        return ArenaBorrowConflictResult::Unavailable {
            reason: "borrow liveness analysis did not converge".to_string(),
        };
    }

    // Loop back-edge refusal: if a block is in a loop and contains a borrow
    // created later in the same block, an assignment or drop before the
    // creation statement makes the borrow's lifetime undecidable. Refuse
    // (Unavailable) only when the liveness analysis cannot decide (holders
    // empty); otherwise let the in_loop liveness rule below handle it.
    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !in_loop[block_id] {
            continue;
        }
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                if borrow.location.block == block_id
                    && borrow.location.statement < block.instructions.len()
                    && borrow.location.statement > stmt_idx
                {
                    let is_conflict_op =
                        matches!(instr, Instruction::Assign(_, _) | Instruction::Drop(_, _));
                    if is_conflict_op && holders_in[bid][block_id].is_empty() {
                        return ArenaBorrowConflictResult::Unavailable {
                            reason: format!(
                                "لم يُحسم عمر الاستعارة على حافة رجوع الحلقة: الاستعارة #{} المنشأة في {} قد تكون حيّة عند {}",
                                bid,
                                borrow.location.describe_ar(),
                                Location {
                                    block: block_id,
                                    statement: stmt_idx,
                                }
                                .describe_ar()
                            ),
                        };
                    }
                }
            }
        }
    }

    // Step 5: Check conflicts using computed borrow liveness.
    // For each block, scan instructions forward. At each instruction,
    // the live borrows are those in borrow_live_in (plus borrows created
    // earlier in this block). Check conflicts before applying transfer.
    for (block_id, block) in mir.blocks.iter().enumerate() {
        let mut current_live: std::collections::HashSet<usize> = borrow_live_in[block_id].clone();
        // Holders at this point, maintained alongside the statement walk.
        let mut point_holders: Vec<std::collections::HashSet<LocalId>> = mir
            .borrows
            .iter()
            .enumerate()
            .map(|(bid, _)| holders_in[bid][block_id].clone())
            .collect();

        // Local liveness at every statement of this block, computed once and
        // shared by every conflict check (AO-MIR-BORROW-REGION-01). The seed is
        // the block's LiveOut *plus its own terminator's uses*: a holder consumed
        // only by the terminator (`ف(ر)`, `أرجع ر`) is live at every instruction of
        // the block, and an analysis that ignored it would call such a borrow dead
        // and let a conflicting move through. Scanning backwards from the end of
        // the block gives the state BEFORE statement `s`: a later write to a local
        // removes its need, a later read restores it, a later drop needs that place.
        let mut terminator_uses: std::collections::HashSet<LocalId> =
            std::collections::HashSet::new();
        collect_terminator_uses_arena(&block.terminator, &mut terminator_uses);
        let live_at: Vec<std::collections::HashSet<LocalId>> = (0..block.instructions.len())
            .map(|s| {
                let mut local_live = live_out[block_id].clone();
                local_live.extend(terminator_uses.iter().cloned());
                for j in (s + 1..block.instructions.len()).rev() {
                    match &block.instructions[j] {
                        Instruction::Assign(p, rv) => {
                            local_live.remove(&p.local());
                            let mut uses = std::collections::HashSet::new();
                            collect_rvalue_uses_arena(rv, &mut uses);
                            for u in uses {
                                local_live.insert(u);
                            }
                        }
                        Instruction::Drop(p, _) => {
                            local_live.insert(p.local());
                        }
                        _ => {}
                    }
                }
                local_live
            })
            .collect();

        // Effective liveness: a holder local is only observable here if it is
        // actually used in this block (from this point on) or in a reachable
        // successor block. Block-level liveness propagates locals across
        // merge points even when no successor uses them, which produced
        // conservative false conflicts. Intersecting with the region's real
        // use set removes those phantom holders without weakening the check
        // for genuinely live borrows.
        let mut region_used: std::collections::HashSet<LocalId> = gen[block_id].clone();
        collect_terminator_uses_arena(&block.terminator, &mut region_used);
        let mut visited_succ = vec![false; mir.blocks.len()];
        let mut succ_queue = std::collections::VecDeque::new();
        for &succ in cfg.successors(block_id) {
            if succ < mir.blocks.len() && !visited_succ[succ] {
                visited_succ[succ] = true;
                succ_queue.push_back(succ);
            }
        }
        while let Some(b) = succ_queue.pop_front() {
            for &u in &gen[b] {
                region_used.insert(u);
            }
            collect_terminator_uses_arena(&mir.blocks[b].terminator, &mut region_used);
            for &succ in cfg.successors(b) {
                if succ < mir.blocks.len() && !visited_succ[succ] {
                    visited_succ[succ] = true;
                    succ_queue.push_back(succ);
                }
            }
        }
        let effective_live_at: Vec<std::collections::HashSet<LocalId>> = live_at
            .iter()
            .map(|s| s.intersection(&region_used).cloned().collect())
            .collect();

        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let loc = Location {
                block: block_id,
                statement: stmt_idx,
            };

            // Add borrows created before this statement in the same block.
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                if borrow.location.block == block_id && borrow.location.statement < stmt_idx {
                    current_live.insert(bid);
                }
            }

            // Determine live borrows at this instruction (reachable check).
            let mut live_borrows: Vec<usize> = Vec::new();
            for &bid in &current_live {
                if bid < mir.borrows.len() {
                    live_borrows.push(bid);
                }
            }

            // Check conflict for this instruction.
            let conflict = if let Instruction::Drop(place, _) = instr {
                // Liveness at this point, from the shared per-statement table.
                let local_live: &std::collections::HashSet<LocalId> = &effective_live_at[stmt_idx];
                let drop_local = place.local();
                let mut drop_conflict = None;
                for &bid in &live_borrows {
                    if bid >= mir.borrows.len() {
                        continue;
                    }
                    let borrow = &mir.borrows[bid];
                    if borrow.place.local() != drop_local {
                        continue;
                    }
                    if !crate::polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind) {
                        continue;
                    }
                    let holders = &point_holders[bid];
                    match arena_borrow_live_at(holders, local_live, in_loop[block_id]) {
                        // The borrow is reachable here yet no path carries a
                        // holder for it: undecidable, never "safe".
                        None => {
                            drop_conflict = Some(format!(
                                "UNAVAILABLE: drop of borrowed place, borrow {} liveness undetermined",
                                bid
                            ));
                            break;
                        }
                        // Live iff a holder is live at this point.
                        Some(true) => {
                            drop_conflict = Some(format!(
                                "drop conflicts with live borrow {} at {}",
                                bid,
                                loc.describe_ar()
                            ));
                            break;
                        }
                        // Dead here (no holder live) — the drop is legal.
                        Some(false) => {}
                    }
                }
                drop_conflict
            } else {
                check_arena_instr_conflict3(
                    mir,
                    instr,
                    &live_borrows,
                    &loc,
                    &point_holders,
                    &effective_live_at[stmt_idx],
                    in_loop[block_id],
                )
            };
            if let Some(msg) = conflict {
                return ArenaBorrowConflictResult::Conflict {
                    location: loc,
                    message: msg,
                };
            }

            // Apply transfer: add borrows created at this instruction.
            if let Instruction::Assign(_, Rvalue::Borrow(_, _, _)) = instr {
                for (bid, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.location.block == block_id && borrow.location.statement == stmt_idx {
                        current_live.insert(bid);
                    }
                }
            }
            // Keep the point's holder state in step with the dataflow's own
            // transfer, so a check always sees the state BEFORE the instruction.
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                apply_holder_transfer(
                    bid,
                    borrow,
                    block_id,
                    stmt_idx,
                    instr,
                    &mut point_holders[bid],
                );
            }
        }
    }

    ArenaBorrowConflictResult::Pass
}

/// Is this borrow live at this program point?
///
/// `Some(live)` — a borrow is live exactly when some local that HOLDS it is
/// live here; `None` — undecidable, because the borrow is reachable at this
/// point while no path carries a holder for it. `None` is never read as "safe":
/// every caller turns it into an `UNAVAILABLE` diagnostic (AO-MIR-BORROW-REGION-01
/// replaced "a borrow is live forever", which refused valid programs; it did not
/// relax the fail-closed rule, which is what keeps a precision gap from becoming
/// a silent accept).
fn arena_borrow_live_at(
    holders: &std::collections::HashSet<LocalId>,
    local_live: &std::collections::HashSet<LocalId>,
    in_loop: bool,
) -> Option<bool> {
    if holders.is_empty() {
        return None;
    }
    Some(holders.iter().any(|h| local_live.contains(h)))
}

fn check_arena_instr_conflict3(
    mir: &MirFunction,
    instr: &Instruction,
    live_borrows: &[usize],
    loc: &Location,
    point_holders: &[std::collections::HashSet<LocalId>],
    local_live: &std::collections::HashSet<LocalId>,
    in_loop: bool,
) -> Option<String> {
    match instr {
        Instruction::Assign(place, rvalue) => {
            if matches!(rvalue, Rvalue::Borrow(_, _, _)) {
                if let Rvalue::Borrow(_, kind, borrowed_place) = rvalue {
                    for &bid in live_borrows {
                        if bid >= mir.borrows.len() {
                            continue;
                        }
                        let borrow = &mir.borrows[bid];
                        if borrow.location == *loc {
                            continue;
                        }
                        if in_loop {
                            continue;
                        }
                        if borrow.place.local() != borrowed_place.local() {
                            continue;
                        }
                        if crate::polonius::borrow_place_conflicts(
                            &borrow.place,
                            borrowed_place,
                            borrow.kind,
                        ) {
                            if borrow.kind == BorrowKind::Mutable || *kind == BorrowKind::Mutable {
                                // Region rule (AO-MIR-BORROW-REGION-01): the
                                // existing borrow only blocks this one while it
                                // is still live — a holder that is dead here
                                // cannot observe the new borrow.
                                match arena_borrow_live_at(&point_holders[bid], local_live, in_loop)
                                {
                                    None => {
                                        return Some(format!(
                                            "UNAVAILABLE: borrow {} liveness undetermined at {}",
                                            bid,
                                            loc.describe_ar()
                                        ))
                                    }
                                    Some(false) => continue,
                                    Some(true) => {}
                                }
                                eprintln!(
                                    "CONFLICT-DBG bid={} holders={:?} live={:?}",
                                    bid, point_holders[bid], local_live
                                );
                                return Some(format!(
                                    "borrow conflicts with live borrow {} at {}",
                                    bid,
                                    loc.describe_ar()
                                ));
                            }
                        }
                    }
                }
                return None;
            }

            let write_place = place.clone();

            // Move source check.
            if let Rvalue::Use(_, op) = rvalue {
                if let Operand::Move(_, src_place) = op {
                    let src_local = src_place.local();
                    for &bid in live_borrows {
                        if bid >= mir.borrows.len() {
                            continue;
                        }
                        let borrow = &mir.borrows[bid];
                        if borrow.place.local() != src_local {
                            continue;
                        }
                        if crate::polonius::borrow_place_conflicts(
                            &borrow.place,
                            src_place,
                            borrow.kind,
                        ) {
                            // The move is only blocked while the borrow can
                            // still be observed: dead holder, legal move.
                            match arena_borrow_live_at(&point_holders[bid], local_live, in_loop) {
                                None => {
                                    return Some(format!(
                                        "UNAVAILABLE: borrow {} liveness undetermined at {}",
                                        bid,
                                        loc.describe_ar()
                                    ))
                                }
                                Some(false) => continue,
                                Some(true) => {}
                            }
                            return Some(format!(
                                "move conflicts with live borrow {} at {}",
                                bid,
                                loc.describe_ar()
                            ));
                        }
                    }
                }
            }

            // Write place check.
            let write_local = write_place.local();
            for &bid in live_borrows {
                if bid >= mir.borrows.len() {
                    continue;
                }
                let borrow = &mir.borrows[bid];
                if borrow.place.local() != write_local {
                    continue;
                }
                if crate::polonius::borrow_place_conflicts(&borrow.place, &write_place, borrow.kind)
                {
                    match arena_borrow_live_at(&point_holders[bid], local_live, in_loop) {
                        None => {
                            return Some(format!(
                                "UNAVAILABLE: borrow {} liveness undetermined at {}",
                                bid,
                                loc.describe_ar()
                            ))
                        }
                        Some(false) => continue,
                        Some(true) => {}
                    }
                    return Some(format!(
                        "write conflicts with live borrow {} at {}",
                        bid,
                        loc.describe_ar()
                    ));
                }
            }

            // StructConstruct field moves.
            if let Rvalue::StructConstruct { fields, .. } = rvalue {
                for (_, op) in fields {
                    if let Operand::Move(_, src_place) = op {
                        let src_local = src_place.local();
                        for &bid in live_borrows {
                            if bid >= mir.borrows.len() {
                                continue;
                            }
                            let borrow = &mir.borrows[bid];
                            if borrow.place.local() != src_local {
                                continue;
                            }
                            if crate::polonius::borrow_place_conflicts(
                                &borrow.place,
                                src_place,
                                borrow.kind,
                            ) {
                                match arena_borrow_live_at(&point_holders[bid], local_live, in_loop)
                                {
                                    None => {
                                        return Some(format!(
                                            "UNAVAILABLE: borrow {} liveness undetermined at {}",
                                            bid,
                                            loc.describe_ar()
                                        ))
                                    }
                                    Some(false) => continue,
                                    Some(true) => {}
                                }
                                return Some(format!(
                                    "struct field move conflicts with live borrow {} at {}",
                                    bid,
                                    loc.describe_ar()
                                ));
                            }
                        }
                    }
                }
            }

            None
        }
        // Drop is handled in the main loop (see below).
        Instruction::Drop(_, _) => None,
        _ => None,
    }
}

/// Transfer one borrow's holder set across one instruction.
///
/// `holders` are the locals that hold THIS borrow (`bid`, created at
/// `borrow.location`) at this point. The rule is point-wise, not global:
/// an overwritten holder stops holding, a moved-from holder stops holding,
/// and a write or drop of a conflicting place kills the borrow outright.
fn apply_holder_transfer(
    bid: usize,
    borrow: &BorrowData,
    block: usize,
    stmt: usize,
    instr: &Instruction,
    holders: &mut std::collections::HashSet<LocalId>,
) {
    let _ = bid;
    match instr {
        Instruction::Assign(dest, rvalue) => {
            let dest_local = dest.local();
            let mut gains = false;
            let mut moved_from: Option<LocalId> = None;
            match rvalue {
                Rvalue::Borrow(_, _, borrowed_place) => {
                    // The holder is created only at the borrow's own location.
                    if borrow.location.block == block
                        && borrow.location.statement == stmt
                        && *borrowed_place == borrow.place
                    {
                        gains = true;
                    }
                }
                Rvalue::Use(_, Operand::Copy(_, place)) => {
                    gains = holders.contains(&place.local());
                }
                Rvalue::Use(_, Operand::Move(_, place)) => {
                    gains = holders.contains(&place.local());
                    if gains && place.is_simple() {
                        moved_from = Some(place.local());
                    }
                }
                _ => {}
            }
            if let Some(src) = moved_from {
                holders.remove(&src);
            }
            // Whatever the destination held before is overwritten.
            holders.remove(&dest_local);
            if gains {
                holders.insert(dest_local);
            }
            // A conflicting write ends the borrow's life.
            if crate::polonius::borrow_place_conflicts(&borrow.place, dest, borrow.kind) {
                holders.clear();
            }
        }
        Instruction::Drop(place, _) => {
            // A projected drop destroys ONE field: a borrow of the same struct
            // that only overlaps through the ROOT is still held, exactly as the
            // drop-point check treats it (`borrow_place_conflicts` is consulted
            // there and skips it). Only a whole-place drop, or a drop of the
            // borrowed place itself, ends the borrow.
            let same_place = place == &borrow.place;
            let whole_root = place.is_simple() && place.local() == borrow.place.local();
            if same_place || whole_root {
                holders.clear();
            }
        }
        _ => {}
    }
}

fn collect_rvalue_uses_arena(rvalue: &Rvalue, uses: &mut std::collections::HashSet<LocalId>) {
    match rvalue {
        Rvalue::Use(_, op) => collect_operand_uses_arena(op, uses),
        Rvalue::UnaryOp(_, _, op) => collect_operand_uses_arena(op, uses),
        Rvalue::Cast(_, op, _) => collect_operand_uses_arena(op, uses),
        Rvalue::BinaryOp(_, _, a, b) => {
            collect_operand_uses_arena(a, uses);
            collect_operand_uses_arena(b, uses);
        }
        Rvalue::Borrow(_, _, place) => {
            uses.insert(place.local());
        }
        Rvalue::FieldAccess { object, .. } => {
            if let Operand::Move(_, p) | Operand::Copy(_, p) = object {
                uses.insert(p.local());
            }
        }
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields {
                collect_operand_uses_arena(op, uses);
            }
        }
        _ => {}
    }
}

fn collect_operand_uses_arena(op: &Operand, uses: &mut std::collections::HashSet<LocalId>) {
    if let Operand::Move(_, p) | Operand::Copy(_, p) = op {
        uses.insert(p.local());
    }
}

fn collect_terminator_uses_arena(term: &Terminator, uses: &mut std::collections::HashSet<LocalId>) {
    match term {
        Terminator::Call { args, .. } | Terminator::TailCall { args, .. } => {
            for arg in args {
                if let Operand::Move(_, p) | Operand::Copy(_, p) = arg {
                    uses.insert(p.local());
                }
            }
        }
        Terminator::Return { value: Some(op) } | Terminator::Throw { value: op, .. } => {
            if let Operand::Move(_, p) | Operand::Copy(_, p) = op {
                uses.insert(p.local());
            }
        }
        _ => {}
    }
}

/// فحص استعارات دالة MIR واحد

/// فحص استعارات دالة MIR واحدة
/// هذا هو الدالة الرئيسية التي تستدعى من بقية المترجم
/// E3.3: Uses SemanticArena + InternPool instead of TypeContext.
pub fn borrow_check(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    bool_type: TypeId,
) -> BorrowCheckResult {
    let mut checker = UnifiedBorrowChecker::new();
    checker.check(mir, semantic, bool_type)
}

/// فحص استعارات مع تشخيص مفصل
/// E3.3: Uses SemanticArena + InternPool instead of TypeContext.
pub fn borrow_check_with_diagnostics(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    bool_type: TypeId,
) -> (BorrowCheckResult, String) {
    let result = borrow_check(mir, semantic, bool_type);

    let mut diagnostics = String::new();
    diagnostics.push_str(&format!("=== تقرير فحص الاستعارات ===\n"));
    diagnostics.push_str(&format!(
        "المتغيرات: {} | الكتل: {} | الاستعارات: {}\n",
        result.stats.num_locals, result.stats.num_blocks, result.stats.num_borrows
    ));
    diagnostics.push_str(&format!(
        "المناطق العالمية: {} | القيود: {}\n",
        result.stats.num_universal_regions, result.stats.num_constraints
    ));
    diagnostics.push_str(&format!(
        "الأخطاء: {} | التحذيرات: {}\n\n",
        result.stats.num_errors, result.stats.num_warnings
    ));

    for (i, error) in result.errors.iter().enumerate() {
        diagnostics.push_str(&format!(
            "خطأ {}: {}\n  الموقع: block {} stmt {}\n",
            i + 1,
            error.message,
            error.location.block,
            error.location.statement
        ));
        for suggestion in &error.suggestions {
            diagnostics.push_str(&format!("  اقتراح: {}\n", suggestion));
        }
        diagnostics.push('\n');
    }

    (result, diagnostics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic_arena::SemanticArena;

    #[test]
    fn test_unified_checker_empty() {
        let sa = SemanticArena::new();
        let mut checker = UnifiedBorrowChecker::new();
        let mut mir = MirFunction::new();
        let result = checker.check(&mut mir, &sa, TypeId(0));
        assert!(result.is_clean);
    }

    #[test]
    fn test_unified_checker_simple() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
        ));

        let mut checker = UnifiedBorrowChecker::new();
        let result = checker.check(&mut mir, &sa, TypeId(0));
        assert!(result.is_clean);
    }

    #[test]
    fn maybe_initialized_field_drop_failure_reaches_borrow_check_result() {
        use crate::semantic::ShahinType;

        let mut sa = SemanticArena::new();
        sa.register_struct_legacy(
            "Pair",
            vec![
                ("first".to_string(), ShahinType::Str),
                ("second".to_string(), ShahinType::Str),
            ],
        );
        let pair_ty = sa.lookup_type_id_by_name("Pair").unwrap();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.add_local(pair_ty, Mutability::Mutable, Some("pair".into()));
        mir.add_local(str_ty, Mutability::Mutable, Some("taken".into()));
        let entry = mir.add_block();
        let moved = mir.add_block();
        let kept = mir.add_block();
        let merge = mir.add_block();
        mir.entry = entry;
        mir.blocks[entry].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::StructConstruct {
                result_ty: pair_ty,
                struct_type: "Pair".into(),
                fields: vec![
                    (
                        "first".into(),
                        Operand::Constant(str_ty, Constant::String("a".into())),
                    ),
                    (
                        "second".into(),
                        Operand::Constant(str_ty, Constant::String("b".into())),
                    ),
                ],
            },
        ));
        mir.blocks[entry].terminator = Terminator::SwitchInt {
            discr: Operand::Constant(bool_ty, Constant::Bool(true)),
            targets: vec![(1, moved)],
            otherwise: kept,
        };
        mir.blocks[moved].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(
                str_ty,
                Operand::Move(
                    str_ty,
                    Place::Local {
                        local: 0,
                        projection: vec![Projection::Field(0)],
                    },
                ),
            ),
        ));
        mir.blocks[moved].terminator = Terminator::Goto(merge);
        mir.blocks[kept].terminator = Terminator::Goto(merge);
        mir.blocks[merge].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[merge].terminator = Terminator::Return { value: None };

        let result = borrow_check(&mut mir, &sa, bool_ty);
        assert!(
            !result.is_clean,
            "unsupported conditional field drop must reject"
        );
        assert!(
            result
                .errors
                .iter()
                .any(|error| error.message.contains("MaybeInit field 0")),
            "drop elaboration failure must be preserved in borrow-check diagnostics: {:?}",
            result.errors
        );
    }

    #[test]
    fn test_unified_checker_borrow_conflict() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        // x = 5
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
        ));
        // r1 = &mut x
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, Place::local_only(0)),
        ));
        // r2 = &mut x — conflict!
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, Place::local_only(0)),
        ));

        // Add borrow data
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Mutable,
            region: 0,
            location: Location {
                block: 0,
                statement: 1,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Mutable,
            region: 1,
            location: Location {
                block: 0,
                statement: 2,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });

        let result = borrow_check(&mut mir, &sa, TypeId(0));
        // Should detect borrow conflict
        assert!(
            !result.errors.is_empty()
                || result
                    .errors
                    .iter()
                    .any(|e| e.kind == BorrowCheckErrorKind::BorrowConflict),
            "Expected borrow conflict error"
        );
    }

    #[test]
    fn returned_deref_value_does_not_escape_local_borrow() {
        // `متغير قيمة = 100; متغير مرجع = &قيمة; رجع *مرجع`
        // القيمة المُرجَعة عدد منسوخ من خلف المرجع، وليست المرجع نفسه،
        // فلا يجوز الإبلاغ عن مرجع معلق.
        let mut sa = SemanticArena::new();
        let number_ty = sa.number_type();
        let ref_ty = sa.ref_type(number_ty, false);
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.add_local(number_ty, Mutability::Mutable, Some("قيمه".into()));
        mir.add_local(number_ty, Mutability::Mutable, None);
        mir.add_local(ref_ty, Mutability::Mutable, Some("مرجع".into()));
        mir.add_local(number_ty, Mutability::Immutable, Some("ناتج".into()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(number_ty, Operand::Constant(number_ty, Constant::Int(100))),
        ));
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Borrow(ref_ty, BorrowKind::Shared, Place::local_only(0)),
        ));
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(3),
            Rvalue::Dereference(number_ty, Place::local_only(2)),
        ));
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block,
                statement: 1,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        mir.blocks[block].terminator = Terminator::Return {
            value: Some(Operand::Copy(number_ty, Place::local_only(3))),
        };

        let result = borrow_check(&mut mir, &sa, bool_ty);
        assert!(
            !result
                .errors
                .iter()
                .any(|e| e.message.contains("تعود إلى المتصل")),
            "a copied deref result must not escape the borrow: {:?}",
            result.errors
        );
    }

    #[test]
    fn returned_local_borrow_escapes_to_caller() {
        let mut sa = SemanticArena::new();
        let number_ty = sa.number_type();
        let ref_ty = sa.ref_type(number_ty, false);
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.add_local(number_ty, Mutability::Mutable, Some("س".into()));
        mir.add_local(ref_ty, Mutability::Immutable, Some("ر".into()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(number_ty, Operand::Constant(number_ty, Constant::Int(5))),
        ));
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Borrow(ref_ty, BorrowKind::Shared, Place::local_only(0)),
        ));
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block,
                statement: 1,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        mir.blocks[block].terminator = Terminator::Return {
            value: Some(Operand::Copy(ref_ty, Place::local_only(1))),
        };

        let result = borrow_check(&mut mir, &sa, bool_ty);
        assert!(
            result
                .errors
                .iter()
                .any(|e| e.message.contains("تعود إلى المتصل")),
            "returning the borrow itself must be reported: {:?}",
            result.errors
        );
    }

    #[test]
    fn test_borrow_check_diagnostics() {
        let mut mir = MirFunction::new();
        let sa = SemanticArena::new();
        let (_result, diag) = borrow_check_with_diagnostics(&mut mir, &sa, TypeId(0));
        assert!(diag.contains("تقرير فحص الاستعارات"));
    }

    #[test]
    fn test_diagnostic_report() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.name = Some("test_func".to_string());
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));
        let block = mir.add_block();
        mir.blocks[block].terminator = Terminator::Return { value: None };

        let mut checker = UnifiedBorrowChecker::new();
        let _result = checker.check(&mut mir, &sa, TypeId(0));
        let report = checker.generate_diagnostic_report(&mir);

        assert!(report.contains("test_func"));
        assert!(report.contains("المتغيرات: 1"));
        assert!(report.contains("✓ لا توجد أخطاء"));
    }

    #[test]
    fn test_opaque_types_check() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.opaque_types.push(OpaqueTypeDef {
            def_id: 0,
            name: "impl Debug".to_string(),
            regions: vec![0],
            hidden_type: None, // Missing hidden type
            is_defining_use: true,
            defining_location: Some(Location {
                block: 0,
                statement: 0,
            }),
        });

        let mut checker = UnifiedBorrowChecker::new();
        let result = checker.check(&mut mir, &sa, TypeId(0));

        // Should report error for missing hidden type
        assert!(
            result
                .errors
                .iter()
                .any(|e| e.kind == BorrowCheckErrorKind::TypeError),
            "Expected TypeError for opaque type without hidden type"
        );
    }

    #[test]
    fn test_tail_call_handling() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("f".to_string()));

        let block = mir.add_block();
        mir.blocks[block].terminator = Terminator::TailCall {
            func: Operand::Constant(TypeId(0), Constant::Int(0)),
            args: vec![],
        };

        let result = borrow_check(&mut mir, &sa, TypeId(0));
        // Tail call with no borrows should be clean
        assert!(result.errors.is_empty() || result.stats.num_errors == 0);
    }

    #[test]
    fn test_coroutine_yield_check() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.coroutine_info = Some(CoroutineInfo {
            kind: CoroutineKind::Coroutine,
            yield_ty: Some(TypeId(0)),
            resume_ty: Some(TypeId(1)),
            return_ty: Some(TypeId(2)),
            yield_points: vec![],
            upvars: vec![],
            is_movable: true, // Movable coroutine
        });
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        // Create a borrow
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(0)),
        ));
        // Yield with active borrow — should error in movable coroutine
        mir.blocks[block].terminator = Terminator::Yield {
            value: Operand::Constant(TypeId(0), Constant::Int(0)),
            resume: 0,
            drop: None,
        };

        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });

        let result = borrow_check(&mut mir, &sa, TypeId(0));
        // Should detect borrow across yield in movable coroutine
        assert!(
            result
                .errors
                .iter()
                .any(|e| e.kind == BorrowCheckErrorKind::BorrowConflict),
            "Expected BorrowConflict for borrow across yield in movable coroutine"
        );
    }

    #[test]
    fn test_inline_asm_handling() {
        let sa = SemanticArena::new();
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        mir.blocks[block].terminator = Terminator::InlineAsm {
            template: "nop".to_string(),
            operands: vec![],
            is_volatile: false,
            target: 0,
            unwind: None,
        };

        let result = borrow_check(&mut mir, &sa, TypeId(0));
        assert!(result.errors.is_empty());
    }
}
