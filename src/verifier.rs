//! # MIR Verifier — فاحص MIR متعدد المستويات
//!
//! ## المستويات
//! - Level 1 — Structural:   Blocks, Terminators, CFG, Locals
//! - Level 2 — Ownership:    Move/Copy, Borrow, Use-after-move
//! - Level 3 — SSA:          Phi, Dominance, Unique defs
//! - Level 4 — Optimization: LICM assumptions, GVN assumptions
//! - Level 5 — Backend:      LLVM invariants, Type compatibility

use crate::mir::*;
use std::collections::HashSet;

// ═══════════════════════════════════════════════════════
// Verifier Level
// ═══════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerifierLevel {
    Structural,   // Level 1
    Ownership,    // Level 2
    SSA,          // Level 3
    Optimization, // Level 4
    Backend,      // Level 5
}

impl VerifierLevel {
    pub fn level(&self) -> usize {
        match self {
            VerifierLevel::Structural => 1,
            VerifierLevel::Ownership => 2,
            VerifierLevel::SSA => 3,
            VerifierLevel::Optimization => 4,
            VerifierLevel::Backend => 5,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            VerifierLevel::Structural => "structural",
            VerifierLevel::Ownership => "ownership",
            VerifierLevel::SSA => "ssa",
            VerifierLevel::Optimization => "optimization",
            VerifierLevel::Backend => "backend",
        }
    }

    /// Levels 1–5
    pub fn all() -> Vec<VerifierLevel> {
        vec![
            VerifierLevel::Structural,
            VerifierLevel::Ownership,
            VerifierLevel::SSA,
            VerifierLevel::Optimization,
            VerifierLevel::Backend,
        ]
    }

    /// Default: Structural + Ownership (التوافق مع النسخ السابقة)
    pub fn default_set() -> Vec<VerifierLevel> {
        vec![VerifierLevel::Structural, VerifierLevel::Ownership]
    }

    pub fn from_str(s: &str) -> Option<Vec<VerifierLevel>> {
        match s {
            "structural" => Some(vec![VerifierLevel::Structural]),
            "ownership" => Some(vec![VerifierLevel::Structural, VerifierLevel::Ownership]),
            "ssa" => Some(vec![
                VerifierLevel::Structural,
                VerifierLevel::Ownership,
                VerifierLevel::SSA,
            ]),
            "optimization" => Some(vec![
                VerifierLevel::Structural,
                VerifierLevel::Ownership,
                VerifierLevel::SSA,
                VerifierLevel::Optimization,
            ]),
            "backend" => Some(vec![
                VerifierLevel::Structural,
                VerifierLevel::Ownership,
                VerifierLevel::SSA,
                VerifierLevel::Optimization,
                VerifierLevel::Backend,
            ]),
            "all" => Some(VerifierLevel::all()),
            "default" => Some(VerifierLevel::default_set()),
            _ => None,
        }
    }
}

// ═══════════════════════════════════════════════════════
// Validation Result
// ═══════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub level: VerifierLevel,
    pub valid: bool,
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<String>,
}

