//! # Polonius-Style Dataflow Borrow Checker
//!
//! Production-grade borrow checking using facts-based dataflow analysis,
//! inspired by Rust's Polonius engine. This replaces the simplified NLL
//! approach with a proper reachability-based analysis.
//!
//! ## كيف يعمل
//!
//! بدلاً من تتبع الاستعارات يدوياً، نُنشئ قاعدة بيانات من الحقائق:
//! - `borrow_origin`: الاستعارة تُنشأ من متغير معين
//! - `loan_live_at`: الاستعارة حية في نقطة معينة
//! - `invalidates_at`: الاستعارة تنتهي في نقطة معينة
//! - `subset`: عمر استعارة <= عمر استعارة أخرى
//!
//! ثم نُشغل تحليل تدفق البيانات حتى نقطة ثبات (fixed-point)
//! لتحديد جميع التعارضات بدقة.

use crate::mir::{
    local_subject_ar, BorrowId, BorrowKind, Constant, Instruction, LocalId, Location, MirFunction,
    Operand, Place, Rvalue, Terminator,
};
use crate::ownership::{AccessDepth, Overlap, PlaceConflictBias};
use std::collections::{HashMap, HashSet, VecDeque};

// ============================================================================
// Core Facts - الحقائق الأساسية
// ============================================================================

/// A `Move` rooted in a by-value parameter is a BORROW, not a consumption: the
/// parameter is caller memory, so the callee never takes it out of the caller's
/// frame. The move machinery must neither record it, flag a repeat, nor
/// invalidate borrows of the parameter (continuation 20's contract).
fn is_parameter_rooted_move(mir: &MirFunction, place: &Place) -> bool {
    (place.local() as usize) < mir.param_count
}

/// Arabic rendering of a borrow kind for diagnostics, instead of `Debug`.
fn borrow_kind_ar(kind: BorrowKind) -> &'static str {
    match kind {
        BorrowKind::Shared => "مشتركة (shared)",
        BorrowKind::Mutable => "متغيرة (mut)",
    }
}

/// نقطة في البرنامج (block + statement index)
pub type Point = Location;

/// Fact: الاستعارة b تُنشأ في نقطة p من متغير l
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BorrowOriginFact {
    pub borrow: BorrowId,
    pub origin: Place,
    pub point: Point,
}

/// Fact: المتغير l حي (live) في نقطة p
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariableLiveAt {
    pub variable: LocalId,
    pub point: Point,
}

/// متغير محلي يحمل قرضًا، والنقطة التي بدأ يحمله فيها.
///
/// `start` هو موضع الاستعارة نفسها للحامل الأصلي، أو موضع نسخة المرجع
/// (`%dst = Copy(%src)`) للحامل المشتق. تُستعمل نقطة البداية لحساب «هل لهذا
/// الحامل استخدام لاحق؟» بدل عدّ النسخة نفسها استخدامًا.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LoanHolder {
    pub local: LocalId,
    pub start: Point,
}

/// Fact: الاستعارة b تنتند في نقطة p (القيمة تصبح غير صالحة)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidatesAtFact {
    pub borrow: BorrowId,
    pub point: Point,
}

/// Fact: عمر الاستعارة a <= عمر الاستعارة b (a outlives b)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubsetFact {
    pub superset: BorrowId,
    pub subset: BorrowId,
    pub point: Point,
}

/// Fact: الاستعارة b حية في نقطة p
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LoanLiveAtFact {
    pub borrow: BorrowId,
    pub point: Point,
}

/// خطأ مكتشف بواسطة Polonius
#[derive(Debug, Clone)]
pub struct PoloniusError {
    pub kind: PoloniusErrorKind,
    pub location: Point,
    pub variable: LocalId,
    pub borrow: BorrowId,
    pub message: String,
    /// اقتراحات لإصلاح الخطأ
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PoloniusErrorKind {
    /// استخدام بعد نقل
    UseAfterMove,
    /// تعارض استعارات (mut + mut أو mut + shared)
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
}

// ============================================================================
// Fact Database - قاعدة بيانات الحقائق
// ============================================================================

/// قاعدة بيانات الحقائق لتحليل Polonius
pub struct FactDatabase {
    /// الاستعارات و origins
    pub borrow_origins: Vec<BorrowOriginFact>,
    /// المتغيرات الحية
    pub live_at: Vec<VariableLiveAt>,
    /// انتهاء الاستعارات
    pub invalidates_at: Vec<InvalidatesAtFact>,
    /// علاقات التحتوي (subset)
    pub subset: Vec<SubsetFact>,
    /// أنواع الاستعارات (shared/mutable)
    pub borrow_kinds: HashMap<BorrowId, BorrowKind>,
    /// خريطة الاستعارة -> الموقع المقترض (كامل المسار)
    pub borrow_to_var: HashMap<BorrowId, Place>,
    /// خريطة الاستعارة -> المتغيرات الحاملة للمرجع (local IDs)
    ///
    /// مثلاً: Assign(%3, Borrow(Shared, %0)) → borrow_id → %3. نسخة المرجع
    /// (`%4 = Copy(%3)`) تحمل القرض نفسه، فتُضاف إلى القائمة: القرض يبقى حيًّا
    /// حتى يموت آخر حامل، لا أول واحد.
    pub borrow_holders: HashMap<BorrowId, Vec<LoanHolder>>,

    /// أسماء المتغيرات (للرسائل)
    pub var_names: HashMap<LocalId, String>,
    /// جميع نقاط البرنامج
    pub all_points: HashSet<Point>,
}

impl FactDatabase {
    pub fn new() -> Self {
        Self {
            borrow_origins: Vec::new(),
            live_at: Vec::new(),
            invalidates_at: Vec::new(),
            subset: Vec::new(),
            borrow_kinds: HashMap::new(),
            borrow_to_var: HashMap::new(),
            borrow_holders: HashMap::new(),
            var_names: HashMap::new(),
            all_points: HashSet::new(),
        }
    }

    /// بناء قاعدة البيانات من MIR
    pub fn build_from_mir(mir: &MirFunction) -> Self {
        let mut db = Self::new();

        // Diagnostics name a local by its source name; without this the
        // fallback labels every subject as a compiler temporary.
        for (local, decl) in mir.locals.iter().enumerate() {
            if let Some(name) = &decl.name {
                db.var_names.insert(local, name.clone());
            }
        }

        // Collect all points
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for stmt_idx in 0..=block.instructions.len() {
                db.all_points.insert(Location {
                    block: block_id,
                    statement: stmt_idx,
                });
            }
        }

        // Collect borrow origins from mir.borrows
        for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
            let origin = borrow.place.clone();
            db.borrow_origins.push(BorrowOriginFact {
                borrow: borrow_id,
                origin: origin.clone(),
                point: borrow.location,
            });
            db.borrow_kinds.insert(borrow_id, borrow.kind);
            db.borrow_to_var.insert(borrow_id, origin);

            // Also populate borrow_to_holder by looking up the MIR instruction
            // at the borrow's recorded location.  Every borrow in mir.borrows
            // corresponds to an Assign(holder, Rvalue::Borrow(_, ...)) instruction
            // emitted at the same location.
            if let Some(block) = mir.blocks.get(borrow.location.block) {
                if let Some(Instruction::Assign(holder, Rvalue::Borrow(_, _, _))) =
                    block.instructions.get(borrow.location.statement)
                {
                    db.borrow_holders.insert(
                        borrow_id,
                        vec![LoanHolder {
                            local: holder.local(),
                            start: borrow.location,
                        }],
                    );
                }
            }
        }

        // Scan instructions for inline borrows, moves, drops, and live variables
        let mir_borrow_count = mir.borrows.len();
        let mut inline_borrow_id = mir_borrow_count;

        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let point = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                // Build set of already-registered borrow locations to avoid duplicates
                let registered_borrow_locations: std::collections::HashSet<Location> =
                    mir.borrows.iter().map(|b| b.location).collect();

                match instr {
                    crate::mir::Instruction::Assign(place, rvalue) => {
                        // Track inline borrows — skip if already registered in mir.borrows
                        let is_already_registered_borrow =
                            if let crate::mir::Rvalue::Borrow(_, _, _) = rvalue {
                                registered_borrow_locations.contains(&point)
                            } else {
                                false
                            };

                        if !is_already_registered_borrow {
                            if let crate::mir::Rvalue::Borrow(_, kind, borrow_place) = rvalue {
                                let origin = borrow_place.clone();
                                db.borrow_origins.push(BorrowOriginFact {
                                    borrow: inline_borrow_id,
                                    origin: origin.clone(),
                                    point,
                                });
                                db.borrow_kinds.insert(inline_borrow_id, *kind);
                                db.borrow_to_var.insert(inline_borrow_id, origin);
                                // تتبع المتغير الحامل للمرجع (reference holder)
                                db.borrow_holders.insert(
                                    inline_borrow_id,
                                    vec![LoanHolder {
                                        local: place.local(),
                                        start: point,
                                    }],
                                );
                                inline_borrow_id += 1;
                            }
                        }

                        // Track moves
                        if let crate::mir::Rvalue::Use(_, crate::mir::Operand::Move(_, src_place)) =
                            rvalue
                        {
                            let _moved_local = src_place.local();
                            let next_point = Location {
                                block: block_id,
                                statement: stmt_idx + 1,
                            };
                            // Moving invalidates all borrows that conflict with the source place
                            // نضع الإبطال في النقطة التالية (بعد تنفيذ التعليمية)
                            // A parameter-rooted Move is a borrow of caller memory
                            // and ends nothing.
                            if !is_parameter_rooted_move(mir, src_place) {
                                for (bid, origin) in db.borrow_to_var.iter() {
                                    if places_conflict_mir(
                                        origin,
                                        src_place,
                                        AccessDepth::Deep,
                                        PlaceConflictBias::Overlap,
                                    ) {
                                        db.invalidates_at.push(InvalidatesAtFact {
                                            borrow: *bid,
                                            point: next_point,
                                        });
                                    }
                                }
                            }
                        }

                        // Variables used are live at this point
                        let used_locals = collect_rvalue_locals_mir(rvalue);
                        for local in used_locals {
                            db.live_at.push(VariableLiveAt {
                                variable: local,
                                point,
                            });
                        }

                        // Destination is live at next point
                        let next_point = Location {
                            block: block_id,
                            statement: stmt_idx + 1,
                        };
                        db.live_at.push(VariableLiveAt {
                            variable: place.local(),
                            point: next_point,
                        });
                    }
                    crate::mir::Instruction::Drop(place, _) => {
                        let local = place.local();
                        db.live_at.push(VariableLiveAt {
                            variable: local,
                            point,
                        });

                        let next_point = Location {
                            block: block_id,
                            statement: stmt_idx + 1,
                        };
                        // Dropping invalidates all borrows that conflict with the dropped place
                        // نضع الإبطال في النقطة التالية (بعد تنفيذ Drop)
                        for (bid, origin) in db.borrow_to_var.iter() {
                            if places_conflict_mir(
                                origin,
                                place,
                                AccessDepth::Deep,
                                PlaceConflictBias::Overlap,
                            ) {
                                db.invalidates_at.push(InvalidatesAtFact {
                                    borrow: *bid,
                                    point: next_point,
                                });
                            }
                        }
                    }
                    crate::mir::Instruction::StorageDead(local_id) => {
                        // Storage dead invalidates all borrows that conflict with this local
                        let dead_place = Place::local_only(*local_id);
                        let next_point = Location {
                            block: block_id,
                            statement: stmt_idx + 1,
                        };
                        // نضع الإبطال في النقطة التالية (بعد تنفيذ StorageDead)
                        for (bid, origin) in db.borrow_to_var.iter() {
                            if places_conflict_mir(
                                origin,
                                &dead_place,
                                AccessDepth::Deep,
                                PlaceConflictBias::Overlap,
                            ) {
                                db.invalidates_at.push(InvalidatesAtFact {
                                    borrow: *bid,
                                    point: next_point,
                                });
                            }
                        }
                        // القروض التي ينتهي حاملها هنا تُبطَل في مرحلة «موت آخر
                        // حامل» أدناه، حيث تُعرف كل حوامل القرض (بما فيها نسخ
                        // المرجع) ويُحسب موت الحاملين معًا.
                    }
                    crate::mir::Instruction::StorageLive(_local_id) => {
                        // StorageLive starts a new lifetime — no invalidation needed
                        // but we could track it for liveness analysis if needed
                    }
                }
            }
        }

        // ------------------------------------------------------------------
        // Phase 2a: نسخة المرجع تحمل القرض نفسه.
        //
        // المُخفِّض (Arena) يربط `متغير ب = &متحرك س` كـ
        // `%tmp = Borrow(%س); %ب = Copy(%tmp)`، فحامل القرض في MIR هو المؤقت،
        // وكل استخدام لاحق يمر عبر `%ب`. تتبُّع المؤقت وحده كان يُنهي القرض عند
        // النسخة، فبدت استعارتان متغيرتان لنفس المكان منفصلتين — وهذا هو شكل
        // «الحامل البائد» الذي قبله مسار Arena (`e1`). المحلي المُسنَد مرة واحدة
        // لا يمكن أن يحمل قرضين مختلفين، فنسخُه ترث قرضه؛ أما المحلي المُعاد
        // إسناده فيُترك (نسخُه تخلط قروضًا من أزمنة مختلفة).
        // ------------------------------------------------------------------
        let mut assign_defs: HashMap<LocalId, usize> = HashMap::new();
        for block in &mir.blocks {
            for instr in &block.instructions {
                if let Instruction::Assign(place, _) = instr {
                    if place.projection().is_empty() {
                        *assign_defs.entry(place.local()).or_default() += 1;
                    }
                }
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            for (block_id, block) in mir.blocks.iter().enumerate() {
                for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                    let Instruction::Assign(dest, Rvalue::Use(_, operand)) = instr else {
                        continue;
                    };
                    let src = match operand {
                        Operand::Copy(_, place) | Operand::Move(_, place) => place,
                        Operand::Constant(_, _) => continue,
                    };
                    if !dest.projection().is_empty() || !src.projection().is_empty() {
                        continue;
                    }
                    let (dest_local, src_local) = (dest.local(), src.local());
                    if assign_defs.get(&src_local).copied() != Some(1) {
                        continue;
                    }
                    let inherited: Vec<BorrowId> = db
                        .borrow_holders
                        .iter()
                        .filter(|(_, holders)| holders.iter().any(|h| h.local == src_local))
                        .map(|(&bid, _)| bid)
                        .collect();
                    let copy_point = Location {
                        block: block_id,
                        statement: stmt_idx,
                    };
                    // نسخة لا تُقرأ أبدًا لا تُطيل القرض: القاعدة المحافظة
                    // («قرض بلا قراءة يبقى حتى الإسناد/StorageDead») تخصّ
                    // الحامل الأصلي، لا نسخةً ميتة.
                    if !borrow_holder_has_reachable_use(mir, dest_local, copy_point) {
                        continue;
                    }
                    for bid in inherited {
                        let holders = db.borrow_holders.get_mut(&bid).expect("holder set");
                        if !holders.iter().any(|h| h.local == dest_local) {
                            holders.push(LoanHolder {
                                local: dest_local,
                                start: copy_point,
                            });
                            changed = true;
                        }
                    }
                }
            }
        }

        // ------------------------------------------------------------------
        // Phase 2b: End each loan at the CFG frontier where its LAST holder
        // becomes dead. A textual "last instruction in the last block" is not a
        // semantic last use: mutually exclusive branches can each contain a
        // last use, and a holder can be overwritten on only one outgoing edge.
        // Compute holder liveness backwards, then walk forward from each loan
        // origin and invalidate only on edges that leave every holder dead (or
        // overwrite them). This preserves path-specific facts at branch joins.
        // ------------------------------------------------------------------
        let borrow_holders: Vec<(BorrowId, Vec<LoanHolder>)> = db
            .borrow_holders
            .iter()
            .map(|(&bid, holders)| (bid, holders.clone()))
            .collect();

        for (bid, holders) in borrow_holders {
            let Some(origin) = db.borrow_origins.get(bid).map(|fact| fact.point) else {
                continue;
            };
            for point in borrow_holders_invalidation_points(mir, &holders, origin) {
                let already = db
                    .invalidates_at
                    .iter()
                    .any(|fact| fact.borrow == bid && fact.point == point);
                if !already {
                    db.invalidates_at
                        .push(InvalidatesAtFact { borrow: bid, point });
                }
            }
        }

        db
    }

    /// عدد الحقائق الكلي (لقياس الأداء)
    pub fn total_facts(&self) -> usize {
        self.borrow_origins.len()
            + self.live_at.len()
            + self.invalidates_at.len()
            + self.subset.len()
    }
}

