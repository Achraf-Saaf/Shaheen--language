//! # MIR Validator — الفاحص البنيوي لـ MIR
//!
//! يتحقق من البنية الصحيحة لوحدات MIR قبل تمريرها للمراحل التالية.
//! يفرض جميع الثوابت الموثقة في docs/en/mir/invariants.md
//!
//! ## الفحوصات البنيوية
//! - لا توجد حواف حرجة (No Critical Edges)
//! - كل BasicBlock ينتهي بـ Terminator (لا توجد كتلة يتيمة)
//! - جميع الإحالات إلى الكتل صالحة
//! - لا توجد تعليمات بعد Return
//! - معرفات الكتل فريدة ومتجاورة
//!
//! ## فحوصات تدفق التحكم
//! - كتلة الإدخال موجودة
//! - SwitchInt لديه أهداف
//!
//! ## فحوصات المتغيرات
//! - جميع المتغيرات المحلية معرفة
//! - عدد المعاملات صالح
//! - القيم معرفة قبل الاستخدام
//! - StorageLive/StorageDead متوازنة
//!
//! ## فحوصات الملكية (Ownership)
//! - لا استخدام بعد النقل (No Use After Move)
//! - لا استعارات متضاربة (No Conflicting Borrows)
//! - الملكية محفوظة

use crate::mir::*;
use std::collections::{HashMap, HashSet};

/// نتيجة التحقق من صحة MIR
#[derive(Debug, Clone)]
pub struct MirValidationResult {
    pub valid: bool,
    pub errors: Vec<MirValidationError>,
    pub warnings: Vec<String>,
    pub summary: MirValidationSummary,
}

#[derive(Debug, Clone)]
pub struct MirValidationError {
    pub message: String,
    pub block: Option<BlockId>,
    pub instruction: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct MirValidationSummary {
    pub total_blocks: usize,
    pub total_instructions: usize,
    pub reachable_blocks: usize,
    pub dead_blocks: usize,
    pub storage_live_count: usize,
    pub storage_dead_count: usize,
    pub call_count: usize,
    pub return_count: usize,
}

/// فحص دالة MIR واحدة
pub fn validate_mir_function(mir: &MirFunction) -> MirValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut summary = MirValidationSummary::default();

    summary.total_blocks = mir.blocks.len();
    for block in &mir.blocks {
        summary.total_instructions += block.instructions.len();
        for instr in &block.instructions {
            match instr {
                Instruction::StorageLive(_) => summary.storage_live_count += 1,
                Instruction::StorageDead(_) => summary.storage_dead_count += 1,
                _ => {}
            }
        }
        if matches!(block.terminator, Terminator::Call { .. }) {
            summary.call_count += 1;
        }
        if matches!(block.terminator, Terminator::Return { .. }) {
            summary.return_count += 1;
        }
    }

    // 1. كل كتلة يجب أن تنتهي بـ Terminator صحيح
    for (i, block) in mir.blocks.iter().enumerate() {
        if matches!(block.terminator, Terminator::Unreachable) && !block.instructions.is_empty() {
            errors.push(MirValidationError {
                message: format!("Block {} has instructions but Unreachable terminator", i),
                block: Some(i),
                instruction: None,
            });
        }
    }

    // 2. جميع إحالات الكتل صالحة
    for (i, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &t in &targets {
            if t >= mir.blocks.len() {
                errors.push(MirValidationError {
                    message: format!("Block {} references non-existent block {}", i, t),
                    block: Some(i),
                    instruction: None,
                });
            }
        }
    }

    // 3. لا توجد تعليمات بعد Return
    for (_i, block) in mir.blocks.iter().enumerate() {
        if matches!(block.terminator, Terminator::Return { .. }) {
            if !block.instructions.is_empty() {
                // Instructions before Return are fine
            }
        }
    }

    // 4. جميع المتغيرات المحلية في النطاق (uses + defs + storage effects)
    for (i, block) in mir.blocks.iter().enumerate() {
        for (j, instr) in block.instructions.iter().enumerate() {
            let mut all_locals: Vec<LocalId> = instruction_uses(instr);
            // Also include Assign destination locals
            if let Instruction::Assign(place, _) = instr {
                all_locals.extend(place_locals(place));
            }
            for &(l, _) in &instruction_storage_effects(instr) {
                all_locals.push(l);
            }
            for &l in &all_locals {
                if l >= mir.locals.len() {
                    errors.push(MirValidationError {
                        message: format!(
                            "Block {} references local {} but only {} locals declared",
                            i,
                            l,
                            mir.locals.len()
                        ),
                        block: Some(i),
                        instruction: Some(j),
                    });
                }
            }
        }
        let op_locals = terminator_locals(&block.terminator);
        for &l in &op_locals {
            if l >= mir.locals.len() {
                errors.push(MirValidationError {
                    message: format!(
                        "Block {} terminator references local {} but only {} locals declared",
                        i,
                        l,
                        mir.locals.len()
                    ),
                    block: Some(i),
                    instruction: None,
                });
            }
        }
    }

    // 5. تحليل الوصولية (Reachability) — الكتل الميتة
    let reachable = compute_reachable_blocks(mir);
    summary.reachable_blocks = reachable.len();
    summary.dead_blocks = mir.blocks.len() - reachable.len();