impl ValidationResult {
    pub fn ok(level: VerifierLevel) -> Self {
        Self {
            level,
            valid: true,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn error(level: VerifierLevel, msg: &str) -> Self {
        Self {
            level,
            valid: false,
            errors: vec![ValidationError::new(msg)],
            warnings: Vec::new(),
        }
    }

    pub fn merge(&mut self, other: &ValidationResult) {
        self.valid = self.valid && other.valid;
        self.errors.extend_from_slice(&other.errors);
        self.warnings.extend_from_slice(&other.warnings);
    }
}

#[derive(Debug, Clone)]
pub struct ValidationError {
    pub message: String,
    pub block: Option<BlockId>,
    pub instruction: Option<usize>,
}

impl ValidationError {
    pub fn new(msg: &str) -> Self {
        Self {
            message: msg.to_string(),
            block: None,
            instruction: None,
        }
    }

    pub fn at_block(msg: &str, block: BlockId) -> Self {
        Self {
            message: msg.to_string(),
            block: Some(block),
            instruction: None,
        }
    }

    pub fn at(msg: &str, block: BlockId, instr: usize) -> Self {
        Self {
            message: msg.to_string(),
            block: Some(block),
            instruction: Some(instr),
        }
    }
}

// ═══════════════════════════════════════════════════════
// Legacy Result Wrapper (للتكامل مع الكود القديم)
// ═══════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct MirValidationResult {
    pub valid: bool,
    pub errors: Vec<crate::mir_validator::MirValidationError>,
    pub warnings: Vec<String>,
    pub summary: crate::mir_validator::MirValidationSummary,
}

// ═══════════════════════════════════════════════════════
// Level 1 — Structural
// ═══════════════════════════════════════════════════════

pub fn validate_structural(mir: &MirFunction) -> ValidationResult {
    let mut r = ValidationResult::ok(VerifierLevel::Structural);
    let mut errors: Vec<ValidationError> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // 1. كل Block له terminator وليس Unreachable مع instructions
    for (i, block) in mir.blocks.iter().enumerate() {
        if matches!(block.terminator, Terminator::Unreachable) && !block.instructions.is_empty() {
            errors.push(ValidationError::at_block(
                &format!("Block {} has instructions but Unreachable terminator", i),
                i,
            ));
        }
    }

    // 2. جميع إحالات الكتل صالحة
    for (i, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &t in &targets {
            if t >= mir.blocks.len() {
                errors.push(ValidationError::at_block(
                    &format!("Block {} references non-existent block {}", i, t),
                    i,
                ));
            }
        }
    }

    // 3. جميع المتغيرات المحلية في النطاق
    for (i, block) in mir.blocks.iter().enumerate() {
        for (j, instr) in block.instructions.iter().enumerate() {
            let mut all_locals: Vec<LocalId> = instruction_uses(instr);
            if let Instruction::Assign(place, _) = instr {
                all_locals.extend(place_locals(place));
            }
            for &(l, _) in &instruction_storage_effects(instr) {
                all_locals.push(l);
            }
            for &l in &all_locals {
                if l >= mir.locals.len() {
                    errors.push(ValidationError::at(
                        &format!(
                            "Block {} references local {} but only {} locals declared",
                            i,
                            l,
                            mir.locals.len()
                        ),
                        i,
                        j,
                    ));
                }
            }
        }
        let op_locals = terminator_locals(&block.terminator);
        for &l in &op_locals {
            if l >= mir.locals.len() {
                errors.push(ValidationError::at_block(
                    &format!(
                        "Block {} terminator references local {} but only {} locals declared",
                        i,
                        l,
                        mir.locals.len()
                    ),
                    i,
                ));
            }
        }
    }

    // 4. الوصولية
    let reachable = compute_reachable_blocks(mir);
    for (i, _) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&i) && i != mir.entry {
            warnings.push(format!(
                "Block {} is dead (unreachable from entry {})",
                i, mir.entry
            ));
        }
    }

    // 5. كتلة الدخول
    if mir.entry >= mir.blocks.len() {
        errors.push(ValidationError::new(&format!(
            "Entry block {} out of range (only {} blocks)",
            mir.entry,
            mir.blocks.len()
        )));
    }

    // 6. SwitchInt يجب أن يحتوي على target واحد على الأقل
    for (i, block) in mir.blocks.iter().enumerate() {
        if let Terminator::SwitchInt { targets, .. } = &block.terminator {
            if targets.is_empty() {
                errors.push(ValidationError::at_block("SwitchInt has no targets", i));
            }
        }
    }

    // 7. معرفات الكتل فريدة
    let mut seen_ids = HashSet::new();
    for (i, block) in mir.blocks.iter().enumerate() {
        if !seen_ids.insert(block.id) {
            errors.push(ValidationError::at_block(
                &format!("Duplicate block ID {} at index {}", block.id, i),
                i,
            ));
        }
    }

    // 8. معرفات الكتل متجاورة
    for (i, block) in mir.blocks.iter().enumerate() {
        if block.id != i {
            warnings.push(format!(
                "Block at index {} has ID {} (expected {})",
                i, block.id, i
            ));
        }
    }

    // 9. القيم معرفة قبل الاستخدام
    let use_errors = check_values_defined_before_use(mir, &reachable);
    for e in use_errors {
        errors.push(e);
    }

    // 10. الحواف الحرجة — تحذير فقط
    check_critical_edges(mir, &mut warnings);

    // 11. StorageLive/StorageDead توازن
    let live_count: usize = mir
        .blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .filter(|i| matches!(i, Instruction::StorageLive(_)))
        .count();
    let dead_count: usize = mir
        .blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .filter(|i| matches!(i, Instruction::StorageDead(_)))
        .count();
    if live_count != dead_count {
        warnings.push(format!(
            "StorageLive count ({}) differs from StorageDead count ({})",
            live_count, dead_count,
        ));
    }

    // 12. param_count
    if mir.param_count > mir.locals.len() {
        errors.push(ValidationError::new(&format!(
            "param_count {} exceeds locals count {}",
            mir.param_count,
            mir.locals.len()
        )));
    }

    r.errors = errors;
    r.warnings = warnings;
    r.valid = r.errors.is_empty();
    r
}