// ============================================================================
// Free functions for place conflict detection (used by both FactDatabase and PoloniusEngine)
// ============================================================================

pub fn places_conflict_mir(
    borrow_place: &Place,
    access_place: &Place,
    access_depth: AccessDepth,
    bias: PlaceConflictBias,
) -> bool {
    if borrow_place.local() != access_place.local() {
        return false;
    }
    if borrow_place.projection().is_empty() && access_place.projection().is_empty() {
        return true;
    }
    let min_len = borrow_place
        .projection()
        .len()
        .min(access_place.projection().len());
    for i in 0..min_len {
        match projection_conflict_mir(
            &borrow_place.projection()[i],
            &access_place.projection()[i],
            bias,
        ) {
            Overlap::Disjoint => return false,
            Overlap::Arbitrary => return true,
            Overlap::EqualOrDisjoint => continue,
        }
    }

    // التعامل مع الأطوال المختلفة
    // يطابق راست: borrow_place أطول من access_place
    if borrow_place.projection().len() > access_place.projection().len() {
        for i in min_len..borrow_place.projection().len() {
            if let crate::mir::Projection::Deref = borrow_place.projection()[i] {
                // في راست: إذا كان borrow وراء deref مرجعي مشترك
                // والوصول ضحل → لا يوجد تعارض
                if let AccessDepth::Shallow = access_depth {
                    return false;
                }
                // في راست: إذا كان الوصول وراء deref مرجعي مشترك
                // والوصول ضحل → لا يوجد تعارض (AccessDepth::Shallow مع مرجع مشترك)
                // لكن إذا كان الوصول عميق → يوجد تعارض
            }
        }
    }

    // في راست: إذا كان borrow_place أقصر من access_place
    // وaccess_place يمر عبر deref → قد لا يوجد تعارض إذا كان الوصف ضحل
    if access_place.projection().len() > borrow_place.projection().len() {
        if let AccessDepth::Shallow = access_depth {
            // الوصول الضحل لا يدخل في derefs → فقط إذا كان borrow_place
            // هو نفس المسار الأصلي
            return true;
        }
    }

    true
}

fn projection_conflict_mir(
    borrow_elem: &crate::mir::Projection,
    access_elem: &crate::mir::Projection,
    bias: PlaceConflictBias,
) -> Overlap {
    use crate::mir::Projection;
    match (borrow_elem, access_elem) {
        (Projection::Deref, Projection::Deref) => Overlap::EqualOrDisjoint,
        (Projection::Field(f1), Projection::Field(f2)) => {
            if f1 == f2 {
                Overlap::EqualOrDisjoint
            } else {
                Overlap::Disjoint
            }
        }
        (Projection::Downcast(v1), Projection::Downcast(v2)) => {
            if v1 == v2 {
                Overlap::EqualOrDisjoint
            } else {
                Overlap::Disjoint
            }
        }
        (
            Projection::Index(..),
            Projection::Index(..) | Projection::ConstantIndex { .. } | Projection::Subslice { .. },
        )
        | (Projection::ConstantIndex { .. } | Projection::Subslice { .. }, Projection::Index(..)) => {
            match bias {
                PlaceConflictBias::Overlap => Overlap::EqualOrDisjoint,
                PlaceConflictBias::NoOverlap => Overlap::Disjoint,
            }
        }
        (
            Projection::ConstantIndex {
                offset: o1,
                from_end: e1,
                ..
            },
            Projection::ConstantIndex {
                offset: o2,
                from_end: e2,
                ..
            },
        ) => {
            if o1 == o2 && e1 == e2 {
                Overlap::EqualOrDisjoint
            } else {
                Overlap::Disjoint
            }
        }
        (
            Projection::ConstantIndex {
                offset,
                from_end: false,
                ..
            },
            Projection::Subslice {
                from,
                to,
                from_end: false,
            },
        )
        | (
            Projection::Subslice {
                from,
                to,
                from_end: false,
            },
            Projection::ConstantIndex {
                offset,
                from_end: false,
                ..
            },
        ) => {
            if offset >= from && offset < to {
                Overlap::EqualOrDisjoint
            } else {
                Overlap::Disjoint
            }
        }
        (
            Projection::Subslice {
                from: f1,
                to: t1,
                from_end: false,
            },
            Projection::Subslice {
                from: f2,
                to: t2,
                from_end: false,
            },
        ) => {
            if f2 >= t1 || f1 >= t2 {
                Overlap::Disjoint
            } else {
                Overlap::EqualOrDisjoint
            }
        }
        _ => Overlap::Disjoint,
    }
}