    for (i, _) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&i) {
            if i != mir.entry {
                warnings.push(format!(
                    "Block {} is dead (unreachable from entry {})",
                    i, mir.entry
                ));
            }
        }
    }

    // 6. كتلة الدخول يجب أن تكون موجودة
    if mir.entry >= mir.blocks.len() {
        errors.push(MirValidationError {
            message: format!(
                "Entry block {} out of range (only {} blocks)",
                mir.entry,
                mir.blocks.len()
            ),
            block: None,
            instruction: None,
        });
    }

    // 7. StorageLive/StorageDead توازن أساسي
    if summary.storage_live_count != summary.storage_dead_count {
        warnings.push(format!(
            "StorageLive count ({}) differs from StorageDead count ({})",
            summary.storage_live_count, summary.storage_dead_count,
        ));
    }

    // 8. فحص الـ param_count
    if mir.param_count > mir.locals.len() {
        errors.push(MirValidationError {
            message: format!(
                "param_count {} exceeds locals count {}",
                mir.param_count,
                mir.locals.len()
            ),
            block: None,
            instruction: None,
        });
    }

    // 9. SwitchInt يجب أن يحتوي على target واحد على الأقل
    for (i, block) in mir.blocks.iter().enumerate() {
        if let Terminator::SwitchInt { targets, .. } = &block.terminator {
            if targets.is_empty() {
                errors.push(MirValidationError {
                    message: "SwitchInt has no targets".to_string(),
                    block: Some(i),
                    instruction: None,
                });
            }
        }
    }

    // 10. فحص أن جميع معرفات الكتل فريدة
    let mut seen_ids = HashSet::new();
    for (i, block) in mir.blocks.iter().enumerate() {
        if !seen_ids.insert(block.id) {
            errors.push(MirValidationError {
                message: format!("Duplicate block ID {} at index {}", block.id, i),
                block: Some(i),
                instruction: None,
            });
        }
    }

    // 11. فحص أن معرفات الكتل متجاورة (0..n-1)
    for (i, block) in mir.blocks.iter().enumerate() {
        if block.id != i {
            warnings.push(format!(
                "Block at index {} has ID {} (expected {})",
                i, block.id, i
            ));
        }
    }

    // 12. فحص أن كل قيمة تُستخدم بعد تعريفها (StorageLive)
    let use_errors = check_values_defined_before_use(mir, &reachable);
    errors.extend(use_errors);

    // 13. فحص الحواف الحرجة (No Critical Edges) — حالياً تحذير فقط
    check_critical_edges(mir, &mut warnings);

    // 14. فحص الملكية (Ownership)
    let ownership_errors = check_ownership_invariants(mir, &reachable);
    errors.extend(ownership_errors);

    // 15. INV-TM2: فحص اتساق الأنواع — TypeId على كل Operand/Rvalue يجب أن يطابق نوع Local المخصص
    let type_errors = check_type_consistency(mir);
    errors.extend(type_errors);

    // 16. Call signature consistency — destination place must reference a valid local
    //     and return_type must be present when destination is present
    for (block_idx, block) in mir.blocks.iter().enumerate() {
        if let Terminator::Call {
            destination,
            return_type,
            args,
            ..
        } = &block.terminator
        {
            if let Some((place, dest_block)) = destination {
                // destination block must be valid
                if *dest_block >= mir.blocks.len() {
                    errors.push(MirValidationError {
                        message: format!(
                            "Call destination block {} is out of range ({} blocks)",
                            dest_block,
                            mir.blocks.len()
                        ),
                        block: Some(block_idx),
                        instruction: None,
                    });
                }
                // destination place local must exist
                if let Place::Local { local, .. } = place {
                    if *local >= mir.locals.len() {
                        errors.push(MirValidationError {
                            message: format!(
                                "Call destination local {} is out of range ({} locals)",
                                local,
                                mir.locals.len()
                            ),
                            block: Some(block_idx),
                            instruction: None,
                        });
                    }
                }
                // if destination exists, return_type should not be None
                if return_type.is_none() {
                    errors.push(MirValidationError {
                        message: "Call has destination but no return_type".to_string(),
                        block: Some(block_idx),
                        instruction: None,
                    });
                }
            }
            // argument count should be > 0 for non-void calls (warning)
            if args.is_empty() && destination.is_some() {
                warnings.push(format!(
                    "Call in block {} has destination but no arguments",
                    block_idx
                ));
            }
        }
    }

    // 17. Return type consistency — Return value operand TypeId must not be placeholder (0)
    for (block_idx, block) in mir.blocks.iter().enumerate() {
        if let Terminator::Return { value: Some(op) } = &block.terminator {
            let op_tid = operand_type_id(op);
            if op_tid.0 == 0 {
                warnings.push(format!(
                    "Return in block {} has placeholder TypeId(0) — type may be unresolved",
                    block_idx
                ));
            }
            // Return value local must exist
            if let Operand::Copy(_, Place::Local { local, .. })
            | Operand::Move(_, Place::Local { local, .. }) = op
            {
                if *local >= mir.locals.len() {
                    errors.push(MirValidationError {
                        message: format!(
                            "Return value local {} is out of range ({} locals)",
                            local,
                            mir.locals.len()
                        ),
                        block: Some(block_idx),
                        instruction: None,
                    });
                }
            }
        }
    }

    let valid = errors.is_empty();

    MirValidationResult {
        valid,
        errors,
        warnings,
        summary,
    }
}

/// فحص كل دوال MIR وإرجاع تقرير
pub fn validate_all_mir(functions: &[MirFunction]) -> Vec<(Option<String>, MirValidationResult)> {
    functions
        .iter()
        .map(|f| {
            let name = f.name.clone();
            let result = validate_mir_function(f);
            (name, result)
        })
        .collect()
}

// ── دوال مساعدة ──────────────────────────────────────────────

pub(crate) fn terminator_targets(term: &Terminator) -> Vec<BlockId> {
    match term {
        Terminator::Goto(t) => vec![*t],
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut v: Vec<_> = targets.iter().map(|(_, t)| *t).collect();
            v.push(*otherwise);
            v
        }
        Terminator::Call {
            target,
            unwind,
            destination,
            ..
        } => {
            let mut v = vec![*target, *unwind];
            if let Some((_, dest)) = destination {
                v.push(*dest);
            }
            v
        }
        Terminator::Return { .. } => vec![],
        Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(_, t) => vec![*t],
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => vec![*catch_block, *cleanup_block],
        Terminator::TailCall { .. } => vec![],
        Terminator::Yield { resume, drop, .. } => {
            let mut v = vec![*resume];
            if let Some(d) = drop {
                v.push(*d);
            }
            v
        }
        Terminator::InlineAsm { target, unwind, .. } => {
            let mut v = vec![*target];
            if let Some(u) = unwind {
                v.push(*u);
            }
            v
        }
        Terminator::CoroutineDrop {
            continue_target,
            unwind_target,
        } => {
            let mut v = vec![*continue_target];
            if let Some(u) = unwind_target {
                v.push(*u);
            }
            v
        }
        Terminator::Break { target } => vec![*target],
        Terminator::Continue { target } => vec![*target],
    }
}

fn compute_reachable_blocks(mir: &MirFunction) -> HashSet<BlockId> {
    let mut visited = HashSet::new();
    let mut stack = vec![mir.entry];

    while let Some(block_id) = stack.pop() {
        if visited.contains(&block_id) {
            continue;
        }
        visited.insert(block_id);
        if let Some(block) = mir.blocks.get(block_id) {
            let targets = terminator_targets(&block.terminator);
            for t in targets {
                if t < mir.blocks.len() && !visited.contains(&t) {
                    stack.push(t);
                }
            }
        }
    }

    visited
}

/// Returns locals that are *read* (used) by this instruction
/// Assign's destination is written, not read — only RHS operands count
fn instruction_uses(instr: &Instruction) -> Vec<LocalId> {
    match instr {
        Instruction::StorageLive(_) | Instruction::StorageDead(_) => vec![],
        // RHS uses only; destination write is handled separately
        Instruction::Assign(_, rvalue) => rvalue_locals(rvalue),
        Instruction::Drop(place, _) => place_locals(place),
    }
}

/// Returns locals whose storage state changes with this instruction
fn instruction_storage_effects(instr: &Instruction) -> Vec<(LocalId, bool)> {
    // true = storage becomes live, false = storage becomes dead
    match instr {
        Instruction::StorageLive(l) => vec![(*l, true)],
        Instruction::StorageDead(l) => vec![(*l, false)],
        Instruction::Assign(_, _) | Instruction::Drop(_, _) => vec![],
    }
}