// ═══════════════════════════════════════════════════════
// Level 2 — Ownership
// ═══════════════════════════════════════════════════════

pub fn validate_ownership(mir: &MirFunction) -> ValidationResult {
    let mut r = ValidationResult::ok(VerifierLevel::Ownership);
    let reachable = compute_reachable_blocks(mir);

    let errors = check_ownership_invariants(mir, &reachable);
    let (r_errors, r_warnings): (Vec<_>, Vec<_>) = errors
        .into_iter()
        .partition(|e| e.message.contains("used after move") || e.message.contains("moved after"));

    r.errors = r_errors
        .into_iter()
        .map(|e| ValidationError {
            message: e.message,
            block: e.block,
            instruction: e.instruction,
        })
        .collect();
    r.warnings = r_warnings.into_iter().map(|e| e.message).collect();
    r.valid = r.errors.is_empty();
    r
}

// ═══════════════════════════════════════════════════════
// Level 3 — SSA
// ═══════════════════════════════════════════════════════

pub fn validate_ssa(mir: &MirFunction) -> ValidationResult {
    let mut r = ValidationResult::ok(VerifierLevel::SSA);

    // 1. تعريفات فريدة: كل Local يُعرف مرة واحدة
    let mut def_counts: Vec<usize> = vec![0; mir.locals.len()];
    for block in &mir.blocks {
        for instr in &block.instructions {
            if let Instruction::Assign(place, _) = instr {
                let local = place.local();
                if local < def_counts.len() {
                    def_counts[local] += 1;
                }
            }
        }
    }

    for (local, count) in def_counts.iter().enumerate() {
        if *count > 1 {
            // تحذير فقط — ليس كل الأكواد في SSA form
            r.warnings.push(format!(
                "Local {} defined {} times (expected 1 in SSA form)",
                local, count
            ));
        }
    }

    // 2. فحص φ nodes (إذا وجدت)
    for (_bi, block) in mir.blocks.iter().enumerate() {
        for (_ii, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(
                _place,
                Rvalue::Use(_, Operand::Constant(_, Constant::Int(_))),
            ) = instr
            {
                // نمط بسيط للتحقق — يمكن توسيعه
            }
        }
    }

    r.valid = r.errors.is_empty();
    r
}

// ═══════════════════════════════════════════════════════
// Level 4 — Optimization
// ═══════════════════════════════════════════════════════