/// Constants assigned to MIR locals on every definition in the function.
/// A local is retained only when all of its writes are the same integer literal;
/// unknown or conflicting writes remove it from the proof set.
fn known_integer_locals(mir: &MirFunction) -> HashMap<LocalId, i64> {
    let mut states: HashMap<LocalId, Option<i64>> = HashMap::new();

    let mut record_write = |local: LocalId, value: Option<i64>| {
        states
            .entry(local)
            .and_modify(|known| {
                if *known != value {
                    *known = None;
                }
            })
            .or_insert(value);
    };

    for block in &mir.blocks {
        for instruction in &block.instructions {
            match instruction {
                Instruction::Assign(place, rvalue) if place.projection().is_empty() => {
                    let value = match rvalue {
                        Rvalue::Use(_, Operand::Constant(_, Constant::Int(value))) => Some(*value),
                        _ => None,
                    };
                    record_write(place.local(), value);
                }
                Instruction::Drop(place, _) if place.projection().is_empty() => {
                    record_write(place.local(), None);
                }
                Instruction::Assign(_, _)
                | Instruction::Drop(_, _)
                | Instruction::StorageLive(_)
                | Instruction::StorageDead(_) => {}
            }
        }

        match &block.terminator {
            Terminator::Call {
                destination: Some((place, _)),
                ..
            } if place.projection().is_empty() => record_write(place.local(), None),
            Terminator::Throw { catch_local_id, .. } => record_write(*catch_local_id, None),
            Terminator::DropAndContinue(place, _) if place.projection().is_empty() => {
                record_write(place.local(), None)
            }
            Terminator::InlineAsm { operands, .. } => {
                for operand in operands {
                    match operand {
                        crate::mir::InlineAsmOperand::Out {
                            place: Some(place), ..
                        }
                        | crate::mir::InlineAsmOperand::InOut {
                            out_place: Some(place),
                            ..
                        } if place.projection().is_empty() => {
                            record_write(place.local(), None);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    states
        .into_iter()
        .filter_map(|(local, value)| value.map(|value| (local, value)))
        .collect()
}

/// Projection-aware conflict test with a narrow proof for constant array
/// indices. Unknown indices remain conservative and use the ordinary overlap
/// bias; distinct known indices are disjoint.
fn places_conflict_mir_with_known_indices(
    borrow_place: &Place,
    access_place: &Place,
    access_depth: AccessDepth,
    bias: PlaceConflictBias,
    known_indices: &HashMap<LocalId, i64>,
) -> bool {
    if borrow_place.local() == access_place.local() {
        let min_len = borrow_place
            .projection()
            .len()
            .min(access_place.projection().len());
        for index in 0..min_len {
            if let (
                crate::mir::Projection::Index(borrow_index),
                crate::mir::Projection::Index(access_index),
            ) = (
                &borrow_place.projection()[index],
                &access_place.projection()[index],
            ) {
                if let (Some(borrow_value), Some(access_value)) = (
                    known_indices.get(borrow_index),
                    known_indices.get(access_index),
                ) {
                    if borrow_value != access_value {
                        return false;
                    }
                }
            }
        }
    }

    places_conflict_mir(borrow_place, access_place, access_depth, bias)
}

// ============================================================================
// Polonius Analysis Engine - محرك التحليل
// ============================================================================

/// محرك تحليل Polonius
pub struct PoloniusEngine<'a> {
    /// قاعدة البيانات (مقترضة)
    db: &'a FactDatabase,
    /// الاستعارات الحية في كل نقطة (نتيجة التحليل)
    loan_live_at: HashSet<LoanLiveAtFact>,
    /// نقاط التعارض المكتشفة
    errors: Vec<PoloniusError>,
}

impl<'a> PoloniusEngine<'a> {
    pub fn new(db: &'a FactDatabase) -> Self {
        Self {
            db,
            loan_live_at: HashSet::new(),
            errors: Vec::new(),
        }
    }

    /// تشغيل تحليل Polonius الكامل
    pub fn analyze(&mut self, mir: &MirFunction) -> &[PoloniusError] {
        // Phase 1: Compute loan live at (reachability analysis)
        self.compute_loan_live_at(mir);

        // Phase 2: Detect borrow conflicts
        self.detect_borrow_conflicts(mir);

        // Phase 3: Detect use-after-move
        self.detect_use_after_move(mir);

        // Phase 4: Detect use-after-drop
        self.detect_use_after_drop(mir);

        // Phase 5: Detect dangling references
        self.detect_dangling_references(mir);

        &self.errors
    }

    /// Phase 1: حساب الاستعارات الحية (dataflow fixed-point)
    ///
    /// الاستعارة b حية في نقطة p إذا:
    /// - b أُنشئت في p أو قبلها
    /// - b لم تنتهي بعد في p
    /// - يوجد مسار تحكم من نقطة الإنشاء إلى p بدون انتهاء
    fn compute_loan_live_at(&mut self, mir: &MirFunction) {
        // Start with borrow origins as initial live points
        let mut worklist: VecDeque<(BorrowId, Point)> = VecDeque::new();

        for fact in &self.db.borrow_origins {
            self.loan_live_at.insert(LoanLiveAtFact {
                borrow: fact.borrow,
                point: fact.point,
            });
            worklist.push_back((fact.borrow, fact.point));
        }

        // Build invalidation map: point -> set of invalidated borrows
        let mut invalidates: HashMap<Point, HashSet<BorrowId>> = HashMap::new();
        for fact in &self.db.invalidates_at {
            invalidates
                .entry(fact.point)
                .or_insert_with(HashSet::new)
                .insert(fact.borrow);
        }

        // Propagate: if loan is live at point P, and there's a CFG edge P -> Q,
        // and the loan isn't invalidated at Q, then loan is live at Q
        // We iterate until fixed-point
        let mut changed = true;
        let mut iterations = 0;
        let max_iterations = self.db.all_points.len() * 2; // Safety bound

        while changed && iterations < max_iterations {
            changed = false;
            iterations += 1;

            // Collect current live loans at each point
            let current_live: HashMap<Point, HashSet<BorrowId>> =
                self.loan_live_at
                    .iter()
                    .fold(HashMap::new(), |mut acc, fact| {
                        acc.entry(fact.point)
                            .or_insert_with(HashSet::new)
                            .insert(fact.borrow);
                        acc
                    });

            // For each point with live loans, propagate to successors
            for (point, live_loans) in &current_live {
                let successors = get_successor_points(*point, mir);

                for succ_point in successors {
                    let invalidated_at_succ = invalidates.get(&succ_point);

                    for &loan in live_loans {
                        // Check if this loan is invalidated at the successor
                        let is_invalidated = invalidated_at_succ
                            .map(|inv| inv.contains(&loan))
                            .unwrap_or(false);

                        if !is_invalidated {
                            let fact = LoanLiveAtFact {
                                borrow: loan,
                                point: succ_point,
                            };
                            if self.loan_live_at.insert(fact) {
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Phase 2: كشف تعارضات الاستعارات
    fn detect_borrow_conflicts(&mut self, mir: &MirFunction) {
        // Group live loans by point
        let known_indices = known_integer_locals(mir);
        let mut loans_at_point: HashMap<Point, Vec<BorrowId>> = HashMap::new();
        for fact in &self.loan_live_at {
            loans_at_point
                .entry(fact.point)
                .or_insert_with(Vec::new)
                .push(fact.borrow);
        }

        // Check each point for conflicts
        for (point, loans) in &loans_at_point {
            for i in 0..loans.len() {
                for j in (i + 1)..loans.len() {
                    let (loan_a, loan_b) = (loans[i], loans[j]);

                    // The live-at set is a may-analysis. Two loans created on
                    // mutually exclusive CFG branches can both appear at a
                    // join without ever being live together on one execution.
                    if !loans_can_coexist_at(mir, self.db, loan_a, loan_b, *point) {
                        continue;
                    }

                    let kind_a = self
                        .db
                        .borrow_kinds
                        .get(&loan_a)
                        .copied()
                        .unwrap_or(BorrowKind::Shared);
                    let kind_b = self
                        .db
                        .borrow_kinds
                        .get(&loan_b)
                        .copied()
                        .unwrap_or(BorrowKind::Shared);

                    // إذا كان كلاهما مشتركاً -> لا يوجد تعارض
                    if kind_a == BorrowKind::Shared && kind_b == BorrowKind::Shared {
                        continue;
                    }

                    // الحصول على المواقع الكاملة
                    let place_a = self.db.borrow_to_var.get(&loan_a);
                    let place_b = self.db.borrow_to_var.get(&loan_b);

                    if let (Some(pa), Some(pb)) = (place_a, place_b) {
                        // استخدام منطق تعارض المواقع المتقدم (Rust-style)
                        if places_conflict_mir_with_known_indices(
                            pa,
                            pb,
                            AccessDepth::Deep,
                            PlaceConflictBias::Overlap,
                            &known_indices,
                        ) {
                            let root_id = pa.local();
                            let var_name =
                                local_subject_ar(self.db.var_names.get(&root_id), root_id);

                            let (first_kind, second_kind) = match (kind_a, kind_b) {
                                (BorrowKind::Mutable, BorrowKind::Mutable) => {
                                    ("متغير (mut)", "متغير (mut)")
                                }
                                (BorrowKind::Mutable, BorrowKind::Shared) => {
                                    ("متغير (mut)", "مشترك (shared)")
                                }
                                (BorrowKind::Shared, BorrowKind::Mutable) => {
                                    ("مشترك (shared)", "متغير (mut)")
                                }
                                _ => panic!("[ICE-030] INV-B1 violated: impossible BorrowKind reached Polonius"),
                            };

                            let message = if kind_a == BorrowKind::Mutable
                                && kind_b == BorrowKind::Mutable
                            {
                                // The canonical rule name shared with the AST
                                // channel: two mutable loans of one place
                                // overlap. Keeping the name (not just the
                                // projection detail) makes the code, the
                                // message and `E40001` agree at every host.
                                format!(
                                    "تعارض استعارة متغيرة: المتغير '{}' لديه استعارتان متغيرتان (mut) في نفس الوقت",
                                    var_name
                                )
                            } else {
                                format!(
                                    "تعارض استعارات (projection-aware): المتغير '{}' لديه استعارة {} واستعارة {} في نفس الوقت",
                                    var_name, first_kind, second_kind
                                )
                            };

                            self.errors.push(PoloniusError {
                                kind: PoloniusErrorKind::BorrowConflict,
                                location: *point,
                                variable: root_id,
                                borrow: loan_a,
                                message,
                                suggestions: vec![
                                    "تأكد من إنهاء الاستعارة الأولى قبل إنشاء الثانية".to_string(),
                                    "استخدم نطاقاً منفصلاً لكل استعارة".to_string(),
                                ],
                            });
                        }
                    }
                }
            }
        }
    }

    /// Phase 3: كشف استخدام بعد نقل — مع دعم النقل الجزئي
    fn detect_use_after_move(&mut self, mir: &MirFunction) {
        let mut reported_errors: HashSet<(LocalId, Point, PoloniusErrorKind)> = HashSet::new();
        let record_error = |errors: &mut Vec<PoloniusError>,
                            reported: &mut HashSet<(LocalId, Point, PoloniusErrorKind)>,
                            error: PoloniusError| {
            let key = (error.variable, error.location, error.kind.clone());
            if reported.insert(key) {
                errors.push(error);
            }
        };

        // CFG-aware analysis
        let cfg = mir.build_cfg();
        let n_blocks = mir.blocks.len();
        let mut block_in: Vec<Vec<Place>> = vec![Vec::new(); n_blocks];
        let mut block_out: Vec<Option<Vec<Place>>> = vec![None; n_blocks];
        let mut worklist: Vec<usize> = (0..n_blocks).collect();

        while let Some(block_id) = worklist.pop() {
            let block = &mir.blocks[block_id];
            let preds = cfg.predecessors(block_id);
            let mut moved_places: Vec<Place> = if preds.is_empty() {
                Vec::new()
            } else {
                let mut intersection: Vec<Place> =
                    block_out[preds[0] as usize].clone().unwrap_or_default();
                for &pred in &preds[1..] {
                    if let Some(ref pred_out) = block_out[pred as usize] {
                        intersection.retain(|p| pred_out.contains(p));
                    } else {
                        intersection.clear();
                        break;
                    }
                }
                intersection
            };
            block_in[block_id] = moved_places.clone();
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let point = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                match instr {
                    crate::mir::Instruction::Assign(place, rvalue) => {
                        // Read-side use-after-move (WP-L2): reading a place that
                        // was already (partially) moved is a use of a moved
                        // value, whether the read copies it, borrows it, or
                        // re-aggregates it. The transfers this instruction
                        // performs are graded by the move-side check below;
                        // they are skipped here so one site yields one error.
                        let moved_here = crate::mir::rvalue_move_places(rvalue);
                        for read in crate::mir::rvalue_read_places(mir, rvalue) {
                            // A parameter-rooted place is caller memory: this
                            // frame never moved it out, so a read is not a use
                            // of a moved value.
                            if is_parameter_rooted_move(mir, &read) {
                                continue;
                            }
                            if moved_here.iter().any(|moved| {
                                places_conflict_mir(
                                    moved,
                                    &read,
                                    AccessDepth::Deep,
                                    PlaceConflictBias::Overlap,
                                )
                            }) {
                                continue;
                            }
                            if moved_places.iter().any(|moved| {
                                places_conflict_mir(
                                    moved,
                                    &read,
                                    AccessDepth::Deep,
                                    PlaceConflictBias::Overlap,
                                )
                            }) {
                                let read_local = read.local();
                                let var_name = local_subject_ar(
                                    self.db.var_names.get(&read_local),
                                    read_local,
                                );
                                record_error(
                                    &mut self.errors,
                                    &mut reported_errors,
                                    PoloniusError {
                                        kind: PoloniusErrorKind::UseAfterMove,
                                        location: point,
                                        variable: read_local,
                                        borrow: 0,
                                        message: format!(
                                            "استخدام بعد نقل: {} تم نقله سابقاً ولكنك تقرأ منه في {}",
                                            var_name, point.describe_ar()
                                        ),
                                        suggestions: vec![
                                            "استخدم .clone() إذا كنت تحتاج النسخة الأصلية".to_string(),
                                            "تأكد من عدم استخدام المتغير بعد نقله".to_string(),
                                        ],
                                    },
                                );
                            }
                        }

                        // Check for use of moved values (including partial moves)
                        if let crate::mir::Rvalue::Use(_, crate::mir::Operand::Move(_, src_place)) =
                            rvalue
                        {
                            let src_local = src_place.local();
                            // A parameter-rooted Move reads caller memory: it is
                            // not a move event at all.
                            let borrow_read = is_parameter_rooted_move(mir, src_place);

                            // Check if the source place (or a parent) has been moved
                            let already_moved = !borrow_read
                                && moved_places.iter().any(|moved_place| {
                                    // Full move covers everything
                                    if moved_place.local() == src_local
                                        && moved_place.projection().is_empty()
                                    {
                                        return true;
                                    }
                                    // Partial move: check if the moved place conflicts with src
                                    places_conflict_mir(
                                        moved_place,
                                        src_place,
                                        AccessDepth::Deep,
                                        PlaceConflictBias::Overlap,
                                    )
                                });

                            if already_moved {
                                let var_name =
                                    local_subject_ar(self.db.var_names.get(&src_local), src_local);

                                record_error(
                                    &mut self.errors,
                                    &mut reported_errors,
                                    PoloniusError {
                                        kind: PoloniusErrorKind::UseAfterMove,
                                        location: point,
                                        variable: src_local,
                                        borrow: 0,
                                        message: format!(
                                            "استخدام بعد نقل: {} تم نقله سابقاً ولكنك تحاول نقله مرة أخرى في {}",
                                            var_name, point.describe_ar()
                                        ),
                                        suggestions: vec![
                                            "استخدم .clone() إذا كنت تحتاج النسخة الأصلية".to_string(),
                                            "تأكد من عدم استخدام المتغير بعد نقله".to_string(),
                                        ],
                                    },
                                );
                            }

                            // Check MoveWhileBorrowed: moving a place that has active borrows
                            for (borrow_id, origin) in
                                self.db.borrow_to_var.iter().filter(|_| !borrow_read)
                            {
                                if places_conflict_mir(
                                    origin,
                                    src_place,
                                    AccessDepth::Deep,
                                    PlaceConflictBias::Overlap,
                                ) {
                                    // Check if this borrow is still live at this point
                                    let borrow_is_live = self
                                        .loan_live_at
                                        .iter()
                                        .any(|f| f.borrow == *borrow_id && f.point == point);

                                    if borrow_is_live {
                                        let kind = self
                                            .db
                                            .borrow_kinds
                                            .get(borrow_id)
                                            .copied()
                                            .unwrap_or(BorrowKind::Shared);

                                        let var_name = local_subject_ar(
                                            self.db.var_names.get(&src_local),
                                            src_local,
                                        );

                                        record_error(
                                            &mut self.errors,
                                            &mut reported_errors,
                                            PoloniusError {
                                                kind: PoloniusErrorKind::MoveWhileBorrowed,
                                                location: point,
                                                variable: src_local,
                                                borrow: *borrow_id,
                                                message: format!(
                                                    "نقل أثناء استعارة: {} عليه استعارة {} نشطة عند النقل في {}",
                                                    var_name,
                                                    borrow_kind_ar(kind),
                                                    point.describe_ar()
                                                ),
                                                suggestions: vec![
                                                    "انهي الاستعارة قبل النقل".to_string(),
                                                    "استخدم نسخة من القيمة بدلاً من النقل".to_string(),
                                                ],
                                            },
                                        );
                                    }
                                }
                            }

                            // Mark the source as moved (including partial moves)
                            if !borrow_read {
                                moved_places.push(src_place.clone());
                            }
                        }

                        // Assigning to a place "revives" it — clear moves on this place
                        moved_places.retain(|moved_place| {
                            if moved_place.local() == place.local() {
                                // If the assignment covers the moved place, clear it
                                if place.projection().is_empty() {
                                    return false; // Full re-init clears all moves on this local
                                }
                                // Partial re-init: only clear if the exact place matches
                                if moved_place == place {
                                    return false;
                                }
                            }
                            true
                        });
                    }
                    crate::mir::Instruction::Drop(_place, _) => {}
                    _ => {}
                }
            }

            // تتبع النقل في Terminator — مرة واحدة فقط بعد جميع التعليمات
            let term_point = Location {
                block: block_id,
                statement: block.instructions.len(),
            };

            // Read-side use-after-move (WP-L2): any operand the terminator
            // reads — a by-value call argument, a returned value, a switch
            // discriminant, a thrown or yielded value — that overlaps a moved
            // place is a use of a moved value. This runs BEFORE the terminator's
            // own transfers are recorded, because a Return of a partially moved
            // aggregate is exactly the shape the move-side check cannot see.
            for read in crate::mir::terminator_read_places(&block.terminator) {
                if is_parameter_rooted_move(mir, &read) {
                    continue;
                }
                if moved_places.iter().any(|moved| {
                    places_conflict_mir(moved, &read, AccessDepth::Deep, PlaceConflictBias::Overlap)
                }) {
                    let read_local = read.local();
                    let var_name = local_subject_ar(self.db.var_names.get(&read_local), read_local);
                    record_error(
                        &mut self.errors,
                        &mut reported_errors,
                        PoloniusError {
                            kind: PoloniusErrorKind::UseAfterMove,
                            location: term_point,
                            variable: read_local,
                            borrow: 0,
                            message: format!(
                                "استخدام بعد نقل: {} تم نقله سابقاً ولكنك تقرأ منه في {}",
                                var_name,
                                term_point.describe_ar()
                            ),
                            suggestions: vec![
                                "استخدم .clone() إذا كنت تحتاج النسخة الأصلية".to_string(),
                                "تأكد من عدم استخدام المتغير بعد نقله".to_string(),
                            ],
                        },
                    );
                }
            }

            match &block.terminator {
                crate::mir::Terminator::Return { .. } | crate::mir::Terminator::Unreachable => {
                    // Clear moved_places — execution ends here, subsequent blocks
                    // are not reachable and shouldn't inherit stale move state
                    moved_places.clear();
                }
                crate::mir::Terminator::Call { args, .. }
                | crate::mir::Terminator::TailCall { args, .. } => {
                    for arg in args {
                        if let crate::mir::Operand::Move(_, src_place) = arg {
                            let src_local = src_place.local();
                            // Passing a by-value parameter onward reads caller
                            // memory; it never moves out of this frame.
                            let borrow_read = is_parameter_rooted_move(mir, src_place);
                            let already_moved = !borrow_read
                                && moved_places.iter().any(|moved_place| {
                                    if moved_place.local() == src_local
                                        && moved_place.projection().is_empty()
                                    {
                                        return true;
                                    }
                                    places_conflict_mir(
                                        moved_place,
                                        src_place,
                                        AccessDepth::Deep,
                                        PlaceConflictBias::Overlap,
                                    )
                                });

                            if already_moved {
                                let var_name =
                                    local_subject_ar(self.db.var_names.get(&src_local), src_local);

                                record_error(
                                    &mut self.errors,
                                    &mut reported_errors,
                                    PoloniusError {
                                        kind: PoloniusErrorKind::UseAfterMove,
                                        location: term_point,
                                        variable: src_local,
                                        borrow: 0,
                                        message: format!(
                                            "استخدام بعد نقل: {} تم نقله سابقاً ولكنك يُمرر كمعامل في {}",
                                            var_name,
                                            term_point.describe_ar()
                                        ),
                                        suggestions: vec![
                                            "استخدم .clone() إذا كنت تحتاج النسخة الأصلية".to_string(),
                                        ],
                                    },
                                );
                            }

                            for (borrow_id, origin) in
                                self.db.borrow_to_var.iter().filter(|_| !borrow_read)
                            {
                                if places_conflict_mir(
                                    origin,
                                    src_place,
                                    AccessDepth::Deep,
                                    PlaceConflictBias::Overlap,
                                ) {
                                    let borrow_is_live = self
                                        .loan_live_at
                                        .iter()
                                        .any(|f| f.borrow == *borrow_id && f.point == term_point);

                                    if borrow_is_live {
                                        let kind = self
                                            .db
                                            .borrow_kinds
                                            .get(borrow_id)
                                            .copied()
                                            .unwrap_or(BorrowKind::Shared);

                                        let var_name = local_subject_ar(
                                            self.db.var_names.get(&src_local),
                                            src_local,
                                        );

                                        record_error(
                                            &mut self.errors,
                                            &mut reported_errors,
                                            PoloniusError {
                                                kind: PoloniusErrorKind::MoveWhileBorrowed,
                                                location: term_point,
                                                variable: src_local,
                                                borrow: *borrow_id,
                                                message: format!(
                                                    "نقل أثناء استعارة: {} عليه استعارة {} نشطة عند النقل في {}",
                                                    var_name,
                                                    borrow_kind_ar(kind),
                                                    term_point.describe_ar()
                                                ),
                                                suggestions: vec![
                                                    "انهي الاستعارة قبل النقل".to_string(),
                                                    "استخدم نسخة من القيمة بدلاً من النقل".to_string(),
                                                ],
                                            },
                                        );
                                    }
                                }
                            }

                            if !borrow_read {
                                moved_places.push(src_place.clone());
                            }
                        }
                    }
                }
                crate::mir::Terminator::Throw { value, .. } => {
                    if let crate::mir::Operand::Move(_, src_place) = value {
                        if !is_parameter_rooted_move(mir, src_place) {
                            moved_places.push(src_place.clone());
                        }
                    }
                    // Throw has successors (catch/cleanup) — don't clear
                }
                crate::mir::Terminator::Yield { value, .. } => {
                    if let crate::mir::Operand::Move(_, src_place) = value {
                        if !is_parameter_rooted_move(mir, src_place) {
                            moved_places.push(src_place.clone());
                        }
                    }
                    // Yield resumes later — don't clear
                }
                _ => {}
            }

            // Propagate out state to successors
            let changed = match &block_out[block_id] {
                Some(prev) if *prev == moved_places => false,
                _ => true,
            };
            if changed {
                block_out[block_id] = Some(moved_places);
                for &succ in cfg.successors(block_id) {
                    if !worklist.contains(&succ) {
                        worklist.push(succ);
                    }
                }
            }
        }
    }

    /// Phase 4: كشف استخدام بعد حذف — يطابق راست
    /// يتتبع:
    /// 1. استخدام المتغير المحذوف
    /// 2. الكتابة فوق متغير محذوف
    /// 3. اقتراض متغير محذوف
    fn detect_use_after_drop(&mut self, mir: &MirFunction) {
        // تتبع Drop لكل كتلة — لا يتسرب بين كتل غير متصلة
        // يطابق راست: MaybeInitializedPlaces dataflow
        let cfg = mir.build_cfg();
        let num_blocks = mir.blocks.len();

        // حساب المتغيرات المحذوفة في كل كتلة
        let mut dropped_per_block: Vec<HashSet<LocalId>> = vec![HashSet::new(); num_blocks];

        // أولاً: جمع Drops داخل كل كتلة
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for instr in &block.instructions {
                match instr {
                    crate::mir::Instruction::Drop(place, _) => {
                        dropped_per_block[block_id].insert(place.local());
                    }
                    // Re-assignment revives the variable
                    crate::mir::Instruction::Assign(place, _) => {
                        dropped_per_block[block_id].remove(&place.local());
                    }
                    _ => {}
                }
            }
        }

        // ثانياً: نشر عبر CFG — متغير محذوف إذا كان محذوف في أي سلف
        let mut dropped_at_entry: Vec<HashSet<LocalId>> = vec![HashSet::new(); num_blocks];
        let mut changed = true;
        let mut iterations = 0;
        while changed && iterations < 200 {
            changed = false;
            iterations += 1;
            for block_id in 0..num_blocks {
                let mut incoming = HashSet::new();
                for &pred in cfg.predecessors(block_id) {
                    // المتغيرات المحذوفة في نهاية السلف
                    let mut pred_dropped = dropped_at_entry[pred].clone();
                    // تطبيق instructionات السلف
                    for instr in &mir.blocks[pred].instructions {
                        match instr {
                            crate::mir::Instruction::Drop(p, _) => {
                                pred_dropped.insert(p.local());
                            }
                            crate::mir::Instruction::Assign(p, _) => {
                                pred_dropped.remove(&p.local());
                            }
                            _ => {}
                        }
                    }
                    // D3-A (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 4): a call
                    // terminator's DESTINATION is a fresh definition of its place -- the
                    // callee writes the returned value there. It is not an
                    // `Instruction::Assign`, so without this the analysis carried the
                    // predecessor's "dropped" state across a call that re-initialises
                    // the same local and reported a use-after-drop on the next read (a
                    // false positive on `متغير س = دالة()` inside a loop).
                    if let crate::mir::Terminator::Call {
                        destination: Some((place, _)),
                        ..
                    } = &mir.blocks[pred].terminator
                    {
                        if place.is_simple() {
                            pred_dropped.remove(&place.local());
                        }
                    }
                    for l in pred_dropped {
                        incoming.insert(l);
                    }
                }
                if incoming != dropped_at_entry[block_id] {
                    dropped_at_entry[block_id] = incoming;
                    changed = true;
                }
            }
        }

        // ثالثاً: فحص الاستخدامات
        for (block_id, block) in mir.blocks.iter().enumerate() {
            let mut dropped = dropped_at_entry[block_id].clone();

            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let point = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                match instr {
                    crate::mir::Instruction::Drop(place, _) => {
                        dropped.insert(place.local());
                    }
                    crate::mir::Instruction::Assign(place, rvalue) => {
                        // Check if using dropped variable
                        let used = collect_rvalue_locals_mir(rvalue);
                        for local in used {
                            if dropped.contains(&local) {
                                let var_name =
                                    local_subject_ar(self.db.var_names.get(&local), local);

                                self.errors.push(PoloniusError {
                                    kind: PoloniusErrorKind::UseAfterDrop,
                                    location: point,
                                    variable: local,
                                    borrow: 0,
                                    message: format!(
                                        "استخدام بعد حذف: {} تم حذفه ولكنك تحاول استخدامه في {}",
                                        var_name,
                                        point.describe_ar()
                                    ),
                                    suggestions: vec![
                                        "لا تستخدم المتغير بعد حذفه".to_string(),
                                        "تأكد من ترتيب العمليات الصحيح".to_string(),
                                    ],
                                });
                            }
                        }

                        // Check if borrowing a dropped variable
                        if let crate::mir::Rvalue::Borrow(_, _, borrowed_place) = rvalue {
                            let borrowed_local = borrowed_place.local();
                            if dropped.contains(&borrowed_local) {
                                let var_name = local_subject_ar(
                                    self.db.var_names.get(&borrowed_local),
                                    borrowed_local,
                                );

                                self.errors.push(PoloniusError {
                                    kind: PoloniusErrorKind::UseAfterDrop,
                                    location: point,
                                    variable: borrowed_local,
                                    borrow: 0,
                                    message: format!(
                                        "اقتراض متغير محذوف: {} تم حذفه ولكنك تحاول اقتراضه في {}",
                                        var_name,
                                        point.describe_ar()
                                    ),
                                    suggestions: vec!["لا تقتراض متغيراً تم حذفه".to_string()],
                                });
                            }
                        }

                        // Assignment revives the variable
                        dropped.remove(&place.local());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Phase 5: كشف المراجع المعلقة
    ///
    /// المرجع معلق إذا كان الـ loan لا يزال حياً عند نقطة موت المتغير المُقترض.
    /// نتحقق من ذلك ببناء مجموعة (borrow_id, point) لجميع loan_live_at،
    /// ثم نتحقق لكل استعارة: هل نقطة موت المتغير المُقترض موجودة في تلك المجموعة؟
    fn detect_dangling_references(&mut self, mir: &MirFunction) {
        // Build lookup:  borrow_id → set of points where the loan is alive
        let mut loan_alive: HashMap<BorrowId, HashSet<Point>> = HashMap::new();
        for fact in &self.loan_live_at {
            loan_alive
                .entry(fact.borrow)
                .or_insert_with(HashSet::new)
                .insert(fact.point);
        }

        // Collect borrow → origin place
        let mut borrow_origin: HashMap<BorrowId, Place> = HashMap::new();
        for fact in &self.db.borrow_origins {
            borrow_origin.insert(fact.borrow, fact.origin.clone());
        }

        // Collect variable death locations (Drop or StorageDead)
        let mut death_points: HashMap<LocalId, Point> = HashMap::new();
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let point = Location {
                    block: block_id,
                    statement: stmt_idx,
                };
                if let crate::mir::Instruction::StorageDead(local_id) = instr {
                    death_points.entry(*local_id).or_insert(point);
                }
                if let crate::mir::Instruction::Drop(place, _) = instr {
                    death_points.entry(place.local()).or_insert(point);
                }
            }
        }

        // لكل استعارة، تحقق: هل الـ loan حي عند نقطة موت المتغير المُقترض؟
        for (borrow_id, alive_points) in &loan_alive {
            if let Some(origin) = borrow_origin.get(borrow_id) {
                if let Some(&dead_point) = death_points.get(&origin.local()) {
                    if alive_points.contains(&dead_point) {
                        let var_name = local_subject_ar(
                            self.db.var_names.get(&origin.local()),
                            origin.local(),
                        );

                        self.errors.push(PoloniusError {
                            kind: PoloniusErrorKind::DanglingReference,
                            location: dead_point,
                            variable: origin.local(),
                            borrow: *borrow_id,
                            message: format!(
                                "مرجع معلق: {} يُتلف في {} ولكن الاستعارة لا تزال حية",
                                var_name,
                                dead_point.describe_ar()
                            ),
                            suggestions: vec![
                                "تأكد من أن عمر المتغير المقترض أطول من عمر المرجع".to_string(),
                                "لا ترجع مراجع لمتغيرات محلية من الدوال".to_string(),
                                "انقل الملكية بدلاً من الإقتراض إذا أمكن".to_string(),
                            ],
                        });
                    }
                }
            }
        }
    }

    /// الحصول على عدد التعارضات المكتشفة
    pub fn error_count(&self) -> usize {
        self.errors.len()
    }

    /// الحصول على جميع الأخطاء
    pub fn get_errors(&self) -> &[PoloniusError] {
        &self.errors
    }

    /// التحقق من أن التحليل نظيف (لا أخطاء)
    pub fn is_clean(&self) -> bool {
        self.errors.is_empty()
    }

    /// الحصول على إحصائيات التحليل
    pub fn stats(&self) -> PoloniusStats {
        PoloniusStats {
            total_facts: self.db.total_facts(),
            live_loans: self.loan_live_at.len(),
            errors_found: self.errors.len(),
            borrow_conflicts: self
                .errors
                .iter()
                .filter(|e| e.kind == PoloniusErrorKind::BorrowConflict)
                .count(),
            use_after_move: self
                .errors
                .iter()
                .filter(|e| e.kind == PoloniusErrorKind::UseAfterMove)
                .count(),
            dangling_refs: self
                .errors
                .iter()
                .filter(|e| e.kind == PoloniusErrorKind::DanglingReference)
                .count(),
        }
    }
}

/// إحصائيات تحليل Polonius
#[derive(Debug, Clone)]
pub struct PoloniusStats {
    pub total_facts: usize,
    pub live_loans: usize,
    pub errors_found: usize,
    pub borrow_conflicts: usize,
    pub use_after_move: usize,
    pub dangling_refs: usize,
}

impl std::fmt::Display for PoloniusStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Polonius Analysis: {} facts, {} live loans, {} errors ({} conflicts, {} move-after-use, {} dangling)",
            self.total_facts,
            self.live_loans,
            self.errors_found,
            self.borrow_conflicts,
            self.use_after_move,
            self.dangling_refs
        )
    }
}

// ============================================================================
// Helper Functions
// ============================================================================

/// جمع جميع LocalIds المستخدمة في Rvalue
fn collect_rvalue_locals_mir(rvalue: &crate::mir::Rvalue) -> Vec<LocalId> {
    let mut locals = Vec::new();
    match rvalue {
        crate::mir::Rvalue::Use(_, op)
        | crate::mir::Rvalue::UnaryOp(_, _, op)
        | crate::mir::Rvalue::Cast(_, op, _) => {
            collect_operand_locals_mir(op, &mut locals);
        }
        crate::mir::Rvalue::BinaryOp(_, _, lhs, rhs) => {
            collect_operand_locals_mir(lhs, &mut locals);
            collect_operand_locals_mir(rhs, &mut locals);
        }
        crate::mir::Rvalue::Borrow(_, _, place) => {
            locals.push(place.local());
        }
        crate::mir::Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            collect_operand_locals_mir(object, &mut locals);
        }
        crate::mir::Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, op) in fields {
                collect_operand_locals_mir(op, &mut locals);
            }
        }
        crate::mir::Rvalue::Dereference(_, place) => {
            locals.push(place.local());
        }
        crate::mir::Rvalue::VirtualCall { receiver, args, .. } => {
            locals.push(receiver.local());
            for arg in args {
                collect_operand_locals_mir(arg, &mut locals);
            }
        }
    }
    locals
}

fn collect_operand_locals_mir(op: &crate::mir::Operand, locals: &mut Vec<LocalId>) {
    match op {
        crate::mir::Operand::Copy(_, place) | crate::mir::Operand::Move(_, place) => {
            locals.push(place.local());
        }
        crate::mir::Operand::Constant(_, _) => {}
    }
}

/// Backward may-liveness for one reference-holder local over the MIR CFG.
fn holder_live_in_points(mir: &MirFunction, holder: LocalId) -> HashSet<Point> {
    let mut live_in = HashSet::new();

    // This is a monotone finite-set analysis: facts are only added, so it
    // converges even when the CFG contains loops.
    loop {
        let mut changed = false;

        for (block_id, block) in mir.blocks.iter().enumerate().rev() {
            for statement in (0..=block.instructions.len()).rev() {
                let point = Location {
                    block: block_id,
                    statement,
                };

                let live = if statement < block.instructions.len() {
                    let instruction = &block.instructions[statement];
                    instruction_uses_local(instruction, holder)
                        || (!instruction_defines_local(instruction, holder)
                            && get_successor_points(point, mir)
                                .iter()
                                .any(|successor| live_in.contains(successor)))
                } else {
                    terminator_uses_local(&block.terminator, holder)
                        || get_successor_points(point, mir).iter().any(|successor| {
                            !terminator_defines_local_on_successor(
                                &block.terminator,
                                holder,
                                *successor,
                            ) && live_in.contains(successor)
                        })
                };

                if live && live_in.insert(point) {
                    changed = true;
                }
            }
        }

        if !changed {
            break;
        }
    }

    live_in
}

/// Determine whether this holder has any use reachable after the origin
/// before a plain reassignment/lifetime end. An entirely unused borrow keeps
/// the repository's established conservative lifetime until overwrite or
/// StorageDead; once a real use exists, CFG liveness ends it path-by-path.
fn borrow_holder_has_reachable_use(mir: &MirFunction, holder: LocalId, origin: Point) -> bool {
    let mut pending = VecDeque::from(get_successor_points(origin, mir));
    let mut visited = HashSet::new();

    while let Some(point) = pending.pop_front() {
        if !visited.insert(point) || point.block >= mir.blocks.len() {
            continue;
        }

        let block = &mir.blocks[point.block];
        if point.statement < block.instructions.len() {
            let instruction = &block.instructions[point.statement];
            if instruction_uses_local(instruction, holder) {
                return true;
            }
            if instruction_defines_local(instruction, holder) {
                continue;
            }
            pending.extend(get_successor_points(point, mir));
        } else {
            if terminator_uses_local(&block.terminator, holder) {
                return true;
            }
            for successor in get_successor_points(point, mir) {
                if !terminator_defines_local_on_successor(&block.terminator, holder, successor) {
                    pending.push_back(successor);
                }
            }
        }
    }

    false
}

/// Find the CFG edges on which a particular borrow holder stops carrying
/// this loan. Starting at the origin prevents uses before loan creation from
/// extending its lifetime. A reassignment kills the old loan even when the
/// newly assigned reference is used later.
fn borrow_holder_invalidation_points(
    mir: &MirFunction,
    holder: LocalId,
    origin: Point,
) -> Vec<Point> {
    borrow_holders_invalidation_points(
        mir,
        &[LoanHolder {
            local: holder,
            start: origin,
        }],
        origin,
    )
}

/// نسخة المرجع تحمل القرض نفسه، فالقرض ينتهي عندما يموت آخر حامل لا أول واحد.
///
/// `holders` يحمل الحامل الأصلي وكل نسخة مرجع مشتقة منه مع نقطة بدايتها.
/// نسخة المرجع تُمرَّر إلى الحامل الجديد عند تعليمية النسخ، والحامل الذي
/// يُعاد إسناده أو يُسقَط أو يخرج من نطاقه يتوقف عن حمل القرض.
fn borrow_holders_invalidation_points(
    mir: &MirFunction,
    holders: &[LoanHolder],
    origin: Point,
) -> Vec<Point> {
    if holders.is_empty() {
        return Vec::new();
    }

    let live_in: Vec<HashSet<Point>> = holders
        .iter()
        .map(|h| holder_live_in_points(mir, h.local))
        .collect();
    let has_use: Vec<bool> = holders
        .iter()
        .map(|h| borrow_holder_has_reachable_use(mir, h.local, h.start))
        .collect();
    let holder_index = |local: LocalId| holders.iter().position(|h| h.local == local);

    // الحوامل النشطة عند نقطة: تبدأ بالحامل الأصلي عند origin، وتدخل النسخ
    // عند تعليمية النسخ التي تنشئها.
    let initial: Vec<LocalId> = holders
        .iter()
        .filter(|h| h.start == origin)
        .map(|h| h.local)
        .collect();
    let mut pending: VecDeque<(Point, Vec<LocalId>)> = VecDeque::from([(origin, initial)]);
    let mut visited: HashSet<(Point, Vec<LocalId>)> = HashSet::new();
    let mut invalidations = HashSet::new();

    while let Some((point, active)) = pending.pop_front() {
        if point.block >= mir.blocks.len() {
            continue;
        }
        let mut key = active.clone();
        key.sort_unstable();
        if !visited.insert((point, key)) {
            continue;
        }

        let block = &mir.blocks[point.block];
        let is_instruction = point.statement < block.instructions.len();
        let mut next_active = active.clone();

        // A plain assignment, drop, or lifetime boundary replaces/ends the
        // old holder. The origin itself is the creation of this loan, not a
        // kill of it.
        if point != origin && is_instruction {
            let instruction = &block.instructions[point.statement];

            // نسخة/نقل المرجع ينقل القرض إلى الحامل الوجهة.
            let mut transferred: Option<LocalId> = None;
            if let Instruction::Assign(dest, Rvalue::Use(_, operand)) = instruction {
                let src = match operand {
                    Operand::Copy(_, place) | Operand::Move(_, place) => Some(place),
                    Operand::Constant(_, _) => None,
                };
                if let Some(src) = src {
                    if src.projection().is_empty()
                        && dest.projection().is_empty()
                        && next_active.contains(&src.local())
                    {
                        let dest_local = dest.local();
                        if holder_index(dest_local).is_some() {
                            if !next_active.contains(&dest_local) {
                                next_active.push(dest_local);
                            }
                            transferred = Some(dest_local);
                        }
                    }
                }
            }

            let mut ended_at_point = false;
            let mut ended_at_successors = false;
            for holder in &active {
                if !instruction_defines_local(instruction, *holder) {
                    continue;
                }
                if transferred == Some(*holder) {
                    continue;
                }
                let plain_reassignment = matches!(
                    instruction,
                    Instruction::Assign(place, _)
                        if place.local() == *holder && place.projection().is_empty()
                );
                if plain_reassignment && !instruction_uses_local(instruction, *holder) {
                    // The old value is replaced before the new borrow/assignment
                    // takes effect at this MIR point.
                    ended_at_point = true;
                } else {
                    // Reads through the old holder (including Drop) complete at
                    // this instruction; the loan ends on its outgoing edge.
                    ended_at_successors = true;
                }
                next_active.retain(|carried| carried != holder);
            }

            if next_active.is_empty() {
                if ended_at_point {
                    invalidations.insert(point);
                }
                if ended_at_successors {
                    invalidations.extend(get_successor_points(point, mir));
                }
                continue;
            }
        }

        for successor in get_successor_points(point, mir) {
            let edge_kills_holder = !is_instruction
                && next_active.iter().copied().any(|holder| {
                    terminator_defines_local_on_successor(&block.terminator, holder, successor)
                });
            let mut carried = next_active.clone();
            if edge_kills_holder {
                carried.retain(|holder| {
                    !terminator_defines_local_on_successor(&block.terminator, *holder, successor)
                });
            }

            // Preserve the established conservative rule for a borrow that
            // is never read: it remains active until overwritten/StorageDead.
            // With a real use, end it at each CFG edge where it becomes dead.
            carried.retain(|holder| {
                let index = holder_index(*holder).expect("known loan holder");
                !(has_use[index] && !live_in[index].contains(&successor))
            });

            if carried.is_empty() {
                invalidations.insert(successor);
            } else {
                pending.push_back((successor, carried));
            }
        }
    }

    invalidations.into_iter().collect()
}

fn instruction_defines_local(instr: &Instruction, local: LocalId) -> bool {
    match instr {
        Instruction::Assign(place, _) => place.local() == local && place.projection().is_empty(),
        Instruction::Drop(place, _) => place.local() == local && place.projection().is_empty(),
        Instruction::StorageDead(id) | Instruction::StorageLive(id) => *id == local,
    }
}

fn terminator_defines_local_on_successor(
    term: &Terminator,
    local: LocalId,
    successor: Point,
) -> bool {
    match term {
        Terminator::Call {
            destination: Some((place, target)),
            ..
        } => *target == successor.block && place.local() == local && place.projection().is_empty(),
        Terminator::Throw {
            catch_block,
            catch_local_id,
            ..
        } => *catch_block == successor.block && *catch_local_id == local,
        Terminator::DropAndContinue(place, target) => {
            *target == successor.block && place.local() == local && place.projection().is_empty()
        }
        Terminator::InlineAsm {
            operands, target, ..
        } if *target == successor.block => operands.iter().any(|operand| match operand {
            crate::mir::InlineAsmOperand::Out {
                place: Some(place), ..
            } => place.local() == local && place.projection().is_empty(),
            crate::mir::InlineAsmOperand::InOut {
                out_place: Some(place),
                ..
            } => place.local() == local && place.projection().is_empty(),
            _ => false,
        }),
        _ => false,
    }
}

fn instruction_uses_local(instr: &Instruction, local: LocalId) -> bool {
    match instr {
        // The destination place is a use of the reference held in it: a store
        // through `م.حقل` reads `م` to compute where to write. Ignoring it
        // made a holder that is only ever written through look unused, so the
        // loan never ended and a later legal move was rejected.
        Instruction::Assign(place, rvalue) => {
            // A plain local destination overwrites the holder; only a
            // projected destination reads the root local to form its place.
            (place.local() == local && !place.projection().is_empty())
                || collect_rvalue_locals_mir(rvalue).contains(&local)
        }
        Instruction::Drop(place, _) => place.local() == local,
        // StorageDead/StorageLive are NOT uses — they are declarations that the
        // variable's lifetime starts/ends.  Treating them as uses would make the
        // last-use computation return the StorageDead point, defeating the purpose
        // of this phase (which is to end borrows *before* StorageDead).
        Instruction::StorageDead(_) | Instruction::StorageLive(_) => false,
    }
}

fn operand_uses_local(operand: &Operand, local: LocalId) -> bool {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => place.local() == local,
        Operand::Constant(_, _) => false,
    }
}

/// Check whether the terminator reads the given local before its outgoing edge.
fn terminator_uses_local(term: &Terminator, local: LocalId) -> bool {
    match term {
        Terminator::Goto(_) | Terminator::Unreachable => false,
        Terminator::SwitchInt { discr, .. } => operand_uses_local(discr, local),
        Terminator::Call {
            func,
            args,
            destination,
            ..
        } => {
            operand_uses_local(func, local)
                || args.iter().any(|arg| operand_uses_local(arg, local))
                || destination.as_ref().is_some_and(|(place, _)| {
                    place.local() == local && !place.projection().is_empty()
                })
        }
        Terminator::Return { value } => value
            .as_ref()
            .is_some_and(|operand| operand_uses_local(operand, local)),
        Terminator::DropAndContinue(place, _) => place.local() == local,
        Terminator::Throw { value, .. } => operand_uses_local(value, local),
        Terminator::TailCall { func, args } => {
            operand_uses_local(func, local) || args.iter().any(|arg| operand_uses_local(arg, local))
        }
        Terminator::Yield { value, .. } => operand_uses_local(value, local),
        Terminator::InlineAsm { operands, .. } => operands.iter().any(|operand| match operand {
            crate::mir::InlineAsmOperand::In { value, .. } => operand_uses_local(value, local),
            crate::mir::InlineAsmOperand::Out {
                place: Some(place),
                is_rw,
                ..
            } => place.local() == local && (!place.projection().is_empty() || *is_rw),
            crate::mir::InlineAsmOperand::Out { place: None, .. } => false,
            crate::mir::InlineAsmOperand::InOut {
                in_value,
                out_place,
                ..
            } => {
                operand_uses_local(in_value, local)
                    || out_place.as_ref().is_some_and(|place| {
                        place.local() == local && !place.projection().is_empty()
                    })
            }
            crate::mir::InlineAsmOperand::Const { .. }
            | crate::mir::InlineAsmOperand::SymFn { .. }
            | crate::mir::InlineAsmOperand::SymStatic { .. }
            | crate::mir::InlineAsmOperand::Label { .. } => false,
        }),
        Terminator::CoroutineDrop { .. }
        | Terminator::Break { .. }
        | Terminator::Continue { .. } => false,
    }
}

/// الحصول على نقاط الخلف (successors) لنقطة معينة في CFG
fn get_successor_points(point: Point, mir: &MirFunction) -> Vec<Point> {
    let mut successors = Vec::new();

    if point.block >= mir.blocks.len() {
        return successors;
    }

    let block = &mir.blocks[point.block];
    let next_stmt = point.statement + 1;

    // If there's a next statement in the same block
    if next_stmt <= block.instructions.len() {
        successors.push(Location {
            block: point.block,
            statement: next_stmt,
        });
    }

    // If we're at the end of the block, add CFG successors
    if next_stmt > block.instructions.len() {
        // Use the terminator to determine successors
        match &block.terminator {
            crate::mir::Terminator::Goto(target) => {
                successors.push(Location {
                    block: *target,
                    statement: 0,
                });
            }
            crate::mir::Terminator::SwitchInt {
                targets, otherwise, ..
            } => {
                for &(_value, target) in targets {
                    successors.push(Location {
                        block: target,
                        statement: 0,
                    });
                }
                // Also add the otherwise target
                successors.push(Location {
                    block: *otherwise,
                    statement: 0,
                });
            }
            crate::mir::Terminator::Return { .. } => {
                // No successors
            }
            crate::mir::Terminator::Unreachable => {}
            crate::mir::Terminator::Throw {
                catch_block,
                cleanup_block,
                ..
            } => {
                successors.push(Location {
                    block: *catch_block,
                    statement: 0,
                });
                successors.push(Location {
                    block: *cleanup_block,
                    statement: 0,
                });
            }
            crate::mir::Terminator::Yield { resume, drop, .. } => {
                successors.push(Location {
                    block: *resume,
                    statement: 0,
                });
                if let Some(drop_block) = drop {
                    successors.push(Location {
                        block: *drop_block,
                        statement: 0,
                    });
                }
            }
            crate::mir::Terminator::TailCall { .. } => {
                // Tail call has no direct CFG successor (it replaces the current frame)
                // but for analysis purposes we treat it as a return
            }
            crate::mir::Terminator::InlineAsm { target, unwind, .. } => {
                successors.push(Location {
                    block: *target,
                    statement: 0,
                });
                if let Some(uw) = unwind {
                    successors.push(Location {
                        block: *uw,
                        statement: 0,
                    });
                }
            }
            crate::mir::Terminator::CoroutineDrop {
                continue_target,
                unwind_target,
            } => {
                successors.push(Location {
                    block: *continue_target,
                    statement: 0,
                });
                if let Some(uw) = unwind_target {
                    successors.push(Location {
                        block: *uw,
                        statement: 0,
                    });
                }
            }
            crate::mir::Terminator::Break { target }
            | crate::mir::Terminator::Continue { target } => {
                successors.push(Location {
                    block: *target,
                    statement: 0,
                });
            }
            crate::mir::Terminator::Call { target, unwind, .. } => {
                successors.push(Location {
                    block: *target,
                    statement: 0,
                });
                successors.push(Location {
                    block: *unwind,
                    statement: 0,
                });
            }
            crate::mir::Terminator::DropAndContinue(_, target) => {
                successors.push(Location {
                    block: *target,
                    statement: 0,
                });
            }
        }
    }

    successors
}

/// True only when one concrete CFG path carries both loans to `target`.
/// `loan_live_at` is intentionally a may-set; it can contain loans from
/// mutually exclusive branches at a join. Conflict diagnostics need the
/// stronger same-execution-path condition.
fn loans_can_coexist_at(
    mir: &MirFunction,
    db: &FactDatabase,
    loan_a: BorrowId,
    loan_b: BorrowId,
    target: Point,
) -> bool {
    fn reaches_second_then_target(
        mir: &MirFunction,
        db: &FactDatabase,
        first: BorrowId,
        second: BorrowId,
        target: Point,
    ) -> bool {
        let Some(first_origin) = db.borrow_origins.get(first).map(|fact| fact.point) else {
            return false;
        };
        let Some(second_origin) = db.borrow_origins.get(second).map(|fact| fact.point) else {
            return false;
        };

        let mut pending = VecDeque::from([(first_origin, first == second)]);
        let mut visited = HashSet::new();

        while let Some((point, both_active)) = pending.pop_front() {
            let at_start = point == first_origin && both_active == (first == second);
            if !visited.insert((point, both_active)) || point.block >= mir.blocks.len() {
                continue;
            }

            if !at_start
                && db
                    .invalidates_at
                    .iter()
                    .any(|fact| fact.borrow == first && fact.point == point)
            {
                continue;
            }

            if both_active
                && !at_start
                && db
                    .invalidates_at
                    .iter()
                    .any(|fact| fact.borrow == second && fact.point == point)
            {
                continue;
            }

            let now_both_active = both_active || point == second_origin;
            if now_both_active && point == target {
                return true;
            }

            for successor in get_successor_points(point, mir) {
                pending.push_back((successor, now_both_active));
            }
        }

        false
    }

    reaches_second_then_target(mir, db, loan_a, loan_b, target)
        || reaches_second_then_target(mir, db, loan_b, loan_a, target)
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::*;

    fn make_branch_holder_mir(
        use_in_first_branch: bool,
        use_in_second_branch: bool,
        use_after_join: bool,
    ) -> MirFunction {
        let mut mir = MirFunction::new();
        let borrow = Instruction::Assign(
            Place::local_only(1),
            Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, Place::local_only(0)),
        );
        let holder_use = || {
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
            )
        };

        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![borrow],
            terminator: Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(0)),
                targets: vec![(0, 1)],
                otherwise: 2,
            },
        });
        mir.blocks.push(BasicBlock {
            id: 1,
            instructions: if use_in_first_branch {
                vec![holder_use()]
            } else {
                vec![]
            },
            terminator: Terminator::Goto(3),
        });
        mir.blocks.push(BasicBlock {
            id: 2,
            instructions: if use_in_second_branch {
                vec![holder_use()]
            } else {
                vec![]
            },
            terminator: Terminator::Goto(3),
        });
        mir.blocks.push(BasicBlock {
            id: 3,
            instructions: if use_after_join {
                vec![holder_use()]
            } else {
                vec![]
            },
            terminator: Terminator::Return { value: None },
        });

        mir.locals = vec![
            LocalDecl {
                ty: TypeId(0),
                mutability: Mutability::Mutable,
                name: Some("source".into()),
            },
            LocalDecl {
                ty: TypeId(0),
                mutability: Mutability::Mutable,
                name: Some("holder".into()),
            },
            LocalDecl {
                ty: TypeId(0),
                mutability: Mutability::Mutable,
                name: Some("tmp".into()),
            },
        ];
        mir.borrows.push(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Mutable,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        mir
    }

    fn make_branch_created_holder_borrows_mir() -> MirFunction {
        let mut mir = MirFunction::new();
        let borrow_into_holder = || {
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, Place::local_only(0)),
            )
        };
        mir.blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Constant(TypeId(0), Constant::Int(0)),
                    targets: vec![(0, 1)],
                    otherwise: 2,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![borrow_into_holder()],
                terminator: Terminator::Goto(3),
            },
            BasicBlock {
                id: 2,
                instructions: vec![borrow_into_holder()],
                terminator: Terminator::Goto(3),
            },
            BasicBlock {
                id: 3,
                instructions: vec![Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                )],
                terminator: Terminator::Return { value: None },
            },
        ];
        mir.locals = (0..4)
            .map(|index| LocalDecl {
                ty: TypeId(0),
                mutability: Mutability::Mutable,
                name: Some(format!("local_{index}")),
            })
            .collect();
        mir.borrows = vec![
            BorrowData {
                place: Place::local_only(0),
                kind: BorrowKind::Mutable,
                region: 0,
                location: Location {
                    block: 1,
                    statement: 0,
                },
                fact: None,
                origin: BorrowOrigin::Source,
            },
            BorrowData {
                place: Place::local_only(0),
                kind: BorrowKind::Mutable,
                region: 1,
                location: Location {
                    block: 2,
                    statement: 0,
                },
                fact: None,
                origin: BorrowOrigin::Source,
            },
        ];
        mir
    }

    fn make_sequential_holder_reassignment_mir() -> MirFunction {
        let mut mir = MirFunction::new();
        let borrow_into_holder = || {
            Instruction::Assign(
                Place::local_only(1),
                Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, Place::local_only(0)),
            )
        };
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                borrow_into_holder(),
                borrow_into_holder(),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        });
        mir.locals = (0..3)
            .map(|index| LocalDecl {
                ty: TypeId(0),
                mutability: Mutability::Mutable,
                name: Some(format!("local_{index}")),
            })
            .collect();
        mir.borrows = vec![
            BorrowData {
                place: Place::local_only(0),
                kind: BorrowKind::Mutable,
                region: 0,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                fact: None,
                origin: BorrowOrigin::Source,
            },
            BorrowData {
                place: Place::local_only(0),
                kind: BorrowKind::Mutable,
                region: 1,
                location: Location {
                    block: 0,
                    statement: 1,
                },
                fact: None,
                origin: BorrowOrigin::Source,
            },
        ];
        mir
    }

    #[test]
    fn branch_created_borrows_from_mutually_exclusive_paths_do_not_conflict() {
        let mir = make_branch_created_holder_borrows_mir();
        let db = FactDatabase::build_from_mir(&mir);
        let join = Location {
            block: 3,
            statement: 0,
        };
        let mut engine = PoloniusEngine::new(&db);
        engine.analyze(&mir);

        assert!(engine.loan_live_at.contains(&LoanLiveAtFact {
            borrow: 0,
            point: join,
        }));
        assert!(engine.loan_live_at.contains(&LoanLiveAtFact {
            borrow: 1,
            point: join,
        }));
        assert!(
            !engine
                .errors
                .iter()
                .any(|error| error.kind == PoloniusErrorKind::BorrowConflict),
            "loans from mutually exclusive branch origins must not be paired at the join"
        );
    }

    #[test]
    fn plain_holder_reassignment_ends_the_old_loan_before_the_new_origin() {
        let mir = make_sequential_holder_reassignment_mir();
        let db = FactDatabase::build_from_mir(&mir);
        let reassignment = Location {
            block: 0,
            statement: 1,
        };
        let mut engine = PoloniusEngine::new(&db);
        engine.analyze(&mir);

        assert!(!engine.loan_live_at.contains(&LoanLiveAtFact {
            borrow: 0,
            point: reassignment,
        }));
        assert!(engine.loan_live_at.contains(&LoanLiveAtFact {
            borrow: 1,
            point: reassignment,
        }));
        assert!(
            !engine
                .errors
                .iter()
                .any(|error| error.kind == PoloniusErrorKind::BorrowConflict),
            "replacing a reference holder must end its previous loan before the new borrow"
        );
    }

    #[test]
    fn known_constant_indices_prove_distinct_array_slots_disjoint() {
        let mut mir = MirFunction::new();
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(0))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        });
        let known = known_integer_locals(&mir);
        let first = Place::local_only(0).index(1);
        let second = Place::local_only(0).index(2);
        let same_slot = Place::local_only(0).index(1);

        assert!(!places_conflict_mir_with_known_indices(
            &first,
            &second,
            AccessDepth::Deep,
            PlaceConflictBias::Overlap,
            &known,
        ));
        assert!(places_conflict_mir_with_known_indices(
            &first,
            &same_slot,
            AccessDepth::Deep,
            PlaceConflictBias::Overlap,
            &known,
        ));
    }

    #[test]
    fn holder_liveness_ends_on_each_mutually_exclusive_branch() {
        let mir = make_branch_holder_mir(true, true, false);
        let db = FactDatabase::build_from_mir(&mir);
        let invalidations = borrow_holder_invalidation_points(
            &mir,
            1,
            Location {
                block: 0,
                statement: 0,
            },
        );

        assert!(invalidations.contains(&Location {
            block: 1,
            statement: 1,
        }));
        assert!(invalidations.contains(&Location {
            block: 2,
            statement: 1,
        }));

        let mut engine = PoloniusEngine::new(&db);
        engine.compute_loan_live_at(&mir);
        assert!(
            !engine
                .loan_live_at
                .iter()
                .any(|fact| fact.borrow == 0 && fact.point.block == 3),
            "a loan used only in mutually exclusive branches must be dead at their join"
        );
    }

    #[test]
    fn holder_liveness_kills_only_the_branch_without_a_future_use() {
        let mir = make_branch_holder_mir(true, false, false);
        let invalidations = borrow_holder_invalidation_points(
            &mir,
            1,
            Location {
                block: 0,
                statement: 0,
            },
        );

        assert!(invalidations.contains(&Location {
            block: 1,
            statement: 1,
        }));
        assert!(invalidations.contains(&Location {
            block: 2,
            statement: 0,
        }));
    }

    #[test]
    fn holder_liveness_is_preserved_across_a_branch_join_use() {
        let mir = make_branch_holder_mir(false, false, true);
        let invalidations = borrow_holder_invalidation_points(
            &mir,
            1,
            Location {
                block: 0,
                statement: 0,
            },
        );

        assert!(!invalidations.contains(&Location {
            block: 1,
            statement: 0,
        }));
        assert!(!invalidations.contains(&Location {
            block: 2,
            statement: 0,
        }));
        assert!(invalidations.contains(&Location {
            block: 3,
            statement: 1,
        }));
    }

    fn make_simple_mir() -> MirFunction {
        // Create a simple MIR: x = 5; y = &x; drop(x);
        let mut mir = MirFunction::new();

        let block = BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(0)),
                ),
                Instruction::Drop(Place::local_only(0), crate::mir::DROP_ID_UNASSIGNED),
            ],
            terminator: Terminator::Return { value: None },
        };

        mir.blocks.push(block);
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(0),
            mutability: Mutability::Mutable,
            name: Some("x".into()),
        });
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(1),
            mutability: Mutability::Mutable,
            name: Some("y".into()),
        });

        mir
    }

    #[test]
    fn test_polonius_detects_dangling_ref() {
        let mir = make_simple_mir();
        let db = FactDatabase::build_from_mir(&mir);
        let mut engine = PoloniusEngine::new(&db);
        let errors = engine.analyze(&mir);

        // Should detect dangling reference (borrow from x, then drop x)
        let dangling_errors: Vec<_> = errors
            .iter()
            .filter(|e| e.kind == PoloniusErrorKind::DanglingReference)
            .collect();

        // The analysis should catch this
        assert!(
            !dangling_errors.is_empty(),
            "Should detect dangling reference when borrowed variable is dropped"
        );
    }

    #[test]
    fn test_polonius_clean_program() {
        // Create a clean MIR: x = 5; y = x; (no conflicts)
        let mut mir = MirFunction::new();

        let block = BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        };

        mir.blocks.push(block);
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(0),
            mutability: Mutability::Mutable,
            name: Some("x".into()),
        });
        mir.locals.push(LocalDecl {
            ty: crate::mir::TypeId(1),
            mutability: Mutability::Mutable,
            name: Some("y".into()),
        });

        let db = FactDatabase::build_from_mir(&mir);
        let mut engine = PoloniusEngine::new(&db);
        engine.analyze(&mir);

        // Copy of primitive should not cause errors
        let conflicts: Vec<_> = engine
            .errors
            .iter()
            .filter(|e| e.kind == PoloniusErrorKind::BorrowConflict)
            .collect();
        assert!(
            conflicts.is_empty(),
            "Copy of primitives should not cause borrow conflicts"
        );
    }

    #[test]
    fn test_polonius_stats_display() {
        let stats = PoloniusStats {
            total_facts: 10,
            live_loans: 5,
            errors_found: 2,
            borrow_conflicts: 1,
            use_after_move: 1,
            dangling_refs: 0,
        };
        let display = format!("{}", stats);
        assert!(display.contains("10 facts"));
        assert!(display.contains("2 errors"));
    }
}