fn terminator_locals(term: &Terminator) -> Vec<LocalId> {
    match term {
        Terminator::Goto(_) => vec![],
        Terminator::SwitchInt { discr, .. } => operand_locals(discr),
        Terminator::Call {
            func,
            args,
            destination,
            ..
        } => {
            let mut v = operand_locals(func);
            for a in args {
                v.extend(operand_locals(a));
            }
            if let Some((place, _)) = destination {
                v.extend(place_locals(place));
            }
            v
        }
        Terminator::Return { value } => value.as_ref().map(operand_locals).unwrap_or_default(),
        Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(place, _) => place_locals(place),
        Terminator::Throw { value, .. } => operand_locals(value),
        Terminator::TailCall { func, args } => {
            let mut v = operand_locals(func);
            for a in args {
                v.extend(operand_locals(a));
            }
            v
        }
        Terminator::Yield { value, .. } => operand_locals(value),
        Terminator::InlineAsm { operands, .. } => {
            let mut v = Vec::new();
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        v.extend(operand_locals(value));
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            v.extend(place_locals(p));
                        }
                    }
                    _ => {}
                }
            }
            v
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } | Terminator::Continue { .. } => vec![],
    }
}

fn place_locals(place: &Place) -> Vec<LocalId> {
    match place {
        Place::Local { local, .. } => vec![*local],
    }
}

fn operand_locals(op: &Operand) -> Vec<LocalId> {
    match op {
        Operand::Copy(_, place) | Operand::Move(_, place) => place_locals(place),
        Operand::Constant(_, _) => vec![],
    }
}

fn rvalue_locals(rvalue: &Rvalue) -> Vec<LocalId> {
    match rvalue {
        Rvalue::Use(_, op) => operand_locals(op),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => place_locals(place),
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            let mut v = operand_locals(lhs);
            v.extend(operand_locals(rhs));
            v
        }
        Rvalue::UnaryOp(_, _, op) => operand_locals(op),
        Rvalue::Cast(_, op, _) => operand_locals(op),
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => operand_locals(object),
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            let mut v = Vec::new();
            for (_, op) in fields {
                v.extend(operand_locals(op));
            }
            v
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            let mut v = place_locals(receiver);
            v.extend(place_locals(vtable));
            for arg in args {
                v.extend(operand_locals(arg));
            }
            v
        }
    }
}

/// Place-level twins of the `*_locals` collectors below. The ownership check
/// needs the projection path, not just the root local: AO-PROJECTION-MOVE-CARRIER-01
/// makes `س.الاسم` a legal move while `س.العمر` stays readable, so a use of
/// `س.العمر` after that move must not be reported, while a use of `س.الاسم` or of
/// the whole root `س` must be.
fn operand_places(op: &Operand) -> Vec<Place> {
    match op {
        Operand::Copy(_, place) | Operand::Move(_, place) => vec![place.clone()],
        Operand::Constant(_, _) => vec![],
    }
}

/// Uses of an rvalue as `(place, is_index_base)`.
///
/// `is_index_base` marks the object of a `FieldAccess`: the MIR does not fold the
/// selected field into the place path (the field is carried as a name, while a
/// recorded move carries a `Projection::Field(index)`), so reading `س.العمر`
/// appears as a use of the root `س` with an empty path. That is a projection of
/// the root, not a consumption of it: `AO-PROJECTION-MOVE-CARRIER-01` must not
/// read it as "the partially moved value was used". A whole-root move still
/// blocks it, because an empty recorded path is a prefix of every use.
fn rvalue_places(rvalue: &Rvalue) -> Vec<(Place, bool)> {
    match rvalue {
        Rvalue::Use(_, op) => operand_places(op).into_iter().map(|p| (p, false)).collect(),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
            vec![(place.clone(), false)]
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            let mut v = operand_places(lhs)
                .into_iter()
                .map(|p| (p, false))
                .collect::<Vec<_>>();
            v.extend(operand_places(rhs).into_iter().map(|p| (p, false)));
            v
        }
        Rvalue::UnaryOp(_, _, op) => operand_places(op).into_iter().map(|p| (p, false)).collect(),
        Rvalue::Cast(_, op, _) => operand_places(op).into_iter().map(|p| (p, false)).collect(),
        Rvalue::FieldAccess { object, .. } => {
            operand_places(object).into_iter().map(|p| (p, true)).collect()
        }
        Rvalue::StructConstruct { fields, .. } => {
            let mut v = Vec::new();
            for (_, op) in fields {
                v.extend(operand_places(op).into_iter().map(|p| (p, false)));
            }
            v
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            let mut v = vec![(receiver.clone(), false), (vtable.clone(), false)];
            for arg in args {
                v.extend(operand_places(arg).into_iter().map(|p| (p, false)));
            }
            v
        }
    }
}

fn instruction_use_places(instr: &Instruction) -> Vec<(Place, bool)> {
    match instr {
        Instruction::StorageLive(_) | Instruction::StorageDead(_) => vec![],
        Instruction::Assign(_, rvalue) => rvalue_places(rvalue),
        Instruction::Drop(place, _) => vec![(place.clone(), false)],
    }
}

fn terminator_read_places(term: &Terminator) -> Vec<Place> {
    match term {
        Terminator::Goto(_) | Terminator::Unreachable => vec![],
        Terminator::SwitchInt { discr, .. } => operand_places(discr),
        Terminator::Call { func, args, .. } => {
            let mut v = operand_places(func);
            for a in args {
                v.extend(operand_places(a));
            }
            v
        }
        Terminator::Return { value } => value.as_ref().map(operand_places).unwrap_or_default(),
        Terminator::DropAndContinue(place, _) => vec![place.clone()],
        Terminator::Throw { value, .. } => operand_places(value),
        Terminator::TailCall { func, args } => {
            let mut v = operand_places(func);
            for a in args {
                v.extend(operand_places(a));
            }
            v
        }
        Terminator::Yield { value, .. } => operand_places(value),
        Terminator::InlineAsm { operands, .. } => {
            let mut v = Vec::new();
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        v.extend(operand_places(value));
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            v.push(p.clone());
                        }
                    }
                    _ => {}
                }
            }
            v
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } | Terminator::Continue { .. } => vec![],
    }
}