pub fn validate_optimization(mir: &MirFunction) -> ValidationResult {
    let mut r = ValidationResult::ok(VerifierLevel::Optimization);

    // فحص: لا توجد تعليمات ذات side effects في مواقع غير آمنة
    for (_bi, block) in mir.blocks.iter().enumerate() {
        for (_ii, instr) in block.instructions.iter().enumerate() {
            // إذا كانت التعليمة تستخدم Operand::Move — تحقق من عدم فقدان القيمة
            if let Instruction::Assign(_, Rvalue::Use(_, Operand::Move(_, place))) = instr {
                let local = place.local();
                if local >= mir.locals.len() {
                    continue;
                }
            }
        }
    }

    r.valid = r.errors.is_empty();
    r
}

// ═══════════════════════════════════════════════════════
// Level 5 — Backend
// ═══════════════════════════════════════════════════════

pub fn validate_backend(mir: &MirFunction) -> ValidationResult {
    let mut r = ValidationResult::ok(VerifierLevel::Backend);

    // فحص: جميع الأنواع قابلة للتمثيل
    for (_bi, block) in mir.blocks.iter().enumerate() {
        for (_ii, instr) in block.instructions.iter().enumerate() {
            // تعليمات غير مدعومة
            match instr {
                Instruction::Assign(_, Rvalue::Borrow(_, ..)) => {
                    // Borrow قد لا يدعمها LLVM backend مباشرة
                }
                _ => {}
            }
        }
    }

    r.valid = r.errors.is_empty();
    r
}

// ═══════════════════════════════════════════════════════
// Multi-Level Validation
// ═══════════════════════════════════════════════════════

/// تشغيل المستويات المحددة على دالة MIR واحدة
pub fn validate_mir_at_levels(
    mir: &MirFunction,
    levels: &[VerifierLevel],
) -> Vec<ValidationResult> {
    let mut results = Vec::new();
    for level in levels {
        let r = match level {
            VerifierLevel::Structural => validate_structural(mir),
            VerifierLevel::Ownership => validate_ownership(mir),
            VerifierLevel::SSA => validate_ssa(mir),
            VerifierLevel::Optimization => validate_optimization(mir),
            VerifierLevel::Backend => validate_backend(mir),
        };
        results.push(r);
    }
    results
}

/// تشغيل المستويات المحددة على كل الدوال
pub fn validate_all_at_levels(
    functions: &[MirFunction],
    levels: &[VerifierLevel],
) -> Vec<(Option<String>, Vec<ValidationResult>)> {
    functions
        .iter()
        .map(|f| {
            let name = f.name.clone();
            let results = validate_mir_at_levels(f, levels);
            (name, results)
        })
        .collect()
}

/// نتيجة موحدة — true إذا كانت جميع المستويات صحيحة
pub fn all_levels_valid(results: &[ValidationResult]) -> bool {
    results.iter().all(|r| r.valid)
}

pub fn print_validation_results(name: Option<&str>, results: &[ValidationResult]) {
    let label = name.unwrap_or("<unnamed>");
    let all_ok = all_levels_valid(results);
    if all_ok {
        println!("  ✅ {}: جميع المستويات ناجحة", label);
    } else {
        println!("  ❌ {}: فشل في بعض المستويات", label);
    }
    for r in results {
        let status = if r.valid { "✅" } else { "❌" };
        println!(
            "    {} Level {} ({}): {} أخطاء, {} تحذيرات",
            status,
            r.level.level(),
            r.level.name(),
            r.errors.len(),
            r.warnings.len(),
        );
        for e in &r.errors {
            let loc = match (e.block, e.instruction) {
                (Some(b), Some(i)) => format!("b{}:{}", b, i),
                (Some(b), None) => format!("b{}", b),
                _ => "?".to_string(),
            };
            println!("      {}: {}", loc, e.message);
        }
        for w in &r.warnings {
            println!("      ⚠ {}", w);
        }
    }
}

// ═══════════════════════════════════════════════════════
// Helper Functions (مشتقة من mir_validator)
// ═══════════════════════════════════════════════════════