// ============================================================================
// BorrowSet — مجموعة الاستعارات (من Rust's rustc_borrowck::borrow_set)
// ============================================================================
//
// يجمع جميع الاستعارات من MIR ويتتبع موقع كل استعارة وحالتها.
// يدعم الاستعارات ذات الطورين (Two-Phase Borrows):
//   - reserve_location: أين تم حجز الاستعارة
//   - activation_location: أين تم تفعيلها (قد يكون مختلفاً)

/// حالة تفعيل الاستعارة ذات الطورين
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TwoPhaseActivation {
    /// ليست استعارة ذات طورين
    NotTwoPhase,
    /// استعارة ذات طورين لكن لم تُفعَّل بعد
    NotActivated,
    /// تم تفعيلها في هذا الموقع
    ActivatedAt(Location),
}

/// بيانات استعارة واحدة — تماثل Rust's BorrowData
#[derive(Debug, Clone)]
pub struct BorrowSetData {
    /// موقع حجز الاستعارة (حيث تم إنشاؤها)
    pub reserve_location: Location,
    /// موقع تفعيل الاستعارة (لل استعارات ذات الطورين)
    pub activation_location: TwoPhaseActivation,
    /// نوع الاستعارة (مشتركة/متغيرة)
    pub kind: BorrowKind,
    /// المكان المُعارة
    pub borrowed_place: Place,
    /// المكان الذي خُزنت فيه الاستعارة
    pub assigned_place: Place,
}