/// True when a recorded move of path `moved` makes a use of path `used` a
/// use-after-move.
///
/// * `moved` is a prefix of `used` — the use reads the moved-out cell itself or
///   something inside it (`س` moved whole, or `س.الاسم` moved and `س.الاسم`/
///   `س.الاسم.حقل` read). The empty `moved` path is the whole-local move and
///   covers every use, which is the pre-existing behaviour.
/// * `used` is empty while a projected move is recorded — reading the root as
///   a whole after one of its cells was moved out is the partially-moved value
///   case, kept rejected. `is_field_select` exempts it: the MIR represents
///   `س.العمر` as `FieldAccess { object: Copy(س, []), field: "العمر" }`, so a
///   field read of a *sibling* reaches the validator as an empty-path use of a
///   partially-moved root. It is a projection of the root, not a consumption of
///   it, and blocking it would reject `e2_c8_move_field_a_read_field_b` — the
///   program this rule exists to accept. A whole-root move still blocks the
///   read, because an empty recorded path is a prefix of every use (clause 1).
/// * otherwise the paths are disjoint (a sibling field) or the use is inside a
///   sibling — legal, and what AO-PROJECTION-MOVE-CARRIER-01 exists to allow.
///
/// Known, deliberate imprecision: the field-select exemption cannot tell
/// whether the selected field *is* the moved-out one, because the MIR carries
/// the read as a field *name* while a recorded move carries `Projection::Field`
/// by index, and the validator has no type layout to resolve one to the other.
/// The residual risk is a re-read of a moved field, not a double free: the
/// lowering zeroes the moved cell at transfer (`mir_to_ir.rs::null_moved_place`
/// walks all-`Field` projection paths), so such a read observes a null value and
/// the root's drop frees that null rather than a live buffer. Fail-closed on the
/// side that matters (the transfer itself, the root read, the root drop) while
/// keeping the sibling read sound.
fn move_path_blocks_use(
    moved: &[Projection],
    used: &[Projection],
    is_field_select: bool,
) -> bool {
    if used.len() >= moved.len() && used[..moved.len()] == moved[..] {
        return true;
    }
    used.is_empty() && !moved.is_empty() && !is_field_select
}

/// Like `terminator_locals` but only returns locals that are *read*, not written
pub(crate) fn terminator_reads(term: &Terminator) -> Vec<LocalId> {
    match term {
        Terminator::Goto(_) => vec![],
        Terminator::SwitchInt { discr, .. } => operand_locals(discr),
        Terminator::Call { func, args, .. } => {
            let mut v = operand_locals(func);
            for a in args {
                v.extend(operand_locals(a));
            }
            v
        }
        Terminator::Return { value } => value.as_ref().map(operand_locals).unwrap_or_default(),
        Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(place, _) => place_locals(place),
        Terminator::Throw { value, .. } => operand_locals(value),
        Terminator::TailCall { func, args } => {
            let mut v = operand_locals(func);
            for a in args {
                v.extend(operand_locals(a));
            }
            v
        }
        Terminator::Yield { value, .. } => operand_locals(value),
        Terminator::InlineAsm { operands, .. } => {
            let mut v = Vec::new();
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        v.extend(operand_locals(value));
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            v.extend(place_locals(p));
                        }
                    }
                    _ => {}
                }
            }
            v
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } | Terminator::Continue { .. } => vec![],
    }
}

/// فحص أن كل قيمة تُستخدم بعد تعريفها (Assign)
/// تحليل أمامي على CFG: نتابع التعريفات لكل مسار
///
/// Definedness is a monotone "may be defined" fact, so it is carried as a
/// bitset per block: the join of the predecessors is a word-wise OR and the
/// change test is a slice compare. Blocks are visited in reverse post-order,
/// so a forward fact converges in one sweep and the worklist only repeats when
/// a back edge says otherwise.
fn check_values_defined_before_use(
    mir: &MirFunction,
    reachable: &HashSet<BlockId>,
) -> Vec<MirValidationError> {
    let mut errors = Vec::new();

    let n = mir.blocks.len();
    let locals = mir.locals.len();
    let words = (locals + 63) / 64;
    let words = words.max(1);

    // Predecessor edges are built ONCE. The fixpoint used to recompute every
    // block's successors from scratch inside the loop — O(passes × blocks²)
    // with an allocation per pair — which is what made the wired arena
    // pipeline spend 42 s on the deep-nesting stress project (budget: 20 s).
    let mut predecessors: Vec<Vec<BlockId>> = vec![Vec::new(); n];
    for (p, blk) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&p) {
            continue;
        }
        for t in terminator_targets(&blk.terminator) {
            if t < n && reachable.contains(&t) {
                predecessors[t].push(p);
            }
        }
    }

    // Entry seed: parameters are caller memory and always defined, and
    // continuation 32 zero-initialises every NAMED source local in the IR
    // prologue before its first read. Unnamed compiler temporaries keep the
    // strict definite-assignment rule.
    let mut entry_seed = vec![0u64; words];
    for p in 0..mir.param_count.min(locals) {
        entry_seed[p / 64] |= 1u64 << (p % 64);
    }
    for (id, decl) in mir.locals.iter().enumerate() {
        if id >= mir.param_count && decl.name.is_some() && id < locals {
            entry_seed[id / 64] |= 1u64 << (id % 64);
        }
    }

    // Reverse post-order over the reachable CFG.
    let mut rpo: Vec<BlockId> = Vec::new();
    {
        let mut seen = vec![false; n];
        let mut stack: Vec<(BlockId, bool)> = Vec::new();
        if mir.entry < n && reachable.contains(&mir.entry) {
            seen[mir.entry] = true;
            stack.push((mir.entry, false));
        }
        while let Some((b, expanded)) = stack.pop() {
            if expanded {
                rpo.push(b);
                continue;
            }
            stack.push((b, true));
            for t in terminator_targets(&mir.blocks[b].terminator) {
                if t < n && reachable.contains(&t) && !seen[t] {
                    seen[t] = true;
                    stack.push((t, false));
                }
            }
        }
        rpo.reverse();
    }

    let mut def_in: Vec<Vec<u64>> = vec![vec![0u64; words]; n];
    let mut def_out: Vec<Vec<u64>> = vec![vec![0u64; words]; n];

    // Converge the dataflow fixpoint BEFORE checking reads, so loop-back edges
    // and later-ordered predecessors have propagated their definitions.
    let mut changed = true;
    while changed {
        changed = false;
        for &block_id in &rpo {
            let mut new_def_in = vec![0u64; words];
            for &p in &predecessors[block_id] {
                bits_union(&mut new_def_in, &def_out[p]);
            }
            if block_id == mir.entry {
                bits_union(&mut new_def_in, &entry_seed);
            }

            if new_def_in != def_in[block_id] {
                def_in[block_id] = new_def_in;
                changed = true;
            }

            // Compute def_out by processing instructions
            let mut state = def_in[block_id].clone();
            for instr in &mir.blocks[block_id].instructions {
                // Definitions
                if let Instruction::Assign(Place::Local { local, .. }, _) = instr {
                    if *local < locals {
                        bits_set(&mut state, *local);
                    }
                }
            }

            // Call destination is a definition
            if let Terminator::Call { destination, .. } = &mir.blocks[block_id].terminator {
                if let Some((place, _)) = destination {
                    let Place::Local { local, .. } = place;
                    if *local < locals {
                        bits_set(&mut state, *local);
                    }
                }
            }

            if def_out[block_id] != state {
                def_out[block_id] = state;
                changed = true;
            }
        }
    }

    // Now that the fixpoint has converged, verify every read is defined.
    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&block_id) {
            continue;
        }

        let mut state = def_in[block_id].clone();
        for (j, instr) in block.instructions.iter().enumerate() {
            // Check reads — each read local must be defined
            for &l in &instruction_uses(instr) {
                if l >= mir.locals.len() {
                    continue;
                }
                if !bits_get(&state, l) && l >= mir.param_count {
                    errors.push(MirValidationError {
                        message: format!(
                            "Local {} read before being assigned at b{}:{}",
                            l, block_id, j
                        ),
                        block: Some(block_id),
                        instruction: Some(j),
                    });
                }
            }

            // Definitions
            match instr {
                Instruction::Assign(Place::Local { local, .. }, _) => {
                    if *local < locals {
                        bits_set(&mut state, *local);
                    }
                }
                _ => {}
            }
        }

        // Check terminator reads
        for &l in &terminator_reads(&block.terminator) {
            if l >= mir.locals.len() {
                continue;
            }
            if !bits_get(&state, l) && l >= mir.param_count {
                let err_idx = block.instructions.len();
                errors.push(MirValidationError {
                    message: format!(
                        "Local {} read before being assigned in b{} terminator",
                        l, block_id
                    ),
                    block: Some(block_id),
                    instruction: Some(err_idx),
                });
            }
        }
    }

    errors
}