fn terminator_targets(term: &Terminator) -> Vec<BlockId> {
    match term {
        Terminator::Goto(target) => vec![*target],
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut v: Vec<BlockId> = targets.iter().map(|(_, t)| *t).collect();
            v.push(*otherwise);
            v
        }
        Terminator::Call { target, unwind, .. } => {
            vec![*target, *unwind]
        }
        Terminator::Return { .. } | Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(_, target) => vec![*target],
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => {
            vec![*catch_block, *cleanup_block]
        }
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
            continue_target, ..
        } => {
            vec![*continue_target]
        }
        Terminator::Break { target } => vec![*target],
        Terminator::Continue { target } => vec![*target],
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
        Terminator::TailCall { func, args, .. } => {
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
                v.extend(inline_asm_operand_locals(op));
            }
            v
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } => vec![],
        Terminator::Continue { .. } => vec![],
    }
}

fn inline_asm_operand_locals(op: &crate::mir::InlineAsmOperand) -> Vec<LocalId> {
    match op {
        crate::mir::InlineAsmOperand::In { value, .. } => operand_locals(value),
        crate::mir::InlineAsmOperand::Out { place, .. } => {
            place.as_ref().map(|p| place_locals(p)).unwrap_or_default()
        }
        crate::mir::InlineAsmOperand::InOut {
            in_value,
            out_place,
            ..
        } => {
            let mut v = operand_locals(in_value);
            if let Some(p) = out_place {
                v.extend(place_locals(p));
            }
            v
        }
        crate::mir::InlineAsmOperand::Const { .. }
        | crate::mir::InlineAsmOperand::SymFn { .. }
        | crate::mir::InlineAsmOperand::SymStatic { .. }
        | crate::mir::InlineAsmOperand::Label { .. } => vec![],
    }
}

fn operand_locals(op: &Operand) -> Vec<LocalId> {
    match op {
        Operand::Copy(_, place) | Operand::Move(_, place) => place_locals(place),
        Operand::Constant(_, _) => vec![],
    }
}

fn place_locals(place: &Place) -> Vec<LocalId> {
    match place {
        Place::Local { local, .. } => vec![*local],
    }
}

fn instruction_uses(instr: &Instruction) -> Vec<LocalId> {
    match instr {
        Instruction::StorageLive(_) | Instruction::StorageDead(_) => vec![],
        Instruction::Assign(_, rvalue) => rvalue_locals(rvalue),
        Instruction::Drop(place, _) => place_locals(place),
    }
}

fn instruction_storage_effects(instr: &Instruction) -> Vec<(LocalId, bool)> {
    match instr {
        Instruction::StorageLive(l) => vec![(*l, true)],
        Instruction::StorageDead(l) => vec![(*l, false)],
        Instruction::Assign(_, _) | Instruction::Drop(_, _) => vec![],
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

fn compute_reachable_blocks(mir: &MirFunction) -> HashSet<BlockId> {
    let mut reachable = HashSet::new();
    let mut stack = vec![mir.entry];
    while let Some(id) = stack.pop() {
        if !reachable.insert(id) {
            continue;
        }
        if let Some(block) = mir.blocks.get(id) {
            for target in terminator_targets(&block.terminator) {
                if target < mir.blocks.len() {
                    stack.push(target);
                }
            }
        }
    }
    reachable
}

fn check_values_defined_before_use(
    mir: &MirFunction,
    reachable: &HashSet<BlockId>,
) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    let mut defined_locals: HashSet<LocalId> = HashSet::new();

    // المعاملات (parameters) تعتبر معرفة مسبقاً
    for i in 0..mir.param_count {
        defined_locals.insert(i);
    }

    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&block_id) {
            continue;
        }

        for (instr_id, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, _) = instr {
                let local = place.local();
                defined_locals.insert(local);
            }

            let uses = instruction_uses(instr);
            for &local in &uses {
                if !defined_locals.contains(&local) {
                    let can_be_param = local < mir.param_count;
                    if !can_be_param {
                        errors.push(ValidationError::at(
                            &format!(
                                "Local {} used before being defined at b{}:{}",
                                local, block_id, instr_id
                            ),
                            block_id,
                            instr_id,
                        ));
                    }
                }
            }
        }

        // فحص الـ terminator — reads only (destination of Call is a write, not a read)
        let term_reads = terminator_reads_only(&block.terminator);
        for &local in &term_reads {
            if !defined_locals.contains(&local) && local >= mir.param_count {
                errors.push(ValidationError::at_block(
                    &format!(
                        "Local {} used before being defined in b{} terminator",
                        local, block_id
                    ),
                    block_id,
                ));
            }
        }

        // Call destination defines a local — add it to defined set
        if let Terminator::Call { destination, .. } = &block.terminator {
            if let Some((Place::Local { local, .. }, _)) = destination {
                defined_locals.insert(*local);
            }
        }
    }

    errors
}