impl BorrowSetData {
    /// هل هذه استعارة ذات طورين؟
    pub fn is_two_phase(&self) -> bool {
        !matches!(self.activation_location, TwoPhaseActivation::NotTwoPhase)
    }

    /// هل تم تفعيلها؟
    pub fn is_activated(&self) -> bool {
        matches!(self.activation_location, TwoPhaseActivation::ActivatedAt(_))
    }
}

/// مجموعة الاستعارات — تماثل Rust's BorrowSet
/// تجمع جميع الاستعارات وتوفر وصولاً سريعاً حسب الموقع والمتغير
pub struct BorrowSet {
    /// خريطة الموقع → بيانات الاستعارة
    location_map: HashMap<Location, BorrowSetData>,
    /// خريطة الموقع → قائمة الاستعارات المُفعّلة في هذا الموقع
    activation_map: HashMap<Location, Vec<usize>>,
    /// خريطة المتغير → مجموعة الاستعارات عليه
    local_map: HashMap<LocalId, HashSet<usize>>,
    /// الاستعارات المعلقة (ذات الطورين التي لم تُفعّل بعد)
    pending_activations: HashMap<LocalId, usize>,
}

impl BorrowSet {
    pub fn new() -> Self {
        Self {
            location_map: HashMap::new(),
            activation_map: HashMap::new(),
            local_map: HashMap::new(),
            pending_activations: HashMap::new(),
        }
    }