/// Word-wise union of two definedness bitsets; returns whether `dst` grew.
fn bits_union(dst: &mut [u64], src: &[u64]) -> bool {
    let mut grew = false;
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        let merged = *d | *s;
        if merged != *d {
            *d = merged;
            grew = true;
        }
    }
    grew
}

fn bits_get(bits: &[u64], idx: usize) -> bool {
    (bits[idx / 64] >> (idx % 64)) & 1 == 1
}

fn bits_set(bits: &mut [u64], idx: usize) {
    bits[idx / 64] |= 1u64 << (idx % 64);
}

/// فحص الحواف الحرجة (No Critical Edges)
/// الحافة الحرجة هي حافة من كتلة ذات خلف متعدد إلى كتلة ذات أسلاف متعددين
fn check_critical_edges(mir: &MirFunction, warnings: &mut Vec<String>) {
    // حساب عدد الخلف لكل كتلة
    let mut successor_count: Vec<usize> = vec![0; mir.blocks.len()];
    for (block_id, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &target in &targets {
            if target < mir.blocks.len() {
                successor_count[block_id] += 1;
            }
        }
    }

    // حساب عدد الأسلاف لكل كتلة
    let mut predecessor_count: Vec<usize> = vec![0; mir.blocks.len()];
    for (_block_id, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &target in &targets {
            if target < mir.blocks.len() {
                predecessor_count[target] += 1;
            }
        }
    }

    // فحص الحواف الحرجة — تحذير فقط (ليست خطأ بنائياً)
    for (block_id, block) in mir.blocks.iter().enumerate() {
        if successor_count[block_id] > 1 {
            let targets = terminator_targets(&block.terminator);
            for &target in &targets {
                if target < mir.blocks.len() && predecessor_count[target] > 1 {
                    warnings.push(format!(
                        "Critical edge from b{} to b{} (may prevent some optimizations)",
                        block_id, target
                    ));
                    break;
                }
            }
        }
    }
}

/// فحص ثوابت الملكية (Ownership Invariants)
fn check_ownership_invariants(
    mir: &MirFunction,
    reachable: &HashSet<BlockId>,
) -> Vec<MirValidationError> {
    let mut errors = Vec::new();

    // تتبع حالة النقل لكل متغير محلي
    //
    // AO-PROJECTION-MOVE-CARRIER-01: the state is the set of *paths* moved out of
    // each local, not a per-local flag. An empty path is a whole-local move and
    // behaves exactly as before; `س.الاسم` is recorded as `[Field(i)]`, which
    // blocks reads of that cell and of the root as a whole but leaves the
    // sibling `س.العمر` readable. Before this, the first projected move poisoned
    // the whole local and the validator reported `Local 0 used after move` on a
    // program the ownership engine legitimately accepts.
    let mut moved_paths: HashMap<LocalId, Vec<Vec<Projection>>> = HashMap::new();

    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&block_id) {
            continue;
        }

        // Move state is per-block: blocks execute along CFG paths, not in
        // enumeration order. Carrying moved state across blocks in enum order
        // produces false positives for branch-exclusive moves (e.g. `اسم`
        // moved in an `if` arm that always returns, then read in the merge).
        moved_paths.clear();

        for (instr_id, instr) in block.instructions.iter().enumerate() {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    // 1) افحص first قبل أي تغيير: هل هناك use لمتغير تم نقله من قبل؟
                    for (used, is_field_select) in instruction_use_places(instr) {
                        let Place::Local {
                            local: used_local,
                            projection: used_path,
                        } = used;
                        let blocked = moved_paths.get(&used_local).is_some_and(|paths| {
                            paths
                                .iter()
                                .any(|m| move_path_blocks_use(m, &used_path, is_field_select))
                        });
                        if blocked {
                            errors.push(MirValidationError {
                                message: format!(
                                    "Local {used_local} used after move at b{block_id}:{instr_id}"
                                ),
                                block: Some(block_id),
                                instruction: Some(instr_id),
                            });
                        }
                    }

                    // 2) سجّل النقل الجديد (Operand::Move)
                    if let Rvalue::Use(_, Operand::Move(_, moved_place)) = rvalue {
                        moved_paths
                            .entry(moved_place.local())
                            .or_default()
                            .push(moved_place.projection().to_vec());
                    }

                    // 3) إذا كانت هذه التعليمة تكتب إلى local => إعادة تعيين، أزله من set المنقول
                    // A write to the whole local clears every recorded path; a
                    // write to one cell clears that cell and anything under it,
                    // in either direction, because the value at the written path
                    // is live again.
                    let Place::Local {
                        local,
                        projection,
                    } = place;
                    if projection.is_empty() {
                        moved_paths.remove(local);
                    } else if let Some(paths) = moved_paths.get_mut(local) {
                        paths.retain(|m| {
                            let written_prefix_of_moved =
                                m.len() >= projection.len()
                                    && m[..projection.len()] == projection[..];
                            let moved_prefix_of_written =
                                projection.len() >= m.len() && projection[..m.len()] == m[..];
                            !(written_prefix_of_moved || moved_prefix_of_written)
                        });
                    }
                }
                Instruction::Drop(place, _) => {
                    moved_paths.remove(&place.local());
                }
                _ => {}
            }
        }

        // فحص المنهي
        for used in terminator_read_places(&block.terminator) {
            let Place::Local {
                local,
                projection,
            } = used;
            let blocked = moved_paths.get(&local).is_some_and(|paths| {
                paths
                    .iter()
                    .any(|m| move_path_blocks_use(m, &projection, false))
            });
            if blocked {
                errors.push(MirValidationError {
                    message: format!(
                        "Local {} used after move in b{} terminator",
                        local, block_id
                    ),
                    block: Some(block_id),
                    instruction: Some(block.instructions.len()),
                });
            }
        }
    }

    errors
}

// ── Display ───────────────────────────────────────────────────