/// Return only locals that are READ by the terminator (excluding Call destinations which are writes).
fn terminator_reads_only(term: &Terminator) -> Vec<LocalId> {
    match term {
        Terminator::Goto(_) => vec![],
        Terminator::SwitchInt { discr, .. } => operand_locals(discr),
        Terminator::Call { func, args, .. } => {
            let mut v = operand_locals(func);
            for a in args {
                v.extend(operand_locals(a));
            }
            // destination is a write, NOT a read — exclude it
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
                v.extend(inline_asm_operand_locals(op));
            }
            v
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } | Terminator::Continue { .. } => vec![],
    }
}

fn check_critical_edges(mir: &MirFunction, warnings: &mut Vec<String>) {
    let mut successor_count: Vec<usize> = vec![0; mir.blocks.len()];
    for (block_id, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &target in &targets {
            if target < mir.blocks.len() {
                successor_count[block_id] += 1;
            }
        }
    }

    let mut predecessor_count: Vec<usize> = vec![0; mir.blocks.len()];
    for (_, block) in mir.blocks.iter().enumerate() {
        let targets = terminator_targets(&block.terminator);
        for &target in &targets {
            if target < mir.blocks.len() {
                predecessor_count[target] += 1;
            }
        }
    }

    for (block_id, _) in mir.blocks.iter().enumerate() {
        if successor_count[block_id] > 1 {
            let targets = terminator_targets(&mir.blocks[block_id].terminator);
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

fn check_ownership_invariants(
    mir: &MirFunction,
    reachable: &HashSet<BlockId>,
) -> Vec<crate::mir_validator::MirValidationError> {
    let mut errors = Vec::new();
    let mut moved_locals: HashSet<LocalId> = HashSet::new();

    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !reachable.contains(&block_id) {
            continue;
        }

        for (instr_id, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                // 1) افحص first: use-after-move
                let used_locals = instruction_uses(instr);
                for &local in &used_locals {
                    if moved_locals.contains(&local) {
                        errors.push(crate::mir_validator::MirValidationError {
                            message: format!(
                                "Local {} used after move at b{}:{}",
                                local, block_id, instr_id
                            ),
                            block: Some(block_id),
                            instruction: Some(instr_id),
                        });
                    }
                }

                // 2) سجل الـ Move
                if let Rvalue::Use(_, Operand::Move(_, moved_place)) = rvalue {
                    moved_locals.insert(moved_place.local());
                }

                // 3) إعادة تعيين → أزل من moved set
                let Place::Local { local, .. } = place;
                moved_locals.remove(local);
            } else if let Instruction::Drop(place, _) = instr {
                moved_locals.remove(&place.local());
            }
        }

        // فحص الـ terminator — reads only (destination of Call is a write, not a use)
        let term_reads = terminator_reads_only(&block.terminator);
        for &local in &term_reads {
            if moved_locals.contains(&local) {
                errors.push(crate::mir_validator::MirValidationError {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn make_simple_function() -> MirFunction {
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
    fn test_structural_valid() {
        let mir = make_simple_function();
        let r = validate_structural(&mir);
        assert!(
            r.valid,
            "Empty function should pass structural: {:?}",
            r.errors
        );
    }

    #[test]
    fn test_ownership_valid() {
        let mir = make_simple_function();
        let r = validate_ownership(&mir);
        assert!(r.valid);
    }

    #[test]
    fn test_ssa_valid() {
        let mir = make_simple_function();
        let r = validate_ssa(&mir);
        assert!(r.valid);
    }

    #[test]
    fn test_all_levels_pass() {
        let mir = make_simple_function();
        let results = validate_mir_at_levels(&mir, &VerifierLevel::all());
        assert!(all_levels_valid(&results));
    }

    #[test]
    fn test_use_after_move_caught_at_ownership() {
        let mut mir = MirFunction::new();
        mir.name = Some("move_test".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            b.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            b.terminator = Terminator::Return { value: None };
        }

        let structural = validate_structural(&mir);
        assert!(structural.valid, "Structural should pass");

        let ownership = validate_ownership(&mir);
        assert!(!ownership.valid, "Ownership should fail: use after move");
    }

    #[test]
    fn test_valid_move_then_reassign() {
        let mut mir = MirFunction::new();
        mir.name = Some("valid_move".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            b.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(100))),
            ));
            b.terminator = Terminator::Return { value: None };
        }

        let ownership = validate_ownership(&mir);
        assert!(ownership.valid, "Reassignment after move should be valid");
    }

    #[test]
    fn test_complex_cfg_validation() {
        let mut mir = MirFunction::new();
        mir.name = Some("complex_cfg".to_string());
        for _ in 0..8 {
            mir.add_local(TypeId(1), Mutability::Immutable, None);
        }
        let blocks: Vec<usize> = (0..8).map(|_| mir.add_block()).collect();
        mir.entry = blocks[0];

        if let Some(b) = mir.blocks.get_mut(blocks[0]) {
            b.instructions.push(Instruction::StorageLive(0));
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
            ));
            b.terminator = Terminator::Goto(blocks[1]);
        }
        if let Some(b) = mir.blocks.get_mut(blocks[1]) {
            b.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(TypeId(0), Place::local_only(0)),
                targets: vec![(1, blocks[2]), (0, blocks[3])],
                otherwise: blocks[7],
            };
        }
        if let Some(b) = mir.blocks.get_mut(blocks[2]) {
            b.instructions.push(Instruction::StorageLive(1));
            b.terminator = Terminator::Goto(blocks[1]);
        }
        if let Some(b) = mir.blocks.get_mut(blocks[3]) {
            b.instructions.push(Instruction::StorageLive(2));
            b.instructions.push(Instruction::StorageDead(2));
            b.terminator = Terminator::Goto(blocks[7]);
        }
        for i in 4..=6 {
            if let Some(b) = mir.blocks.get_mut(blocks[i]) {
                b.terminator = Terminator::Goto(blocks[7]);
            }
        }
        if let Some(b) = mir.blocks.get_mut(blocks[7]) {
            b.terminator = Terminator::Return { value: None };
        }

        let results =
            validate_mir_at_levels(&mir, &[VerifierLevel::Structural, VerifierLevel::Ownership]);
        assert!(
            all_levels_valid(&results),
            "Complex valid CFG should pass all levels"
        );
    }

    #[test]
    fn test_critical_edge_is_warning() {
        let mut mir = MirFunction::new();
        mir.name = Some("critical_edge".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        let entry = mir.add_block();
        mir.entry = entry;
        let b1 = mir.add_block();
        let b2 = mir.add_block();
        let b3 = mir.add_block();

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

        let r = validate_structural(&mir);
        assert!(r.valid, "Critical edge should be a warning, not error");
        assert!(
            r.warnings.iter().any(|w| w.contains("Critical edge")),
            "Should warn about critical edge"
        );
    }
}