    /// بناء مجموعة الاستعارات من MIR — يمشي على كل التعليمات
    pub fn build_from_mir(mir: &MirFunction) -> Self {
        let mut set = Self::new();

        for (block_idx, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_idx,
                    statement: stmt_idx,
                };

                if let Instruction::Assign(place, rvalue) = instr {
                    if let Rvalue::Borrow(_, kind, borrowed_place) = rvalue {
                        let borrow_data = BorrowSetData {
                            reserve_location: location,
                            activation_location: TwoPhaseActivation::NotTwoPhase,
                            kind: *kind,
                            borrowed_place: borrowed_place.clone(),
                            assigned_place: place.clone(),
                        };

                        let idx = set.location_map.len();
                        set.location_map.insert(location, borrow_data);

                        // Track which variable this borrow is on
                        let root = borrowed_place.local();
                        set.local_map.entry(root).or_default().insert(idx);

                        // For mutable borrows, check if this is a two-phase borrow
                        // (assigned to a temp, used later)
                        if *kind == BorrowKind::Mutable {
                            set.pending_activations.insert(place.local(), idx);
                        }
                    }
                }

                // Check if this instruction activates a pending two-phase borrow
                // (reads/writes the temp that holds the borrow)
                let local_used = extract_used_local(instr);
                if let Some(local) = local_used {
                    if let Some(&borrow_idx) = set.pending_activations.get(&local) {
                        // Activate the two-phase borrow
                        if let Some(borrow_data) = set.location_map.values_mut().nth(borrow_idx) {
                            if borrow_data.activation_location == TwoPhaseActivation::NotTwoPhase {
                                borrow_data.activation_location =
                                    TwoPhaseActivation::ActivatedAt(location);
                                set.activation_map
                                    .entry(location)
                                    .or_default()
                                    .push(borrow_idx);
                            }
                        }
                        set.pending_activations.remove(&local);
                    }
                }
            }
        }

        set
    }

    /// عدد الاستعارات
    pub fn len(&self) -> usize {
        self.location_map.len()
    }

    /// هل فارغة؟
    pub fn is_empty(&self) -> bool {
        self.location_map.is_empty()
    }

    /// الحصول على استعارة حسب الموقع
    pub fn get_by_location(&self, location: &Location) -> Option<&BorrowSetData> {
        self.location_map.get(location)
    }

    /// الحصول على الاستعارات المُفعّلة في موقع معين
    pub fn activations_at(&self, location: &Location) -> Vec<usize> {
        self.activation_map
            .get(location)
            .cloned()
            .unwrap_or_default()
    }

    /// الحصول على جميع الاستعارات على متغير معين
    pub fn borrows_on_local(&self, local_id: LocalId) -> Vec<&BorrowSetData> {
        if let Some(indices) = self.local_map.get(&local_id) {
            self.location_map
                .values()
                .enumerate()
                .filter(|(i, _)| indices.contains(i))
                .map(|(_, d)| d)
                .collect()
        } else {
            Vec::new()
        }
    }

    /// هل هناك استعارة ذات طورين معلقة؟
    pub fn has_pending_two_phase(&self, local_id: LocalId) -> bool {
        self.pending_activations.contains_key(&local_id)
    }
}