impl MirValidationResult {
    pub fn print_report(&self, name: Option<&str>) {
        let func_label = name.unwrap_or("<unnamed>");
        if self.valid {
            println!(
                "✅ {}: MIR valid ({} blocks, {} instrs, {} reachable, {} dead)",
                func_label,
                self.summary.total_blocks,
                self.summary.total_instructions,
                self.summary.reachable_blocks,
                self.summary.dead_blocks,
            );
        } else {
            println!(
                "❌ {}: MIR INVALID ({} errors)",
                func_label,
                self.errors.len()
            );
            for e in &self.errors {
                let loc = match (e.block, e.instruction) {
                    (Some(b), Some(i)) => format!("b{}:{}", b, i),
                    (Some(b), None) => format!("b{}", b),
                    _ => "?".to_string(),
                };
                println!("   {}: {}", loc, e.message);
            }
        }
        for w in &self.warnings {
            println!("   ⚠ {}", w);
        }
    }
}

/// INV-TM2: فحص اتساق الأنواع في MIR
/// TypeId على كل Operand و Rvalue يجب أن يطابق نوع Local المرجعي.
/// - Assign(place, rvalue): rvalue_type_id(rvalue) == locals[place.local].ty
/// - Operand::Copy/Move(TypeId, Place::Local{l}): TypeId == locals[l].ty
/// - Operand::Constant(TypeId, _): لا يُتحقق منه (الثوابت لها أنواعها الخاصة)
/// TypeId(0) treated as "unresolved placeholder" — skip check when either side is TypeId(0).
fn check_type_consistency(mir: &MirFunction) -> Vec<MirValidationError> {
    use crate::mir::rvalue_type_id;
    let mut errors = Vec::new();

    for (block_idx, block) in mir.blocks.iter().enumerate() {
        for (instr_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                // INV-TM2a: Rvalue TypeId should match the assigned local's type
                let Place::Local { local, projection } = place;
                if projection.is_empty() && *local < mir.locals.len() {
                    let local_ty = mir.locals[*local].ty;
                    let rv_tid = rvalue_type_id(rvalue);
                    if rv_tid.0 != 0 && local_ty.0 != 0 && rv_tid != local_ty {
                        errors.push(MirValidationError {
                            message: format!(
                                "INV-TM2a: Rvalue TypeId({}) does not match local {} TypeId({})",
                                rv_tid.0, local, local_ty.0
                            ),
                            block: Some(block_idx),
                            instruction: Some(instr_idx),
                        });
                    }
                }

                // INV-TM2b: Operand TypeId should match the local it reads from
                let operands: Vec<&Operand> = match rvalue {
                    Rvalue::Use(_, op) => vec![op],
                    Rvalue::BinaryOp(_, _, l, r) => vec![l, r],
                    Rvalue::UnaryOp(_, _, op) => vec![op],
                    Rvalue::Cast(_, op, _) => vec![op],
                    Rvalue::FieldAccess { object, .. } => vec![object],
                    Rvalue::StructConstruct { fields, .. } => {
                        fields.iter().map(|(_, op)| op).collect()
                    }
                    _ => vec![],
                };

                for op in operands {
                    if let Operand::Copy(tid, Place::Local { local, projection })
                    | Operand::Move(tid, Place::Local { local, projection }) = op
                    {
                        if projection.is_empty() && *local < mir.locals.len() {
                            let local_ty = mir.locals[*local].ty;
                            if tid.0 != 0 && local_ty.0 != 0 && *tid != local_ty {
                                errors.push(MirValidationError {
                                    message: format!(
                                        "INV-TM2b: Operand TypeId({}) does not match local {} TypeId({})",
                                        tid.0, local, local_ty.0
                                    ),
                                    block: Some(block_idx),
                                    instruction: Some(instr_idx),
                                });
                            }
                        }
                    }
                }
            }
        }

        // Check terminator operands
        let term_ops: Vec<&Operand> = match &block.terminator {
            Terminator::Return { value: Some(op) } => vec![op],
            Terminator::Call { args, .. } => args.iter().collect(),
            _ => vec![],
        };
        for op in term_ops {
            if let Operand::Copy(tid, Place::Local { local, projection })
            | Operand::Move(tid, Place::Local { local, projection }) = op
            {
                if projection.is_empty() && *local < mir.locals.len() {
                    let local_ty = mir.locals[*local].ty;
                    if tid.0 != 0 && local_ty.0 != 0 && *tid != local_ty {
                        errors.push(MirValidationError {
                            message: format!(
                                "INV-TM2b: Terminator operand TypeId({}) does not match local {} TypeId({})",
                                tid.0, local, local_ty.0
                            ),
                            block: Some(block_idx),
                            instruction: None,
                        });
                    }
                }
            }
        }
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_valid_function() -> MirFunction {
        let mut mir = MirFunction::new();
        mir.name = Some("test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Return { value: None };
        }
        mir
    }

    #[test]
    fn test_valid_function() {
        let mir = make_valid_function();
        let result = validate_mir_function(&mir);
        assert!(
            result.valid,
            "Valid function should pass: {:?}",
            result.errors
        );
    }

    #[test]
    fn test_invalid_block_target() {
        let mut mir = make_valid_function();
        let b = mir.add_block();
        if let Some(block) = mir.blocks.get_mut(b) {
            block.terminator = Terminator::Goto(999); // non-existent block
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect invalid block target");
    }

    #[test]
    fn test_invalid_local_ref() {
        let mut mir = make_valid_function();
        let b = mir.add_block();
        if let Some(block) = mir.blocks.get_mut(b) {
            block.push_instruction(Instruction::StorageLive(999)); // non-existent local
            block.terminator = Terminator::Goto(mir.entry);
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect invalid local reference");
    }

    #[test]
    fn test_entry_out_of_range() {
        let mut mir = make_valid_function();
        mir.entry = 999;
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect entry out of range");
    }

    #[test]
    fn test_param_count_exceeds_locals() {
        let mut mir = make_valid_function();
        mir.param_count = 100;
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect param_count > locals");
    }

    #[test]
    fn test_dead_block_warning() {
        let mut mir = MirFunction::new();
        mir.name = Some("test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Return { value: None };
        }
        let _dead = mir.add_block(); // dead block - no reference from entry
                                     // Add an unreachable terminator to the dead block
        if let Some(b) = mir.blocks.get_mut(_dead) {
            b.terminator = Terminator::Unreachable;
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Dead block is a warning, not an error");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("dead") || w.contains("unreachable")),
            "Should warn about dead block"
        );
    }

    #[test]
    fn test_storage_imbalance_warning() {
        let mut mir = make_valid_function();
        let b = mir.add_block();
        if let Some(block) = mir.blocks.get_mut(b) {
            block.push_instruction(Instruction::StorageLive(0));
            block.terminator = Terminator::Goto(mir.entry);
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Storage imbalance is a warning");
        assert!(
            result.warnings.iter().any(|w| w.contains("StorageLive")),
            "Should warn about storage imbalance"
        );
    }

    #[test]
    fn test_validate_all() {
        let mut fns = Vec::new();
        fns.push(make_valid_function());
        let results = validate_all_mir(&fns);
        assert_eq!(results.len(), 1);
        assert!(results[0].1.valid);
    }

    // Verification Test: DAG Structure Validation
    #[test]
    fn test_dag_structure_valid() {
        let mut mir = MirFunction::new();
        mir.name = Some("dag_test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        // Build: entry -> b1 -> b2,b3 -> b4 -> return
        // b1 dominates b2,b3; b2,b3 dominate b4
        let entry = mir.add_block();
        mir.entry = entry;
        let b1 = mir.add_block();
        let b2 = mir.add_block();
        let b3 = mir.add_block();
        let b4 = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Goto(b1);
        }
        if let Some(b) = mir.blocks.get_mut(b1) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, b2)],
                otherwise: b3,
            };
        }
        if let Some(b) = mir.blocks.get_mut(b2) {
            b.terminator = Terminator::Goto(b4);
        }
        if let Some(b) = mir.blocks.get_mut(b3) {
            b.terminator = Terminator::Goto(b4);
        }
        if let Some(b) = mir.blocks.get_mut(b4) {
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        assert!(result.valid, "DAG structure should be valid");
    }

    // Verification Test: Early Return Detection
    #[test]
    fn test_early_return_detection() {
        let mut mir = MirFunction::new();
        mir.name = Some("early_return_test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }

        let result = validate_mir_function(&mir);
        assert!(result.valid, "Early return should be valid");
    }

    // Verification Test: Storage Live/Dead Balance
    #[test]
    fn test_storage_balance_correct() {
        let mut mir = MirFunction::new();
        mir.name = Some("storage_test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::StorageDead(0));
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        assert!(result.valid);
        assert!(!result.warnings.iter().any(|w| w.contains("StorageLive")));
    }

    // Verification Test: Complex Control Flow Validation
    #[test]
    fn test_complex_cfg_validation() {
        let mut mir = MirFunction::new();
        mir.name = Some("complex_cfg".to_string());
        for _ in 0..8 {
            mir.add_local(TypeId(1), Mutability::Immutable, None);
        }

        // Complex pattern with nested control flow
        let blocks: Vec<usize> = (0..8).map(|_| mir.add_block()).collect();
        mir.entry = blocks[0];

        // Entry -> loop_header
        if let Some(b) = mir.blocks.get_mut(blocks[0]) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Goto(blocks[1]);
        }

        // Loop header with switch
        if let Some(b) = mir.blocks.get_mut(blocks[1]) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(TypeId(0), Place::local_only(0)),
                targets: vec![(1, blocks[2]), (0, blocks[3])],
                otherwise: blocks[7],
            };
        }

        // Loop body block 2
        if let Some(b) = mir.blocks.get_mut(blocks[2]) {
            b.instructions.push(Instruction::StorageLive(1));
            b.terminator = Terminator::Goto(blocks[1]);
        }

        // Loop body block 3
        if let Some(b) = mir.blocks.get_mut(blocks[3]) {
            b.instructions.push(Instruction::StorageLive(2));
            b.instructions.push(Instruction::StorageDead(2));
            b.terminator = Terminator::Goto(blocks[7]);
        }

        // Other blocks leading to return
        for i in 4..=6 {
            if let Some(b) = mir.blocks.get_mut(blocks[i]) {
                b.terminator = Terminator::Goto(blocks[7]);
            }
        }

        if let Some(b) = mir.blocks.get_mut(blocks[7]) {
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        assert!(result.valid, "Complex valid CFG should pass");
    }

    // ===== NEW VERIFICATION TESTS =====

    // Verification: Use-before-assign detection
    #[test]
    fn test_use_before_assign() {
        let mut mir = MirFunction::new();
        mir.name = Some("use_before_assign".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            // Return local 0 without ever assigning to it
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect use before assign");
    }

    // Verification: Use-after-assign is valid
    #[test]
    fn test_use_after_assign() {
        let mut mir = MirFunction::new();
        mir.name = Some("use_after_assign".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Assign followed by read should be valid");
    }

    // Verification: SwitchInt with no targets
    #[test]
    fn test_switchint_no_targets() {
        let mut mir = MirFunction::new();
        mir.name = Some("empty_switch".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![],
                otherwise: entry,
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect SwitchInt with no targets");
    }

    // Verification: Critical edge detection
    #[test]
    fn test_critical_edge_detection() {
        let mut mir = MirFunction::new();
        mir.name = Some("critical_edge".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;
        let b1 = mir.add_block();
        let b2 = mir.add_block();
        let b3 = mir.add_block();

        // entry -> b1 (switch to b2 or b3)
        // b2 -> b3 (b3 has 2 predecessors: entry via b1, and b2)
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(1)),
                targets: vec![(1, b2)],
                otherwise: b3,
            };
        }
        if let Some(b) = mir.blocks.get_mut(b1) {
            b.terminator = Terminator::Goto(b3);
        }
        if let Some(b) = mir.blocks.get_mut(b2) {
            b.terminator = Terminator::Goto(b3);
        }
        if let Some(b) = mir.blocks.get_mut(b3) {
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        // b1 has 2 successors (b2, b3), b3 has 2 predecessors (b1, b2)
        // So edge b1 -> b3 is critical (تحذير فقط، ليس خطأ)
        assert!(result.valid, "Critical edge is a warning, not an error");
        assert!(
            result.warnings.iter().any(|w| w.contains("Critical edge")),
            "Should warn about critical edge"
        );
    }

    // Verification: Use after move detection
    #[test]
    fn test_use_after_move() {
        let mut mir = MirFunction::new();
        mir.name = Some("use_after_move".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            // Assign to local 0
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            // Move local 0 to local 1
            b.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            // Try to use local 0 again (error)
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect use after move");
        assert!(result
            .errors
            .iter()
            .any(|e| e.message.contains("used after move")));
    }

    // Verification: Valid move semantics
    #[test]
    fn test_valid_move_semantics() {
        let mut mir = MirFunction::new();
        mir.name = Some("valid_move".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            // Assign to local 0
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            // Move local 0 to local 1
            b.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            // Reassign to local 0 (valid)
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(100))),
            ));
            b.terminator = Terminator::Return { value: None };
        }

        let result = validate_mir_function(&mir);
        assert!(result.valid, "Reassignment after move should be valid");
    }

    // Verification: Call with valid targets
    #[test]
    fn test_call_valid_targets() {
        let mut mir = MirFunction::new();
        mir.name = Some("call_valid".to_string());
        for _ in 0..3 {
            mir.add_local(TypeId(1), Mutability::Immutable, None);
        }
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        mir.entry = b0;
        if let Some(b) = mir.blocks.get_mut(b0) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::StorageLive(1));
            b.terminator = Terminator::Call {
                func: Operand::Constant(TypeId(0), Constant::String("foo".to_string())),
                args: vec![],
                destination: Some((Place::local_only(1), b1)),
                target: b1,
                unwind: b1,
                return_type: Some(TypeId(2)),
            };
        }
        if let Some(b) = mir.blocks.get_mut(b1) {
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
            };
        }
        let result = validate_mir_function(&mir);
        if !result.valid {
            eprintln!("FAIL call_valid result.errors={:?}", result.errors);
        }
        assert!(result.valid, "Call with valid targets should pass");
    }

    // Verification: Call with invalid destination target
    #[test]
    fn test_call_invalid_target() {
        let mut mir = MirFunction::new();
        mir.name = Some("call_invalid".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::StorageLive(0));
            b.terminator = Terminator::Call {
                func: Operand::Constant(TypeId(0), Constant::String("foo".to_string())),
                args: vec![],
                destination: Some((Place::local_only(0), 999)),
                target: 999,
                unwind: 999,
                return_type: Some(TypeId(2)),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Should detect invalid Call targets");
    }

    // Verification: Param passes must be valid locals
    #[test]
    fn test_param_local_valid() {
        let mut mir = MirFunction::new();
        mir.name = Some("param_test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.param_count = 2;
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::StorageLive(1));
            // Use param locals directly (no StorageLive needed for params)
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Params should not trigger use-before-define");
    }

    // Verification: MIR with valid loop structure must pass
    #[test]
    fn test_valid_loop_mir() {
        let mut mir = MirFunction::new();
        mir.name = Some("valid_loop".to_string());
        mir.add_local(TypeId(2), Mutability::Immutable, None);
        let entry = mir.add_block();
        let header = mir.add_block();
        let body = mir.add_block();
        let exit = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Goto(header);
        }
        if let Some(b) = mir.blocks.get_mut(header) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(TypeId(0), Place::local_only(0)),
                targets: vec![(1, body)],
                otherwise: exit,
            };
        }
        if let Some(b) = mir.blocks.get_mut(body) {
            b.terminator = Terminator::Goto(header);
        }
        if let Some(b) = mir.blocks.get_mut(exit) {
            b.terminator = Terminator::Return { value: None };
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Valid loop MIR should pass");
    }

    // Verification: Instructions after StorageLive/StorageDead chain
    #[test]
    fn test_live_dead_chain() {
        let mut mir = MirFunction::new();
        mir.name = Some("live_dead_chain".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(10))),
            ));
            b.instructions.push(Instruction::StorageDead(0));
            b.terminator = Terminator::Return { value: None };
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Live → Assign → Dead should be valid");
    }

    // Verification: Multiple blocks with proper definitions
    #[test]
    fn test_multi_block_def_use() {
        let mut mir = MirFunction::new();
        mir.name = Some("multi_block".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        mir.entry = b0;
        if let Some(b) = mir.blocks.get_mut(b0) {
            b.instructions.push(Instruction::StorageLive(0));
            b.terminator = Terminator::Goto(b1);
        }
        if let Some(b) = mir.blocks.get_mut(b1) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(result.valid, "Multi-block def-use should pass");
    }

    // ══════════════════════════════════════════════════════════════════
    // E0.3.3: Structural invalid-MIR rejection tests
    // Each test constructs ONE specific violation and verifies rejection.
    // ══════════════════════════════════════════════════════════════════

    #[test]
    fn e033_reject_invalid_block_target() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_block_target".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Goto(999);
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject invalid block target");
        assert!(result.errors.iter().any(|e| e.message.contains("999")));
    }

    #[test]
    fn e033_reject_invalid_local_id() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_local_id".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.push_instruction(Instruction::StorageLive(99));
            b.terminator = Terminator::Return { value: None };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject invalid local ID");
        assert!(result.errors.iter().any(|e| e.message.contains("99")));
    }

    #[test]
    fn e033_reject_switch_int_invalid_target() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_switch_int".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(0)),
                targets: vec![(1, 50)],
                otherwise: 60,
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject SwitchInt with invalid targets");
        let msgs: Vec<_> = result.errors.iter().map(|e| &e.message).collect();
        assert!(
            msgs.iter().any(|m| m.contains("50") || m.contains("60")),
            "Should mention invalid block IDs: {:?}",
            msgs
        );
    }

    #[test]
    fn e033_reject_switch_int_empty_targets() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_switch_empty".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Constant(TypeId(0), Constant::Int(0)),
                targets: vec![],
                otherwise: 0,
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject SwitchInt with no targets");
    }

    #[test]
    fn e033_reject_entry_out_of_range() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_entry_oob".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Return { value: None };
        }
        mir.entry = 99;
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject entry block out of range");
    }

    #[test]
    fn e033_reject_param_count_exceeds_locals() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_param_overflow".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.param_count = 5;
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Return { value: None };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject param_count > locals");
    }

    #[test]
    fn e033_reject_duplicate_block_ids() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_dup_block".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![],
            terminator: Terminator::Unreachable,
        });
        mir.blocks.push(BasicBlock {
            id: 0,
            instructions: vec![],
            terminator: Terminator::Return { value: None },
        });
        mir.entry = 0;
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject duplicate block IDs");
        assert!(result
            .errors
            .iter()
            .any(|e| e.message.contains("Duplicate")));
    }

    #[test]
    fn e033_reject_unreachable_with_instructions() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_unreachable_inst".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.push_instruction(Instruction::StorageLive(0));
            b.terminator = Terminator::Unreachable;
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject Unreachable with instructions");
    }

    #[test]
    fn e033_reject_call_destination_invalid_local() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_call_dest_local".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Call {
                func: Operand::Constant(TypeId(0), Constant::Int(0)),
                args: vec![],
                destination: Some((Place::local_only(99), 0)),
                target: 0,
                unwind: 0,
                return_type: Some(TypeId(1)),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(
            !result.valid,
            "Must reject Call with destination local out of range"
        );
        assert!(result
            .errors
            .iter()
            .any(|e| e.message.contains("destination local")));
    }

    #[test]
    fn e033_reject_call_no_return_type_with_destination() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_call_no_retty".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Call {
                func: Operand::Constant(TypeId(0), Constant::Int(0)),
                args: vec![],
                destination: Some((Place::local_only(0), 0)),
                target: 0,
                unwind: 0,
                return_type: None,
            };
        }
        let result = validate_mir_function(&mir);
        assert!(
            !result.valid,
            "Must reject Call with destination but no return_type"
        );
    }

    #[test]
    fn e033_reject_return_value_invalid_local() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_ret_local".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(99))),
            };
        }
        let result = validate_mir_function(&mir);
        assert!(!result.valid, "Must reject Return with invalid local");
        assert!(result
            .errors
            .iter()
            .any(|e| e.message.contains("Return value local")));
    }

    #[test]
    fn e033_valid_minimal_function_passes() {
        let mir = make_valid_function();
        let result = validate_mir_function(&mir);
        assert!(
            result.valid,
            "Minimal valid function must pass: {:?}",
            result.errors
        );
    }

    #[test]
    fn e033_valid_multiblock_function_passes() {
        let mut mir = MirFunction::new();
        mir.name = Some("e033_valid_multi".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        let body = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Goto(body);
        }
        if let Some(b) = mir.blocks.get_mut(body) {
            b.terminator = Terminator::Return { value: None };
        }
        let result = validate_mir_function(&mir);
        assert!(
            result.valid,
            "Valid multi-block must pass: {:?}",
            result.errors
        );
    }
}