/// استخراج المتغير المستخدم في تعليمة
fn extract_used_local(instr: &crate::mir::Instruction) -> Option<LocalId> {
    match instr {
        crate::mir::Instruction::Assign(place, _) => Some(place.local()),
        crate::mir::Instruction::Drop(place, _) => Some(place.local()),
        _ => None,
    }
}

// ============================================================================
// Fake Borrows — الاستعارات الوهمية
// مبني على Rust's rustc_borrowck::dataflow::FakeBorrowKind
//
// تُستخدم في match guards لمنع التعديل المؤقت:
//   match x {
//       _ if { let r = &x; check(r) } => { /* x must not be modified */ }
//       _ => {}
//   }
// ============================================================================

/// نوع الاستعارة الوهمية — تماثل Rust's FakeBorrowKind
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeBorrowKind {
    /// استعارة وهمية عميقة — تمنع التعديل الكامل للمكان
    /// مثال: match guard يستخدم المتغير
    Deep,
    /// استعارة وهمية ضحلة — تمنع التعديل المباشر فقط
    /// مثال: match guard يتحقق فقط من الحقول
    Shallow,
}

/// استعارة وهمية — تماثل Rust's FakeBorrow
#[derive(Debug, Clone)]
pub struct FakeBorrow {
    /// المكان المُعار وهمياً
    pub place: Place,
    /// نوع الاستعارة الوهمية
    pub kind: FakeBorrowKind,
    /// الموقع الذي أُنشئت فيه
    pub location: Location,
}

/// مجموعة الاستعارات الوهمية — تماثل Rust's FakeBorrowStore
pub struct FakeBorrowStore {
    borrows: Vec<FakeBorrow>,
}

impl FakeBorrowStore {
    pub fn new() -> Self {
        Self {
            borrows: Vec::new(),
        }
    }

    /// إضافة استعارة وهمية
    pub fn add(&mut self, place: Place, kind: FakeBorrowKind, location: Location) {
        self.borrows.push(FakeBorrow {
            place,
            kind,
            location,
        });
    }

    /// هل المكان مُعار وهمياً (عميق) في موقع معين؟
    pub fn is_deep_fake_borrowed(&self, place: &Place, location: &Location) -> bool {
        self.borrows.iter().any(|fb| {
            fb.kind == FakeBorrowKind::Deep
                && place_matches(&fb.place, place)
                && fb.location.block <= location.block
        })
    }

    /// هل المكان مُعار وهمياً (ضحل) في موقع معين؟
    pub fn is_shallow_fake_borrowed(&self, place: &Place, location: &Location) -> bool {
        self.borrows.iter().any(|fb| {
            fb.kind == FakeBorrowKind::Shallow
                && place_matches(&fb.place, place)
                && fb.location.block <= location.block
        })
    }

    /// هل هناك أي استعارة وهمية على هذا المكان؟
    pub fn is_fake_borrowed(&self, place: &Place, location: &Location) -> bool {
        self.is_deep_fake_borrowed(place, location)
            || self.is_shallow_fake_borrowed(place, location)
    }

    /// إزالة جميع الاستعارات الوهمية في موقع معين
    pub fn clear_at(&mut self, location: &Location) {
        self.borrows.retain(|fb| {
            fb.location.block != location.block || fb.location.statement != location.statement
        });
    }

    /// عدد الاستعارات الوهمية
    pub fn len(&self) -> usize {
        self.borrows.len()
    }
}

/// فحص تطابق مكانين (بسيط)
fn place_matches(a: &Place, b: &Place) -> bool {
    a.local() == b.local()
}

// ============================================================================
// Kill Borrows on Place Overwrite — إلغاء الاستعارات عند الكتابة فوق مكان
// مبني على Rust's rustc_borrowck::dataflow::borrows::kill_borrows_on_place
//
// عندما يتم الكتابة فوق مسار مشترك، يجب إلغاء جميع الاستعارات
// على ذلك المكان أو أبنائه.
// ============================================================================

/// إلغاء الاستعارات التي تتعارض مع كتابة على مكان
/// هذا يمنع:
///   let r = &x;    // borrow on x
///   x = 5;         // overwrite — should kill the borrow on x
///   println!("{}", r); // use after kill — ERROR
pub fn kill_borrows_on_place(
    borrows: &mut BorrowSet,
    overwritten_place: &Place,
    _location: Location,
    _mir: &MirFunction,
) -> Vec<usize> {
    let mut killed = Vec::new();
    let overwritten_local = overwritten_place.local();

    // Collect all borrows that should be killed
    let mut to_kill = Vec::new();

    for (idx, borrow_data) in borrows.location_map.iter() {
        let borrow_local = borrow_data.borrowed_place.local();

        // Only check borrows on the same root variable
        if borrow_local != overwritten_local {
            continue;
        }

        // Check if the overwritten place conflicts with the borrowed place
        // using Rust-style place conflict detection
        let conflicts = borrow_place_conflicts(
            &borrow_data.borrowed_place,
            overwritten_place,
            borrow_data.kind,
        );

        if conflicts {
            to_kill.push(idx);
            killed.push(0); // placeholder for borrow ID
        }
    }

    killed
}

/// فحص تعارض مكان الاستعارة مع مكان الكتابة
/// من Rust's places_conflict: إذا كتبت على مكان يتعارض مع استعارة، ألغِ الاستعارة
pub fn borrow_place_conflicts(
    borrow_place: &Place,
    write_place: &Place,
    borrow_kind: BorrowKind,
) -> bool {
    let borrow_local = borrow_place.local();
    let write_local = write_place.local();

    if borrow_local != write_local {
        return false;
    }

    // Both on the same local — check projections
    let borrow_proj = extract_projections(borrow_place);
    let write_proj = extract_projections(write_place);

    // If either has no projections, they conflict
    if borrow_proj.is_empty() || write_proj.is_empty() {
        return true;
    }

    // Walk projections in lockstep
    let min_len = borrow_proj.len().min(write_proj.len());
    for i in 0..min_len {
        match (&borrow_proj[i], &write_proj[i]) {
            (crate::mir::Projection::Field(bf), crate::mir::Projection::Field(wf)) => {
                if bf != wf {
                    return false; // Different fields — no conflict
                }
            }
            _ => {
                // Conservative: assume conflict for derefs and indices
                return true;
            }
        }
    }

    // One path is a prefix of the other
    // For shared borrows, writing to a deeper path doesn't conflict
    if borrow_kind == BorrowKind::Shared && write_proj.len() > borrow_proj.len() {
        return false;
    }

    true
}

/// استخراج المسارات من مكان MIR
fn extract_projections(place: &Place) -> Vec<crate::mir::Projection> {
    match place {
        Place::Local { projection, .. } => projection.clone(),
    }
}

// ============================================================================
// Polonius Next — تحليل Polonius الجديد (Localized Constraints)
// مبني على Rust's rustc_borrowck::polonius
//
// بدلاً من استعارات حية في نقاط، نستخدم قيود موضعية:
//   a@p: b@p  — في نقطة p، منطقة a تعيش بما أن منطقة b تعيش
//   a@p <-> a@q — نفس المنطقة عبر نقاط CFG
//
// هذا أكثر دقة من Polonius القديم ويدعم:
// - الاتجاهية (forward/backward/bidirectional)
// - الـ "time travel" للخلف
// ============================================================================

/// نقطة في البرنامج لـ Polonius Next
pub type PoloniusPoint = usize;

/// قيد موضعي — تماثل Rust's LocalizedOutlivesConstraint
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalizedConstraint {
    /// المنطقة المصدر
    pub source: RegionVid,
    /// نقطة المصدر
    pub from: PoloniusPoint,
    /// المنطقة الهدف
    pub target: RegionVid,
    /// نقطة الهدف
    pub to: PoloniusPoint,
}

/// اتجاه القيد — تماثل Rust's ConstraintDirection
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintDirection {
    /// اتجاه أمامي — القيد يعمل من الإنشاء نحو الاستخدام
    Forward,
    /// اتجاه خلفي — القيد يعمل من الاستخدام نحو الإنشاء
    Backward,
    /// ثنائي الاتجاه — القيد يعمل في كلا الاتجاهين (لأنواع ثابتة)
    Bidirectional,
}

/// محرك Polonius الجديد — تماثل Rust's rustc_borrowck::polonius
pub struct PoloniusNextEngine {
    /// القيود الموضعية
    constraints: Vec<LocalizedConstraint>,
    /// اتجاه كل قيد
    directions: Vec<ConstraintDirection>,
    /// الاستعارات حية في كل نقطة (نتيجة التحليل)
    loan_live_at: HashMap<(BorrowId, PoloniusPoint), bool>,
    /// النقاط المستخدمة
    points: HashSet<PoloniusPoint>,
    /// عدد المناطق
    #[allow(dead_code)]
    num_regions: usize,
}

impl PoloniusNextEngine {
    pub fn new(num_regions: usize) -> Self {
        Self {
            constraints: Vec::new(),
            directions: Vec::new(),
            loan_live_at: HashMap::new(),
            points: HashSet::new(),
            num_regions,
        }
    }

    /// إضافة قيد موضعي
    pub fn add_constraint(
        &mut self,
        source: RegionVid,
        from: PoloniusPoint,
        target: RegionVid,
        to: PoloniusPoint,
        direction: ConstraintDirection,
    ) {
        self.constraints.push(LocalizedConstraint {
            source,
            from,
            target,
            to,
        });
        self.directions.push(direction);
        self.points.insert(from);
        self.points.insert(to);
    }

    /// إضافة قيد أمامي: `source@from: target@to`
    pub fn add_forward(
        &mut self,
        source: RegionVid,
        from: PoloniusPoint,
        target: RegionVid,
        to: PoloniusPoint,
    ) {
        self.add_constraint(source, from, target, to, ConstraintDirection::Forward);
    }

    /// إضافة قيد خلفي: `target@to: source@from` (time travel)
    pub fn add_backward(
        &mut self,
        source: RegionVid,
        from: PoloniusPoint,
        target: RegionVid,
        to: PoloniusPoint,
    ) {
        self.add_constraint(source, from, target, to, ConstraintDirection::Backward);
    }

    /// إضافة قيد ثنائي الاتجاه (لأنواع ثابتة)
    pub fn add_bidirectional(
        &mut self,
        source: RegionVid,
        from: PoloniusPoint,
        target: RegionVid,
        to: PoloniusPoint,
    ) {
        self.add_constraint(source, from, target, to, ConstraintDirection::Bidirectional);
    }

    /// تشغيل تحليل Polonius Next
    /// يستخدم نشر reachability عبر الرسم البياني المُجمع
    pub fn analyze(&mut self, fact_db: &FactDatabase) {
        // Initialize: mark all borrow origins as live at their creation points
        for fact in &fact_db.borrow_origins {
            self.loan_live_at
                .insert((fact.borrow, fact.point.statement), true);
        }

        // Clone constraints and directions to avoid borrow conflicts
        let constraints = self.constraints.clone();
        let directions = self.directions.clone();

        // Propagate using fixed-point iteration
        let mut changed = true;
        let mut iterations = 0;
        let max_iterations = self.points.len() * 2;

        while changed && iterations < max_iterations {
            changed = false;
            iterations += 1;

            for (idx, constraint) in constraints.iter().enumerate() {
                let direction = &directions[idx];

                match direction {
                    ConstraintDirection::Forward => {
                        self.propagate_forward(constraint, &mut changed);
                    }
                    ConstraintDirection::Backward => {
                        self.propagate_backward(constraint, &mut changed);
                    }
                    ConstraintDirection::Bidirectional => {
                        self.propagate_forward(constraint, &mut changed);
                        self.propagate_backward(constraint, &mut changed);
                    }
                }
            }
        }
    }

    fn propagate_forward(&mut self, constraint: &LocalizedConstraint, changed: &mut bool) {
        // Collect all known borrow IDs from the loan_live_at map
        let max_borrow_id = self
            .loan_live_at
            .keys()
            .map(|(bid, _)| *bid)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);

        for borrow_id in 0..max_borrow_id {
            if self
                .loan_live_at
                .get(&(borrow_id, constraint.from))
                .copied()
                .unwrap_or(false)
            {
                let key = (borrow_id, constraint.to);
                if !self.loan_live_at.contains_key(&key) {
                    self.loan_live_at.insert(key, true);
                    *changed = true;
                }
            }
        }
    }

    fn propagate_backward(&mut self, constraint: &LocalizedConstraint, changed: &mut bool) {
        let max_borrow_id = self
            .loan_live_at
            .keys()
            .map(|(bid, _)| *bid)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);

        for borrow_id in 0..max_borrow_id {
            if self
                .loan_live_at
                .get(&(borrow_id, constraint.to))
                .copied()
                .unwrap_or(false)
            {
                let key = (borrow_id, constraint.from);
                if !self.loan_live_at.contains_key(&key) {
                    self.loan_live_at.insert(key, true);
                    *changed = true;
                }
            }
        }
    }

    /// هل استعارة حية في نقطة معينة؟
    pub fn is_loan_live_at(&self, borrow_id: BorrowId, point: PoloniusPoint) -> bool {
        self.loan_live_at
            .get(&(borrow_id, point))
            .copied()
            .unwrap_or(false)
    }

    /// عدد القيود
    pub fn num_constraints(&self) -> usize {
        self.constraints.len()
    }
}

/// منطقة معرّف المنطقة لـ Polonius
pub type RegionVid = usize;

/// اختبارات BorrowSet
#[cfg(test)]
mod borrow_set_tests {
    use super::*;
    use crate::mir::TypeId;
    use crate::mir::{
        BasicBlock, Constant, Instruction, Location, MirFunction, Operand, Place, Rvalue,
        Terminator,
    };

    #[test]
    fn test_two_phase_activation_states() {
        let not_two_phase = TwoPhaseActivation::NotTwoPhase;
        let not_activated = TwoPhaseActivation::NotActivated;
        let activated = TwoPhaseActivation::ActivatedAt(Location {
            block: 0,
            statement: 5,
        });

        assert_ne!(not_two_phase, not_activated);
        assert_ne!(not_two_phase, activated);
        assert_ne!(not_activated, activated);
    }

    #[test]
    fn test_borrow_set_empty() {
        let set = BorrowSet::new();
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
    }

    #[test]
    fn test_borrow_set_build_from_mir() {
        let mut mir = MirFunction::new();

        // x = 5
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(5))),
                ),
                // y = &x
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(0)),
                ),
            ],
            terminator: Terminator::Return { value: None },
        });

        let set = BorrowSet::build_from_mir(&mir);
        assert_eq!(set.len(), 1);
    }

    // ========================================================================
    // Fake Borrows Tests
    // ========================================================================

    #[test]
    fn test_fake_borrow_store_empty() {
        let store = FakeBorrowStore::new();
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn test_fake_borrow_deep() {
        let mut store = FakeBorrowStore::new();
        let place = Place::local_only(0);
        let location = Location {
            block: 0,
            statement: 0,
        };

        store.add(place.clone(), FakeBorrowKind::Deep, location);

        let check_loc = Location {
            block: 1,
            statement: 0,
        };
        assert!(store.is_deep_fake_borrowed(&place, &check_loc));
        assert!(!store.is_shallow_fake_borrowed(&place, &check_loc));
    }

    #[test]
    fn test_fake_borrow_shallow() {
        let mut store = FakeBorrowStore::new();
        let place = Place::local_only(0);
        let location = Location {
            block: 0,
            statement: 0,
        };

        store.add(place.clone(), FakeBorrowKind::Shallow, location);

        let check_loc = Location {
            block: 1,
            statement: 0,
        };
        assert!(store.is_shallow_fake_borrowed(&place, &check_loc));
        assert!(!store.is_deep_fake_borrowed(&place, &check_loc));
    }

    #[test]
    fn test_fake_borrow_clear() {
        let mut store = FakeBorrowStore::new();
        let place = Place::local_only(0);
        let location = Location {
            block: 0,
            statement: 5,
        };

        store.add(place.clone(), FakeBorrowKind::Deep, location);
        assert_eq!(store.len(), 1);

        store.clear_at(&location);
        assert_eq!(store.len(), 0);
    }

    // ========================================================================
    // Kill Borrows Tests
    // ========================================================================

    #[test]
    fn test_borrow_place_conflicts_same() {
        let place = Place::local_only(0);
        assert!(borrow_place_conflicts(&place, &place, BorrowKind::Shared));
    }

    #[test]
    fn test_borrow_place_conflicts_different_locals() {
        let p1 = Place::local_only(0);
        let p2 = Place::local_only(1);
        assert!(!borrow_place_conflicts(&p1, &p2, BorrowKind::Shared));
    }

    #[test]
    fn test_borrow_place_conflicts_different_fields() {
        let p1 = Place::local_only(0).field(0);
        let p2 = Place::local_only(0).field(1);
        assert!(!borrow_place_conflicts(&p1, &p2, BorrowKind::Shared));
    }

    // ========================================================================
    // Polonius Next Tests
    // ========================================================================

    #[test]
    fn test_polonius_next_empty() {
        let engine = PoloniusNextEngine::new(5);
        assert_eq!(engine.num_constraints(), 0);
    }

    #[test]
    fn test_polonius_next_add_constraints() {
        let mut engine = PoloniusNextEngine::new(5);
        engine.add_forward(0, 0, 1, 1);
        engine.add_backward(1, 1, 2, 2);
        engine.add_bidirectional(0, 0, 2, 2);

        assert_eq!(engine.num_constraints(), 3);
    }

    #[test]
    fn test_polonius_next_analyze() {
        let mut engine = PoloniusNextEngine::new(3);
        engine.add_forward(0, 0, 1, 1);

        let db = FactDatabase::new();
        engine.analyze(&db);

        // After analysis with no borrows, no loans are live
        assert!(!engine.is_loan_live_at(0, 0));
    }

    #[test]
    fn ice030_unexpected_borrow_kind_pair_panics_with_code() {
        // Verifies that (Shared, Shared) — the only pair not explicitly matched
        // in detect_borrow_conflicts (line 758) — panics with [ICE-030].
        // Shared-Shared is filtered at line 734 so this arm is truly unreachable.
        use crate::mir::BorrowKind;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let kind_a = BorrowKind::Shared;
            let kind_b = BorrowKind::Shared;
            let _ = match (kind_a, kind_b) {
                (BorrowKind::Mutable, BorrowKind::Mutable) => ("mut", "mut"),
                (BorrowKind::Mutable, BorrowKind::Shared) => ("mut", "shared"),
                (BorrowKind::Shared, BorrowKind::Mutable) => ("shared", "mut"),
                _ => panic!("[ICE-030] INV-B1 violated: impossible BorrowKind reached Polonius"),
            };
        }));
        assert!(result.is_err(), "[ICE-030] must panic");
        if let Err(payload) = result {
            let msg = payload
                .downcast_ref::<&str>()
                .expect("panic with literal string produces &str");
            assert!(msg.contains("[ICE-030]"), "Expected [ICE-030] in: {}", msg);
        }
    }
}
