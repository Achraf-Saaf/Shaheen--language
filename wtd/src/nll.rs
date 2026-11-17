//! NLL (Non-Lexical Lifetimes) Analyzer Module
//! This module provides advanced NLL analysis for MIR.
//! Unlike lexical lifetimes (where borrow ends at scope exit), NLL allows
//! borrows to end at their last use, enabling more mutations.
//! ## نظام الملكية الكامل (Complete Ownership System):
//! - Move Validation: منع استخدام القيم المنقولة
//! - Borrow Checking: التحقق من صحة التعليقات
//! - Lifetime Analysis: تحليل فترات الحياة
use crate::mir::{TypeId, *};
use crate::polonius::{FactDatabase, PoloniusEngine};
use crate::semantic::ShahinType;
use std::collections::{HashMap, HashSet};
/// Enhanced NLL Analyzer with last-use tracking
pub struct NllAnalyzer {
    /// Map from borrow ID to its end location
    borrow_ends: HashMap<BorrowId, Location>,
    /// Map from local ID to its last use location
    last_use: HashMap<LocalId, Location>,
    /// Map from local ID to where it's dead (no further uses)
    dead_after: HashMap<LocalId, Location>,
    /// Map from local ID to where it was moved
    moved_at: HashMap<LocalId, Location>,
    /// Map from local ID to its borrows (for borrow checking)
    local_borrows: HashMap<LocalId, Vec<BorrowId>>,
    /// Map from borrow ID to its kind (shared or mutable)
    borrow_kinds: HashMap<BorrowId, BorrowKind>,
    /// Map from local ID to its storage live/dead locations
    storage_live: HashMap<LocalId, Location>,
    storage_dead: HashMap<LocalId, Location>,
    /// CFG-aware liveness at each block exit.
    live_out: Vec<HashSet<LocalId>>,
}

impl NllAnalyzer {
    /// Create a new NLL analyzer
    pub fn new() -> Self {
        Self {
            borrow_ends: HashMap::new(),
            last_use: HashMap::new(),
            dead_after: HashMap::new(),
            moved_at: HashMap::new(),
            local_borrows: HashMap::new(),
            borrow_kinds: HashMap::new(),
            storage_live: HashMap::new(),
            storage_dead: HashMap::new(),
            live_out: Vec::new(),
        }
    }

    /// Analyze a MIR function and compute NLL information
    pub fn analyze(&mut self, mir: &MirFunction, cfg: &ControlFlowGraph) {
        // Reset state
        self.borrow_ends.clear();
        self.last_use.clear();
        self.dead_after.clear();
        self.moved_at.clear();
        self.local_borrows.clear();
        self.borrow_kinds.clear();
        self.storage_live.clear();
        self.storage_dead.clear();
        self.live_out.clear();

        // Step 1: Compute liveness using dataflow analysis
        let (_live_in, live_out) = self.compute_liveness(mir, cfg);
        self.live_out = live_out.clone();

        // Step 2: Find last uses based on liveness
        self.find_last_uses_from_liveness(mir, &live_out);

        // Step 3: Compute when borrows end based on last use
        self.compute_borrow_ends_from_uses(mir);

        // Step 4: Compute dead locations
        self.compute_dead_locations(mir);

        // Step 5: Build borrow tracking maps
        self.build_borrow_tracking(mir);

        // Step 6: Build storage tracking maps
        self.build_storage_tracking(mir);
    }

    /// Compute liveness using fixed-point dataflow analysis
    fn compute_liveness(
        &self,
        mir: &MirFunction,
        cfg: &ControlFlowGraph,
    ) -> (Vec<HashSet<LocalId>>, Vec<HashSet<LocalId>>) {
        let num_blocks = mir.blocks.len();
        let mut gen = vec![HashSet::new(); num_blocks];
        let mut kill = vec![HashSet::new(); num_blocks];

        // Step 1.1: Compute Gen and Kill sets for each block
        for (i, block) in mir.blocks.iter().enumerate() {
            for instr in &block.instructions {
                match instr {
                    Instruction::Assign(place, rvalue) => {
                        let def = place.local();
                        // (F-PROJ-DEF1) A projected store — `س.حقل = قيمة` —
                        // overwrites ONE field. Only a whole-place write kills
                        // the local: treating a field write as a definition of
                        // the whole local ended its live range early, so every
                        // later read of the surviving fields was invisible and
                        // the last-use scheduler placed a whole-local drop in
                        // front of them (measured on `compiler/combined.sha`:
                        // `تقدم` drops the analyser state record between the
                        // field read and the field store that follow it).
                        if place.is_simple() {
                            kill[i].insert(def);
                        }
                        // Uses in rvalue
                        self.collect_rvalue_uses(rvalue, &mut gen[i], &kill[i]);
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
            // Check terminator
            self.collect_terminator_uses(&block.terminator, &mut gen[i], &kill[i]);
        }

        // Step 1.2: Iterative fixed-point solving
        let mut live_in = vec![HashSet::new(); num_blocks];
        let mut live_out = vec![HashSet::new(); num_blocks];
        let mut changed = true;

        while changed {
            changed = false;
            // Iterate backwards for faster convergence in liveness
            for i in (0..num_blocks).rev() {
                let block = &mir.blocks[i];
                // LiveOut[i] = Union(LiveIn[succ] for all succ in successors(i))
                let mut new_live_out = HashSet::new();
                for &succ in cfg.successors(i) {
                    let mut successor_live = live_in[succ].clone();
                    // A call destination becomes initialized only on its
                    // normal-return edge. It is therefore a definition for
                    // liveness on that edge (but not on a distinct unwind
                    // edge). Without this edge kill, a later use of the result
                    // flows backward through its defining call and suppresses
                    // last-use drops for the result's later Copy uses.
                    if let Terminator::Call {
                        destination: Some((place, target)),
                        ..
                    } = &block.terminator
                    {
                        if *target == succ && place.is_simple() {
                            successor_live.remove(&place.local());
                        }
                    }
                    new_live_out.extend(successor_live);
                }

                if new_live_out != live_out[i] {
                    live_out[i] = new_live_out;
                    changed = true;
                }

                // LiveIn[i] = Gen[i] U (LiveOut[i] - Kill[i])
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

        (live_in, live_out)
    }

    fn collect_rvalue_uses(
        &self,
        rvalue: &Rvalue,
        gen: &mut HashSet<LocalId>,
        kill: &HashSet<LocalId>,
    ) {
        match rvalue {
            Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                self.collect_operand_uses(op, gen, kill);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.collect_operand_uses(lhs, gen, kill);
                self.collect_operand_uses(rhs, gen, kill);
            }
            Rvalue::Borrow(_, _, place) => {
                let id = place.local();
                if !kill.contains(&id) {
                    gen.insert(id);
                }
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.collect_operand_uses(object, gen, kill);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.collect_operand_uses(op, gen, kill);
                }
            }
            Rvalue::Dereference(_, place) => {
                // Dereference reads from the place
                let id = place.local();
                if !kill.contains(&id) {
                    gen.insert(id);
                }
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                self.collect_place_uses(receiver, gen, kill);
                self.collect_place_uses(vtable, gen, kill);
                for arg in args {
                    self.collect_operand_uses(arg, gen, kill);
                }
            }
        }
    }

    fn collect_operand_uses(
        &self,
        op: &Operand,
        gen: &mut HashSet<LocalId>,
        kill: &HashSet<LocalId>,
    ) {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
            let id = place.local();
            if !kill.contains(&id) {
                gen.insert(id);
            }
        }
    }

    fn collect_place_uses(
        &self,
        place: &Place,
        gen: &mut HashSet<LocalId>,
        kill: &HashSet<LocalId>,
    ) {
        let id = place.local();
        if !kill.contains(&id) {
            gen.insert(id);
        }
    }

    fn collect_terminator_uses(
        &self,
        term: &Terminator,
        gen: &mut HashSet<LocalId>,
        kill: &HashSet<LocalId>,
    ) {
        match term {
            Terminator::SwitchInt { discr, .. } => {
                self.collect_operand_uses(discr, gen, kill);
            }
            Terminator::Call {
                func,
                args,
                destination,
                ..
            } => {
                self.collect_operand_uses(func, gen, kill);
                for arg in args {
                    self.collect_operand_uses(arg, gen, kill);
                }
                if let Some((place, _)) = destination {
                    // Destination is a def (kill), not a use
                    let _ = place;
                }
            }
            Terminator::Return { value } => {
                if let Some(op) = value {
                    self.collect_operand_uses(op, gen, kill);
                }
            }
            Terminator::Throw { value, .. } => {
                self.collect_operand_uses(value, gen, kill);
            }
            Terminator::Yield { value, .. } => {
                self.collect_operand_uses(value, gen, kill);
            }
            Terminator::TailCall { func, args } => {
                self.collect_operand_uses(func, gen, kill);
                for arg in args {
                    self.collect_operand_uses(arg, gen, kill);
                }
            }
            Terminator::InlineAsm { operands, .. } => {
                for op in operands {
                    match op {
                        crate::mir::InlineAsmOperand::In { value, .. }
                        | crate::mir::InlineAsmOperand::InOut {
                            in_value: value, ..
                        } => {
                            self.collect_operand_uses(value, gen, kill);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    /// Find last use locations by scanning backwards through blocks with liveness info
    fn find_last_uses_from_liveness(&mut self, mir: &MirFunction, live_out: &[HashSet<LocalId>]) {
        for (i, block) in mir.blocks.iter().enumerate() {
            let mut current_live = live_out[i].clone();
            let term_stmt = block.instructions.len();

            // First, process the terminator (backward scan starts here)
            self.track_last_use_in_terminator(&block.terminator, i, term_stmt, &mut current_live);

            // Scan backwards through instructions
            for (j, instr) in block.instructions.iter().enumerate().rev() {
                let location = Location {
                    block: i,
                    statement: j,
                };

                self.track_last_use_in_instr(instr, location, &mut current_live);
            }
        }
    }

    fn track_last_use_in_terminator(
        &mut self,
        terminator: &Terminator,
        block: usize,
        stmt: usize,
        live: &mut HashSet<LocalId>,
    ) {
        let term_location = Location {
            block,
            statement: stmt,
        };
        match terminator {
            Terminator::Call { args, .. } | Terminator::TailCall { args, .. } => {
                for arg in args {
                    if let Operand::Copy(_, place) | Operand::Move(_, place) = arg {
                        let id = place.local();
                        if !live.contains(&id) {
                            self.update_last_use(id, term_location);
                        }
                        live.insert(id);
                    }
                }
            }
            Terminator::Return { value: Some(op) }
            | Terminator::Throw { value: op, .. }
            | Terminator::Yield { value: op, .. } => {
                if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
                    let id = place.local();
                    if !live.contains(&id) {
                        self.update_last_use(id, term_location);
                    }
                    live.insert(id);
                }
            }
            _ => {}
        }
    }

    fn track_last_use_in_instr(
        &mut self,
        instr: &Instruction,
        loc: Location,
        live: &mut HashSet<LocalId>,
    ) {
        match instr {
            Instruction::Assign(place, rvalue) => {
                let def = place.local();
                // Track uses in rvalue - if a variable is used here and
                // NOT in the live set after this point, it's a last use
                let mut used_locals = Vec::new();
                Self::collect_used_locals_from_rvalue(rvalue, &mut used_locals);
                for used_id in &used_locals {
                    if !live.contains(used_id) {
                        self.update_last_use(*used_id, loc);
                    }
                }
                // (F-PROJ-DEF1) Kill the def (going backwards) only for a
                // whole-place write. A projected store re-initialises one
                // field and leaves the rest of the local live before it, so
                // removing the root here hid those reads from the backward
                // scan and produced a last use at the field read that precedes
                // the store (see `compute_liveness`).
                if place.is_simple() {
                    live.remove(&def);
                }
                // Add uses to live set
                live.extend(used_locals);
            }
            Instruction::Drop(place, _) => {
                let id = place.local();
                self.update_last_use(id, loc);
                live.insert(id);
            }
            _ => {}
        }
    }

    fn collect_used_locals_from_rvalue(rvalue: &Rvalue, locals: &mut Vec<LocalId>) {
        match rvalue {
            Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                Self::collect_used_locals_from_operand(op, locals);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                Self::collect_used_locals_from_operand(lhs, locals);
                Self::collect_used_locals_from_operand(rhs, locals);
            }
            Rvalue::Borrow(_, _, place) => {
                locals.push(place.local());
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                Self::collect_used_locals_from_operand(object, locals);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    Self::collect_used_locals_from_operand(op, locals);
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
                    Self::collect_used_locals_from_operand(arg, locals);
                }
            }
        }
    }

    fn collect_used_locals_from_operand(op: &Operand, locals: &mut Vec<LocalId>) {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
            locals.push(place.local());
        }
    }

    #[allow(dead_code)]
    fn track_rvalue_last_uses(
        &mut self,
        rvalue: &Rvalue,
        loc: Location,
        live: &mut HashSet<LocalId>,
    ) {
        match rvalue {
            Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                self.track_operand_last_uses(op, loc, live);
            }
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                self.track_operand_last_uses(lhs, loc, live);
                self.track_operand_last_uses(rhs, loc, live);
            }
            Rvalue::Borrow(_, _, place) => {
                let id = place.local();
                self.update_last_use(id, loc);
                live.insert(id);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.track_operand_last_uses(object, loc, live);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.track_operand_last_uses(op, loc, live);
                }
            }
            Rvalue::Dereference(_, place) => {
                // Dereference reads from the place
                let id = place.local();
                self.update_last_use(id, loc);
                live.insert(id);
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                let id = receiver.local();
                self.update_last_use(id, loc);
                live.insert(id);
                let vtable_id = vtable.local();
                self.update_last_use(vtable_id, loc);
                live.insert(vtable_id);
                for arg in args {
                    self.track_operand_last_uses(arg, loc, live);
                }
            }
        }
    }

    #[allow(dead_code)]
    fn track_operand_last_uses(
        &mut self,
        op: &Operand,
        loc: Location,
        live: &mut HashSet<LocalId>,
    ) {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
            let id = place.local();
            self.update_last_use(id, loc);
            live.insert(id);
        }
    }

    /// Update the last use location for a local
    fn update_last_use(&mut self, local: LocalId, location: Location) {
        if let Some(existing) = self.last_use.get(&local) {
            if location.block > existing.block
                || (location.block == existing.block && location.statement > existing.statement)
            {
                self.last_use.insert(local, location);
            }
        } else {
            self.last_use.insert(local, location);
        }
    }

    /// Compute borrow end locations based on last uses
    /// في راست: borrow ينتهي عند آخر استخدام للمرجع (نهاية الاستعارة)
    /// وليس عند آخر استخدام للمقترض
    /// مثال: let r = &x; use(r); use(x); → borrow ينتهي عند use(r) فقط
    fn compute_borrow_ends_from_uses(&mut self, mir: &MirFunction) {
        for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
            // نحتاج تتبع: أي متغير يحمل مرجع هذا الـ borrow؟
            // نبحث عن Assign(r, Borrow(_, place)) → r هو حامل المرجع
            let mut ref_holder: Option<LocalId> = None;

            for (block_id, block) in mir.blocks.iter().enumerate() {
                for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                    if let Instruction::Assign(place, rvalue) = instr {
                        if let Rvalue::Borrow(_, _, borrowed_place) = rvalue {
                            if *borrowed_place == borrow.place
                                && borrow.location.block == block_id
                                && borrow.location.statement == stmt_idx
                            {
                                ref_holder = Some(place.local());
                            }
                        }
                    }
                }
            }

            // If the borrow result is copied into a user-visible local, track
            // that local's lifetime instead of the short-lived temporary.
            let mut ref_holder = ref_holder;
            if let Some(temp) = ref_holder {
                for (bid, block) in mir.blocks.iter().enumerate() {
                    if bid != borrow.location.block {
                        continue;
                    }
                    for (si, instr) in block.instructions.iter().enumerate() {
                        if si <= borrow.location.statement {
                            continue;
                        }
                        if let Instruction::Assign(place, rvalue) = instr {
                            if let Rvalue::Use(_, op) = rvalue {
                                let src_local = match op {
                                    Operand::Copy(_, pl) | Operand::Move(_, pl) => Some(pl.local()),
                                    _ => None,
                                };
                                if src_local == Some(temp) && place.local() != temp {
                                    ref_holder = Some(place.local());
                                    break;
                                }
                            }
                        }
                    }
                    if ref_holder != Some(temp) {
                        break;
                    }
                }
            }

            if let Some(holder_local) = ref_holder {
                // Borrow ends at the last use of the reference holder.
                // An unused borrow ends at its creation site (NLL last-use),
                // never at the borrowed variable's own Drop.
                if let Some(last_use) = self.last_use.get(&holder_local) {
                    self.borrow_ends.insert(borrow_id, *last_use);
                } else {
                    self.borrow_ends.insert(borrow_id, borrow.location);
                }
            } else {
                // Could not find ref holder — conservative: borrowed var's last use.
                if let Some(last_use) = self.last_use.get(&borrow.place.local()) {
                    self.borrow_ends.insert(borrow_id, *last_use);
                } else if let Some(last_block) = mir.blocks.last() {
                    self.borrow_ends.insert(
                        borrow_id,
                        Location {
                            block: last_block.id,
                            statement: last_block.instructions.len(),
                        },
                    );
                }
            }
        }
    }

    /// Compute where locals become dead (no further uses)
    fn compute_dead_locations(&mut self, _mir: &MirFunction) {
        // A local is dead after its last use
        for (local, last_use) in &self.last_use {
            // Dead after the last use instruction
            let dead_location = Location {
                block: last_use.block,
                statement: last_use.statement + 1,
            };
            self.dead_after.insert(*local, dead_location);
        }
    }

    /// Build borrow tracking maps
    fn build_borrow_tracking(&mut self, mir: &MirFunction) {
        for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
            let local = borrow.place.local();
            self.local_borrows
                .entry(local)
                .or_insert_with(Vec::new)
                .push(borrow_id);
            self.borrow_kinds.insert(borrow_id, borrow.kind);
        }
    }

    /// Build storage tracking maps
    fn build_storage_tracking(&mut self, mir: &MirFunction) {
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block_id,
                    statement: stmt_idx,
                };
                match instr {
                    Instruction::StorageLive(local_id) => {
                        self.storage_live.entry(*local_id).or_insert(location);
                    }
                    Instruction::StorageDead(local_id) => {
                        self.storage_dead.entry(*local_id).or_insert(location);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Get the end location of a borrow
    pub fn get_borrow_end(&self, borrow_id: BorrowId) -> Option<Location> {
        self.borrow_ends.get(&borrow_id).copied()
    }

    /// Whether a local is live after a block's terminator according to the
    /// CFG liveness fixpoint, or `None` when the block is outside this analysis.
    pub fn is_live_out_at(&self, local: LocalId, block: BlockId) -> Option<bool> {
        self.live_out.get(block).map(|live| live.contains(&local))
    }

    /// Check if a location is after a borrow ends (for mutation permission)
    pub fn can_mutate_at(&self, borrow_id: BorrowId, location: Location) -> bool {
        if let Some(end) = self.get_borrow_end(borrow_id) {
            location.block > end.block
                || (location.block == end.block && location.statement > end.statement)
        } else {
            true
        }
    }

    /// Check if a local is dead at a given location
    pub fn is_dead_at(&self, local: LocalId, location: Location) -> bool {
        if let Some(dead) = self.dead_after.get(&local) {
            location.block > dead.block
                || (location.block == dead.block && location.statement > dead.statement)
        } else {
            false
        }
    }

    /// Check if a local has active borrows at a given location
    pub fn has_active_borrows_at(&self, local: LocalId, location: Location) -> bool {
        if let Some(borrows) = self.local_borrows.get(&local) {
            for &borrow_id in borrows {
                if let Some(end) = self.get_borrow_end(borrow_id) {
                    // Borrow is active if location is before or at the end
                    if location.block < end.block
                        || (location.block == end.block && location.statement <= end.statement)
                    {
                        return true;
                    }
                } else {
                    // No end location found - assume active
                    return true;
                }
            }
        }
        false
    }

    /// Check if a local has mutable borrows at a given location
    pub fn has_mutable_borrows_at(&self, local: LocalId, location: Location) -> bool {
        if let Some(borrows) = self.local_borrows.get(&local) {
            for &borrow_id in borrows {
                if let Some(kind) = self.borrow_kinds.get(&borrow_id) {
                    if *kind == BorrowKind::Mutable {
                        if let Some(end) = self.get_borrow_end(borrow_id) {
                            // Borrow is active if location is before or at the end
                            if location.block < end.block
                                || (location.block == end.block
                                    && location.statement <= end.statement)
                            {
                                return true;
                            }
                        } else {
                            // No end location found - assume active
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Check if a local is storage live at a given location
    pub fn is_storage_live_at(&self, local: LocalId, location: Location) -> bool {
        if let Some(live_loc) = self.storage_live.get(&local) {
            if let Some(dead_loc) = self.storage_dead.get(&local) {
                // Storage is live if location is between live and dead
                (location.block > live_loc.block
                    || (location.block == live_loc.block
                        && location.statement >= live_loc.statement))
                    && (location.block < dead_loc.block
                        || (location.block == dead_loc.block
                            && location.statement < dead_loc.statement))
            } else {
                // No dead location - assume live after live location
                location.block > live_loc.block
                    || (location.block == live_loc.block
                        && location.statement >= live_loc.statement)
            }
        } else {
            // No live location - assume always live
            true
        }
    }
}

// ========================================================================
// Standalone Ownership Validation Functions
// ========================================================================

/// Where the second use of a moved place happened. One wording per host, so
/// the same condition reads the same way wherever the MIR shape differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveUseContext {
    Assignment,
    CallArgument,
    TailCallArgument,
    ReturnValue,
}

/// A use-after-move found on MIR.
///
/// MIR instructions and `LocalDecl` carry no source spans, so the report names
/// the place and the two MIR locations and deliberately carries **no** span —
/// an honest absence, not a fabricated offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveViolation {
    pub local: LocalId,
    /// The source name when lowering recorded one. `None` is a compiler
    /// temporary, and the message says so instead of inventing a name.
    pub name: Option<String>,
    pub context: MoveUseContext,
    pub used_at: Location,
    /// Where the place was moved out. `None` when the detector knows the move
    /// happened but not its site (the Polonius move state records only the
    /// second use), which the message states plainly.
    pub moved_at: Option<Location>,
}

impl MoveViolation {
    pub fn message_ar(&self) -> String {
        let subject = match &self.name {
            Some(name) => format!("'{}'", name),
            None => format!("قيمة مؤقتة للمترجم (#{})", self.local),
        };
        let host = match self.context {
            MoveUseContext::Assignment => "استُخدم في تعليمة إسناد",
            MoveUseContext::CallArgument => "مُرِّر وسيطًا لنداء",
            MoveUseContext::TailCallArgument => "مُرِّر في نداء ذيلي",
            MoveUseContext::ReturnValue => "أُعيد كقيمة إرجاع",
        };
        let prefix = format!(
            "خطأ ملكية: استخدام متغير منقول (Moved Value) {} — {} في الكتلة {}/التعليمة {}",
            subject, host, self.used_at.block, self.used_at.statement
        );
        match self.moved_at {
            Some(moved_at) if moved_at == self.used_at => {
                // A loop-carried move: the fixpoint re-enters the block with the
                // move already in the IN set, and the move was made by this same
                // MIR instruction on an earlier iteration.
                format!(
                    "{}، وهو الموضع نفسه الذي نُقل فيه في تكرار سابق من الحلقة",
                    prefix
                )
            }
            Some(moved_at) => format!(
                "{} بعد نقله في الكتلة {}/التعليمة {}",
                prefix, moved_at.block, moved_at.statement
            ),
            None => format!("{} بعد نقله سابقًا", prefix),
        }
    }
}

/// Register a second use of `local` when it was already moved at this point.
fn push_use_after_move(
    violations: &mut Vec<MoveViolation>,
    moved_locals: &HashMap<LocalId, Location>,
    local: LocalId,
    context: MoveUseContext,
    used_at: Location,
) {
    if let Some(moved_at) = moved_locals.get(&local) {
        violations.push(MoveViolation {
            local,
            name: None,
            context,
            used_at,
            moved_at: Some(*moved_at),
        });
    }
}

/// Helper to check operand for moved values
fn check_operand_for_moves(
    rvalue: &Rvalue,
    moved_locals: &HashMap<LocalId, Location>,
    location: Location,
    context: MoveUseContext,
    violations: &mut Vec<MoveViolation>,
) {
    match rvalue {
        Rvalue::Use(_, op) => {
            if let Operand::Move(_, place) = op {
                push_use_after_move(violations, moved_locals, place.local(), context, location);
            }
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            check_operand_for_moves(
                &Rvalue::Use(operand_type_id(lhs), lhs.clone()),
                moved_locals,
                location,
                context,
                violations,
            );
            check_operand_for_moves(
                &Rvalue::Use(operand_type_id(rhs), rhs.clone()),
                moved_locals,
                location,
                context,
                violations,
            );
        }
        Rvalue::UnaryOp(_, _, op) => {
            check_operand_for_moves(
                &Rvalue::Use(operand_type_id(op), op.clone()),
                moved_locals,
                location,
                context,
                violations,
            );
        }
        Rvalue::Cast(_, op, _) => {
            check_operand_for_moves(
                &Rvalue::Use(operand_type_id(op), op.clone()),
                moved_locals,
                location,
                context,
                violations,
            );
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            check_operand_for_moves(
                &Rvalue::Use(operand_type_id(object), object.clone()),
                moved_locals,
                location,
                context,
                violations,
            );
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, field_op) in fields {
                check_operand_for_moves(
                    &Rvalue::Use(operand_type_id(field_op), field_op.clone()),
                    moved_locals,
                    location,
                    context,
                    violations,
                );
            }
        }
        Rvalue::Borrow(_, _, _) => {}
        Rvalue::Dereference(_, place) => {
            check_operand_for_moves(
                &Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), place.clone())),
                moved_locals,
                location,
                context,
                violations,
            );
        }
        Rvalue::VirtualCall { receiver, args, .. } => {
            // VirtualCall may move the receiver - check if it was already moved
            check_operand_for_moves(
                &Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), receiver.clone())),
                moved_locals,
                location,
                context,
                violations,
            );
            // Check args for moves
            for arg in args {
                check_operand_for_moves(
                    &Rvalue::Use(operand_type_id(arg), arg.clone()),
                    moved_locals,
                    location,
                    context,
                    violations,
                );
            }
        }
    }
}

/// Record a WHOLE-local move into the legacy `moved_locals` map. Projected
/// (`x.f`) moves are intentionally NOT recorded here: this map is keyed by
/// `LocalId`, so recording a partial move would falsely mark the whole local
/// moved and reject subsequent legal reads of sibling fields (F-PMF3). The
/// projection-level obligations are adjudicated by the projection-aware
/// ownership Gate (OGA-UAM / DBLFREE).
fn record_whole_local_move(
    moved_locals: &mut HashMap<LocalId, Location>,
    place: &Place,
    location: Location,
) {
    if place.projection().is_empty() {
        moved_locals.insert(place.local(), location);
    }
}

/// تسجيل النقل من Rvalue — يدعم جميع أنواع Rvalue
fn record_moves_in_rvalue(
    rvalue: &Rvalue,
    moved_locals: &mut HashMap<LocalId, Location>,
    location: Location,
) {
    match rvalue {
        Rvalue::Use(_, op) => {
            if let Operand::Move(_, src_place) = op {
                record_whole_local_move(moved_locals, src_place, location);
            }
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            if let Operand::Move(_, p) = lhs {
                record_whole_local_move(moved_locals, p, location);
            }
            if let Operand::Move(_, p) = rhs {
                record_whole_local_move(moved_locals, p, location);
            }
        }
        Rvalue::UnaryOp(_, _, op) => {
            if let Operand::Move(_, p) = op {
                record_whole_local_move(moved_locals, p, location);
            }
        }
        Rvalue::Cast(_, op, _) => {
            if let Operand::Move(_, p) = op {
                record_whole_local_move(moved_locals, p, location);
            }
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            if let Operand::Move(_, p) = object {
                record_whole_local_move(moved_locals, p, location);
            }
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, op) in fields {
                if let Operand::Move(_, p) = op {
                    record_whole_local_move(moved_locals, p, location);
                }
            }
        }
        Rvalue::Borrow(_, _, _) | Rvalue::Dereference(_, _) => {}
        Rvalue::VirtualCall { receiver, args, .. } => {
            // VirtualCall may move the receiver
            if let Operand::Move(_, p) = &Operand::Move(TypeId(0), receiver.clone()) {
                record_whole_local_move(moved_locals, p, location);
            }
            // Check args for moves
            for arg in args {
                if let Operand::Move(_, p) = arg {
                    record_whole_local_move(moved_locals, p, location);
                }
            }
        }
    }
}

/// التحقق من استخدام القيم المنقولة — Detect every second use of a moved place.
///
/// This is the single detector for the condition "a place was used after it was
/// moved". Two analyses answer it today: this module's whole-local fixpoint and
/// the Polonius projection-aware move state; [`validate_move_violations`] merges
/// both, so callers see ONE condition with ONE code (`OWN_USE_AFTER_MOVE`,
/// `E30003`) and one Arabic wording. [`validate_moves`] is only a message
/// adapter for APIs that still speak `Vec<String>`.
pub fn validate_move_violations(mir: &MirFunction) -> Vec<MoveViolation> {
    let db = FactDatabase::build_from_mir(mir);
    validate_move_violations_with_db(mir, &db)
}

/// Same as [`validate_move_violations`] with an already-built fact database.
pub fn validate_move_violations_with_db(
    mir: &MirFunction,
    db: &FactDatabase,
) -> Vec<MoveViolation> {
    let mut violations = dataflow_move_violations(mir);

    // The Polonius pass tracks moves by PLACE, so it sees a whole read after a
    // field move (and a field read after a whole move) that the whole-local map
    // cannot. It records only the second use, so `moved_at` stays `None`.
    for error in PoloniusEngine::new(db).analyze(mir) {
        if error.kind != crate::polonius::PoloniusErrorKind::UseAfterMove {
            continue;
        }
        if violations
            .iter()
            .any(|v| v.local == error.variable && v.used_at == error.location)
        {
            continue;
        }
        violations.push(MoveViolation {
            local: error.variable,
            name: None,
            context: move_context_at(mir, error.location),
            used_at: error.location,
            moved_at: None,
        });
    }

    // Deterministic report order, one entry per (place, second-use site), then
    // names resolved once. The dedup also collapses a place used twice inside
    // one instruction (`move(z) + move(z)`) into one reported condition.
    violations.sort_by_key(|v| (v.used_at.block, v.used_at.statement, v.local));
    violations.dedup_by_key(|v| (v.used_at.block, v.used_at.statement, v.local));
    for violation in &mut violations {
        violation.name = mir
            .locals
            .get(violation.local)
            .and_then(|decl| decl.name.clone());
    }

    violations
}

/// The host that carried the second use, read off the MIR position.
fn move_context_at(mir: &MirFunction, location: Location) -> MoveUseContext {
    let Some(block) = mir.blocks.get(location.block) else {
        return MoveUseContext::Assignment;
    };
    if location.statement < block.instructions.len() {
        return MoveUseContext::Assignment;
    }
    match &block.terminator {
        Terminator::Call { .. } => MoveUseContext::CallArgument,
        Terminator::TailCall { .. } => MoveUseContext::TailCallArgument,
        Terminator::Return { .. } => MoveUseContext::ReturnValue,
        _ => MoveUseContext::Assignment,
    }
}

/// The whole-local fixpoint. Projected moves are deliberately not recorded
/// here (see [`record_whole_local_move`]); the Polonius merge covers them.
fn dataflow_move_violations(mir: &MirFunction) -> Vec<MoveViolation> {
    let mut violations = Vec::new();

    let cfg = mir.build_cfg();
    let n_blocks = mir.blocks.len();

    let mut block_in: Vec<HashMap<LocalId, Location>> = vec![HashMap::new(); n_blocks];
    let mut block_out: Vec<Option<HashMap<LocalId, Location>>> = vec![None; n_blocks];

    // Worklist: blocks whose IN has changed
    let mut worklist: Vec<BlockId> = (0..n_blocks).collect();

    while let Some(block_id) = worklist.pop() {
        let block = &mir.blocks[block_id];

        // Start with the entry IN set for this block
        let mut moved_locals = block_in[block_id].clone();

        // Process instructions
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };

            match instr {
                Instruction::Assign(place, rvalue) => {
                    let dest_local = place.local();

                    // Validate operands before recording moves so the current move source is not
                    // reported as already moved at the same location.
                    check_operand_for_moves(
                        rvalue,
                        &moved_locals,
                        location,
                        MoveUseContext::Assignment,
                        &mut violations,
                    );

                    // Record moves from Rvalue
                    record_moves_in_rvalue(rvalue, &mut moved_locals, location);

                    // Assignment removes the move
                    moved_locals.remove(&dest_local);
                }
                Instruction::Drop(_place, _) => {}
                _ => {}
            }
        }

        // Process terminator
        let term_loc = Location {
            block: block_id,
            statement: block.instructions.len(),
        };
        match &block.terminator {
            Terminator::Call {
                args, destination, ..
            } => {
                for arg in args {
                    if let Operand::Move(_, src_place) = arg {
                        let src_local = src_place.local();
                        push_use_after_move(
                            &mut violations,
                            &moved_locals,
                            src_local,
                            MoveUseContext::CallArgument,
                            term_loc,
                        );
                        record_whole_local_move(&mut moved_locals, src_place, term_loc);
                    }
                }
                if let Some((place, _)) = destination {
                    moved_locals.remove(&place.local());
                }
            }
            Terminator::TailCall { func, args } => {
                for op in std::iter::once(func).chain(args.iter()) {
                    if let Operand::Move(_, src_place) = op {
                        let src_local = src_place.local();
                        push_use_after_move(
                            &mut violations,
                            &moved_locals,
                            src_local,
                            MoveUseContext::TailCallArgument,
                            term_loc,
                        );
                        record_whole_local_move(&mut moved_locals, src_place, term_loc);
                    }
                }
            }
            _ => {}
        }

        // OUT set for this block
        let out_set = moved_locals;

        // Check if OUT changed
        let changed = match &block_out[block_id] {
            Some(prev) => *prev != out_set,
            None => true,
        };

        if changed {
            block_out[block_id] = Some(out_set.clone());

            // Propagate to successors: update their IN sets (intersection of predecessor OUTs)
            for &succ_id in cfg.successors(block_id) {
                let preds = cfg.predecessors(succ_id).to_vec();
                let new_in = if preds.is_empty() {
                    HashMap::new()
                } else {
                    // Intersection: a local is "moved at entry" only if moved at exit of ALL predecessors
                    let mut merged: Option<HashMap<LocalId, Location>> = None;
                    for &pred_id in &preds {
                        if let Some(ref pred_out) = block_out[pred_id] {
                            merged = Some(match merged {
                                None => pred_out.clone(),
                                Some(mut acc) => {
                                    acc.retain(|k, _| pred_out.contains_key(k));
                                    acc
                                }
                            });
                        }
                    }
                    merged.unwrap_or_default()
                };

                if new_in != block_in[succ_id] {
                    block_in[succ_id] = new_in;
                    if !worklist.contains(&succ_id) {
                        worklist.push(succ_id);
                    }
                }
            }
        }
    }

    // Names are resolved by [`validate_move_violations_with_db`] after the merge.
    violations
}

/// String adapter over [`validate_move_violations`] for the legacy APIs and
/// callers that only consume messages.
pub fn validate_moves(mir: &MirFunction) -> Vec<String> {
    validate_move_violations(mir)
        .iter()
        .map(MoveViolation::message_ar)
        .collect()
}

/// التحقق من صحة الاستعارات - Validate borrows (NLL-aware)
/// Uses NLL analysis to determine borrow end locations instead of lexical scope
pub fn validate_borrows(mir: &MirFunction) -> Vec<String> {
    let mut errors = Vec::new();

    // Build NLL analyzer for accurate borrow end detection
    let mut analyzer = NllAnalyzer::new();
    let cfg = mir.build_cfg();
    analyzer.analyze(mir, &cfg);

    // Track active borrows across all blocks (not per-block!)
    // Collect all borrows from MIR with their NLL-computed end locations
    let mut all_borrows: Vec<(
        BorrowId,
        LocalId,
        BorrowKind,
        Location,
        Option<Location>,
        Place,
    )> = Vec::new();

    for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
        let local = borrow.place.local();
        let end = analyzer.get_borrow_end(borrow_id);
        all_borrows.push((
            borrow_id,
            local,
            borrow.kind,
            borrow.location,
            end,
            borrow.place.clone(),
        ));
    }

    // Also scan instructions for borrow operations not in mir.borrows
    // to catch inline borrow instructions
    let mir_borrow_count = mir.borrows.len();
    // Build a set of (block, stmt) locations already in mir.borrows
    // so we don't duplicate entries (which would have no borrow_end computed)
    let registered_locations: std::collections::HashSet<Location> =
        mir.borrows.iter().map(|b| b.location).collect();
    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };

            if registered_locations.contains(&location) {
                continue;
            }

            if let Instruction::Assign(_, rvalue) = instr {
                if let Rvalue::Borrow(_, kind, borrow_place) = rvalue {
                    let local = borrow_place.local();
                    // Use offset index for inline borrows
                    let borrow_id = mir_borrow_count + all_borrows.len();
                    let end = analyzer.get_borrow_end(borrow_id);
                    all_borrows.push((
                        borrow_id,
                        local,
                        *kind,
                        location,
                        end,
                        borrow_place.clone(),
                    ));
                }
            }
        }
    }

    // Check for borrow conflicts using NLL-computed lifetimes
    // يطابق راست: تعارض المواضع (projection-aware) وليس فقط نفس المتغير
    for i in 0..all_borrows.len() {
        for j in (i + 1)..all_borrows.len() {
            let (_, _local_i, kind_i, start_i, end_i, place_i) = &all_borrows[i];
            let (_, _local_j, kind_j, start_j, _end_j, place_j) = &all_borrows[j];

            // Check place conflict (projection-aware) — يطابق راست
            // في راست: &s.field1 و &mut s.field2 لا يتعارضان (حقول مستقلة)
            let places_conflict = crate::polonius::places_conflict_mir(
                place_i,
                place_j,
                crate::ownership::AccessDepth::Deep,
                crate::ownership::PlaceConflictBias::Overlap,
            );

            if !places_conflict {
                continue; // Places don't overlap — no conflict even if same local
            }

            // Check if the borrows overlap in time using NLL end locations
            let i_alive_when_j_starts = match end_i {
                Some(end) => {
                    start_j.block < end.block
                        || (start_j.block == end.block && start_j.statement <= end.statement)
                }
                None => true, // No end found — assume still alive
            };

            if !i_alive_when_j_starts {
                continue; // Borrow i has ended before j starts — no conflict
            }

            // Both borrows are alive at the same time — check for conflicts
            match (kind_i, kind_j) {
                (BorrowKind::Mutable, BorrowKind::Mutable) => {
                    errors.push(format!(
                        "تعارض استعارة: لا يمكن إنشاء استعارة متغيرة مزدوجة للمكان (الأولى في {}، الثانية في {})",
                        start_i.describe_ar(), start_j.describe_ar()
                    ));
                }
                (BorrowKind::Mutable, BorrowKind::Shared)
                | (BorrowKind::Shared, BorrowKind::Mutable) => {
                    errors.push(format!(
                        "تعارض استعارة: لا يمكن استعارة المكان كمتغير ومشترك في نفس الوقت (الأولى في {}، الثانية في {})",
                        start_i.describe_ar(), start_j.describe_ar()
                    ));
                }
                // Multiple shared borrows are OK
                (BorrowKind::Shared, BorrowKind::Shared) => {}
            }
        }
    }

    // Check for drop while borrowed (NLL-aware)
    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };

            if let Instruction::Drop(place, _) = instr {
                let local = place.local();
                for (_, borrow_local, _, borrow_start, borrow_end, _borrow_place) in &all_borrows {
                    if *borrow_local == local {
                        let still_alive = match borrow_end {
                            Some(end) => {
                                location.block < end.block
                                    || (location.block == end.block
                                        && location.statement <= end.statement)
                            }
                            None => true,
                        };
                        if still_alive {
                            errors.push(format!(
                                "لا يمكن حذف المتغير {} بينما هو مُعار (الاستعارة في {}، الحذف في {})",
                                local_subject_ar(
                                    mir.locals.get(local).and_then(|d| d.name.as_ref()),
                                    local
                                ),
                                borrow_start.describe_ar(),
                                location.describe_ar()
                            ));
                        }
                    }
                }
            }
        }
    }

    errors
}

/// التحقق من الملكية باستخدام NLL - Validate ownership with NLL
/// يتحقق من: تعديل المتغيرات المستعارة، استخدام بعد drop، وتعارضات NLL
fn validate_nll_for_ownership(mir: &MirFunction) -> Vec<String> {
    let mut errors = Vec::new();

    // Build NLL analyzer
    let mut analyzer = NllAnalyzer::new();
    let cfg = mir.build_cfg();
    analyzer.analyze(mir, &cfg);

    // Build borrow info with NLL end tracking: which variable is borrowed and until when
    let mut borrow_info: Vec<(LocalId, BorrowKind, Location, Option<Location>)> = Vec::new();

    for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
        let end = analyzer.get_borrow_end(borrow_id);
        borrow_info.push((borrow.place.local(), borrow.kind, borrow.location, end));
    }

    // Check for mutations of variables that have active borrows (NLL-aware)
    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };

            if let Instruction::Assign(place, rvalue) = instr {
                // Skip if this IS a borrow instruction (not a mutation)
                if matches!(rvalue, Rvalue::Borrow(_, _, _)) {
                    continue;
                }

                let assigned_local = place.local();

                // Check if this variable has active borrows at this location
                // Using NLL: the borrow may have ended before this point
                for (borrowed_local, _kind, borrow_start, borrow_end) in &borrow_info {
                    if *borrowed_local != assigned_local {
                        continue;
                    }

                    // Check if the borrow is still active at this mutation location (NLL)
                    let borrow_active_at_mutation = match borrow_end {
                        Some(end) => {
                            // Borrow is active if mutation happens before or at the end
                            location.block < end.block
                                || (location.block == end.block
                                    && location.statement <= end.statement)
                        }
                        None => true, // No end found — assume still active
                    };

                    // The borrow must have been created before this mutation
                    let borrow_before_mutation = borrow_start.block < location.block
                        || (borrow_start.block == location.block
                            && borrow_start.statement < location.statement);

                    if borrow_active_at_mutation && borrow_before_mutation {
                        errors.push(format!(
                            "خطأ ملكية: لا يمكن تعديل المتغير {} بينما توجد استعارة نشطة (الاستعارة في {}، التعديل في {})",
                            local_subject_ar(mir.locals.get(assigned_local).and_then(|d| d.name.as_ref()), assigned_local),
                            borrow_start.describe_ar(),
                            location.describe_ar()
                        ));
                    }
                }
            }
        }
    }

    // Check for use of dropped variables
    // Per-block tracking: reset at each block boundary to avoid false positives
    // from cross-block propagation (e.g., cleanup block StorageDead affecting merge block).
    // Note: Only Instruction::Drop causes semantic "use after move" errors.
    // StorageDead is an optimization hint and does not indicate the variable was moved.
    let mut dropped_locals: HashSet<LocalId> = HashSet::new();
    for (block_id, block) in mir.blocks.iter().enumerate() {
        dropped_locals.clear();
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };

            match instr {
                Instruction::Drop(place, _) => {
                    dropped_locals.insert(place.local());
                }
                Instruction::Assign(place, rvalue) => {
                    // Check if any used locals are dropped
                    let used_locals = collect_rvalue_locals(rvalue);
                    for used_local in used_locals {
                        if dropped_locals.contains(&used_local) {
                            errors.push(format!(
                                "خطأ ملكية: استخدام المتغير {} بعد حذفه في {}",
                                local_subject_ar(
                                    mir.locals.get(used_local).and_then(|d| d.name.as_ref()),
                                    used_local
                                ),
                                location.describe_ar()
                            ));
                        }
                    }
                    // Assigning to a dropped local re-initializes it (e.g. the
                    // drop-elaborated `x = new` where the old value was dropped
                    // first). This is legal, so un-mark the local as dropped.
                    dropped_locals.remove(&place.local());
                }
                _ => {}
            }
        }
    }

    errors
}

/// Helper: collect all LocalIds used in an Rvalue
fn collect_rvalue_locals(rvalue: &Rvalue) -> Vec<LocalId> {
    let mut locals = Vec::new();
    match rvalue {
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
            collect_operand_locals(op, &mut locals);
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            collect_operand_locals(lhs, &mut locals);
            collect_operand_locals(rhs, &mut locals);
        }
        Rvalue::Borrow(_, _, place) => {
            locals.push(place.local());
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            collect_operand_locals(object, &mut locals);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, op) in fields {
                collect_operand_locals(op, &mut locals);
            }
        }
        Rvalue::Dereference(_, place) => {
            locals.push(place.local());
        }
        Rvalue::VirtualCall { receiver, args, .. } => {
            locals.push(receiver.local());
            for arg in args {
                collect_operand_locals(arg, &mut locals);
            }
        }
    }
    locals
}

/// Helper: collect LocalIds from an Operand
fn collect_operand_locals(op: &Operand, locals: &mut Vec<LocalId>) {
    if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
        locals.push(place.local());
    }
}

/// التحقق الشامل من نظام الملكية - Full ownership validation
pub fn validate_ownership(mir: &MirFunction) -> Vec<String> {
    let mut errors = Vec::new();
    errors.extend(validate_moves(mir));
    errors.extend(validate_borrows(mir));
    errors.extend(validate_nll_for_ownership(mir));
    errors
}

/// ============================================================
/// نظام الإسقاط التلقائي (Automatic Drop System)
/// عند اكتشاف أن المتغير وصل لآخر استخدام، نُدرج تعليمة Drop
/// ============================================================

/// Check if a type needs dropping (non-primitive types)
/// Types that need dropping:
/// - Strings (Str) - heap allocated
/// - Arrays - heap allocated
/// - Structs with heap fields - needs special handling
/// - Enums with heap fields - needs special handling
///
/// Types that DON'T need dropping:
/// - i64, i32, f32, f64 (primitives)
/// - bool, char, byte (small primitives)
/// - References and raw pointers (non-owning; spec 04_ownership.md §3.6)
/// E3.3: Uses SemanticArena instead of TypeContext.
fn needs_drop_dbg(ty: &TypeId, semantic: &crate::semantic_arena::SemanticArena) -> String {
    let sh = semantic.type_id_to_shahin_type_opt(*ty);
    let reg = match &sh {
        Some(crate::semantic::ShahinType::Struct(name, _)) => {
            format!("{:?}", semantic.lookup_struct_legacy(name.as_str()))
        }
        _ => "-".to_string(),
    };
    format!(
        "ty={} shahin={:?} reg={} needs={}\n",
        ty.0,
        sh,
        reg,
        needs_drop(ty, semantic)
    )
}

/// True when an anonymous `Str` compiler temporary hands its allocation to a
/// named string binding through a shallow whole-place `Copy`. The call wrote
/// the fresh allocation into the temporary and the binding now owns it; a
/// scheduled drop of the temporary would free the allocation out from under the
/// owner (use-after-free, and a double free across a loop back-edge). AST
/// lowering already marks the temporary consumed for its own scope sweeps;
/// this pass rebuilds the same judgement from the MIR shape, since the
/// lowering bookkeeping does not travel to it.
/// True when an UNNAMED owning temporary is copied into a NAMED owning binding.
/// The copy shares one runtime handle: the binding becomes the owner and the
/// temporary is dead after the store. Scheduling a destruction for the
/// temporary as well would free the allocation the binding now owns (double
/// free / use-after-free). The same shape arises for `نص` (`ع = س.اسم`), for an
/// array field read (`ع = س.أسماء`) and for any other owned aggregate whose
/// duplicate the backend materialises at the read site.
fn transfers_owned_value_into_destination(
    mir: &MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    local_id: LocalId,
) -> bool {
    let Some(decl) = mir.locals.get(local_id) else {
        return false;
    };
    if decl.name.is_some() {
        return false;
    }
    if !needs_drop(&decl.ty, semantic) {
        return false;
    }
    mir.blocks.iter().any(|block| {
        block.instructions.iter().any(|instruction| {
            // A struct literal takes its owned field values by transfer: the
            // backend loads the temporary's handle into the field and nulls the
            // temporary slot, so a drop scheduled for that temporary is a no-op
            // alias. Leaving it scheduled made the release axis treat it as a
            // second release once the field's own overwrite release was added
            // (measured: false DBLFREE-RELEASE-R1 on a struct parameter field
            // copied into a literal, then overwritten).
            if let Instruction::Assign(_, Rvalue::StructConstruct { fields, .. }) = instruction {
                return fields.iter().any(|(_, op)| {
                    matches!(op, Operand::Copy(_, src) if src.is_simple() && src.local() == local_id)
                });
            }
            let Instruction::Assign(dest, Rvalue::Use(value_ty, Operand::Copy(_, src))) =
                instruction
            else {
                return false;
            };
            if !src.is_simple() || src.local() != local_id {
                return false;
            }
            let dest_takes_ownership = if dest.is_simple() {
                true
            } else {
                // A store into an owned field of a named aggregate transfers
                // the value into that aggregate exactly like a binding: the
                // aggregate's own drop releases the field later, so a drop
                // scheduled for the materialisation temporary is the second
                // release (measured: STATUS_HEAP_CORRUPTION on `ب.أ = س.أ`,
                // false DBLFREE-RELEASE-R1 on `ب.اسم = عدد_الي_نص(5)`).
                matches!(dest.projection().last(), Some(Projection::Field(_)))
                    && needs_drop(value_ty, semantic)
            };
            dest_takes_ownership
                && mir.locals.get(dest.local()).is_some_and(|owner| {
                    owner.name.is_some() && needs_drop(&owner.ty, semantic)
                })
        })
    })
}

/// True when `local_id` is the consumed first argument of a consume-plus-mint
/// allocator call (`shahin_str_merge(a, b)` frees `a`). The callee destroys the
/// allocation, so a drop scheduled here would be a second release. The lowering
/// already retires the caller-side drop (`mark_consumed_allocator_args`); this
/// pass rebuilds the same judgement from the MIR shape.
fn consumed_by_consuming_allocator(mir: &MirFunction, local_id: LocalId) -> bool {
    mir.blocks.iter().any(|block| {
        let Terminator::Call { func, args, .. } = &block.terminator else {
            return false;
        };
        let Operand::Constant(_, Constant::String(sym)) = func else {
            return false;
        };
        if !crate::ownership_gate::DBLFREE_CONSUMING_ALLOC_SYMBOLS.contains(&sym.as_str()) {
            return false;
        }
        matches!(
            args.first(),
            Some(Operand::Copy(_, place) | Operand::Move(_, place))
                if place.is_simple() && place.local() == local_id
        )
    })
}

/// True when `local_id` is the destination temporary of a `شاهين_array_push`
/// call whose array argument is a DIFFERENT place. The runtime returns the same
/// descriptor, so the temporary is a borrowed view of the argument's allocation:
/// a drop scheduled for it frees the array the argument still owns (double free
/// at scope exit). When the call writes into the argument's own local
/// (`س = مصفوفة_اضف(س, x)`), that local's drop is the single release and no
/// exemption applies.
fn call_result_aliases_array_argument(mir: &MirFunction, local_id: LocalId) -> bool {
    mir.blocks.iter().any(|block| {
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            args,
            destination: Some((place, _)),
            ..
        } = &block.terminator
        else {
            return false;
        };
        if symbol != "shahin_array_push" || !place.is_simple() || place.local() != local_id {
            return false;
        }
        matches!(
            args.first(),
            Some(Operand::Copy(_, source) | Operand::Move(_, source))
                if source.local() != local_id
        )
    })
}

/// True when `local_id` is the destination of a runtime element-lvalue
/// primitive (`shahin_array_element_handle` / `shahin_array_element_box`).
/// Both return memory the CONTAINER owns (a nested descriptor or an aggregate
/// box stored in the element slot), so the temporary is a borrowed view: a
/// scheduled drop would free the container's allocation twice.
fn call_result_is_borrowed_element_handle(mir: &MirFunction, local_id: LocalId) -> bool {
    mir.blocks.iter().any(|block| {
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            destination: Some((place, _)),
            ..
        } = &block.terminator
        else {
            return false;
        };
        matches!(
            symbol.as_str(),
            "shahin_array_element_handle" | "shahin_array_element_box"
        ) && place.is_simple()
            && place.local() == local_id
    })
}

fn needs_drop(ty: &TypeId, semantic: &crate::semantic_arena::SemanticArena) -> bool {
    // Look up the actual type from SemanticArena
    if let Some(shahin_ty) = semantic.type_id_to_shahin_type_opt(*ty) {
        match shahin_ty {
            // Primitives - NO drop needed
            ShahinType::Number | ShahinType::Int32 | ShahinType::Int64 => false,
            ShahinType::Float | ShahinType::Float32 | ShahinType::Float64 => false,
            ShahinType::Boolean | ShahinType::Char | ShahinType::Byte => false,
            ShahinType::Void => false,

            // References - NO drop needed (they're just pointers)
            ShahinType::Ref(_, _) => false,

            // Strings - YES, heap allocated
            ShahinType::Str => true,

            // Raw pointers - NO drop. Spec §3.6: `مؤشر` is a non-owning
            // address value (Copy). The allocator/C owner releases it; an
            // automatic free here is the FFI double-free path.
            ShahinType::Pointer(_) => false,

            // Arrays - YES, heap allocated
            ShahinType::Array(..) => true,
            // Optional - owns exactly what its payload owns
            ShahinType::Optional(inner) => needs_drop_field(inner.as_ref(), semantic),

            // Futures - YES, heap allocated
            ShahinType::Future(_) => true,

            // Functions - treat as move (rarely needs explicit drop)
            ShahinType::Function(_, _) | ShahinType::UnsafeFunction(_, _) => false,

            // Region - YES, manages heap
            ShahinType::Region(_) => true,

            // Unknown - assume safe to not drop
            ShahinType::Unknown => false,

            // Send/Sync markers - no data
            ShahinType::Send | ShahinType::Sync => false,

            // TypeVar/Generic - assume no drop (conservative)
            ShahinType::TypeVar(_) | ShahinType::Generic(_, _) => false,

            // Structs/Enums - a type that owns anything needs a drop.
            //
            // The field list must come from the authority's registry: a
            // `Struct(name, [])` converted back from a TypeId carries the name
            // but no fields, so walking this `ShahinType` alone claims "owns
            // nothing" for a struct whose text field is heap data — and the
            // value is then never destroyed. A struct whose fields cannot be
            // reached at all fails closed (owns, so it is destroyed).
            ShahinType::Struct(name, fields) => {
                if name.contains("String") || name.contains("Vec") || name.contains("Box") {
                    return true;
                }
                let declared = semantic.lookup_struct_legacy(name.as_str());
                let registry_fields: Vec<ShahinType> = declared
                    .as_ref()
                    .map(|list| list.iter().map(|(_, ty)| ty.clone()).collect())
                    .unwrap_or_default();
                for field_ty in registry_fields.iter() {
                    if needs_drop_field(field_ty, semantic) {
                        return true;
                    }
                }
                if registry_fields.is_empty() && fields.is_empty() {
                    // No field list anywhere: treat as owning (fail closed).
                    return true;
                }
                // The copied list is authoritative when the registry is empty.
                fields
                    .iter()
                    .any(|(_, field_ty)| needs_drop_field(field_ty, semantic))
            }

            ShahinType::Enum(name, variants) => {
                // Check if enum name indicates heap
                if name.contains("String") || name.contains("Box") {
                    return true;
                }
                // Check each variant
                for variant in variants {
                    for (_, field_ty) in &variant.fields {
                        if needs_drop_field(field_ty, semantic) {
                            return true;
                        }
                    }
                }
                false
            }

            ShahinType::EnumVariant(_, _) => false,
            ShahinType::TraitObject(_) => true, // Trait objects need drop (vtable + data)
        }
    } else {
        // Unknown type - conservative: don't drop
        false
    }
}

/// Check if a field type needs dropping
/// E3.3: Uses SemanticArena instead of TypeContext.
fn needs_drop_field(ty: &ShahinType, semantic: &crate::semantic_arena::SemanticArena) -> bool {
    match ty {
        ShahinType::Str => true,
        // Spec §3.6: a raw pointer field is a non-owning address (Copy).
        ShahinType::Pointer(_) => false,
        ShahinType::Array(..) => true,
        ShahinType::Optional(inner) => needs_drop_field(inner.as_ref(), semantic),
        ShahinType::Future(_) => true,
        ShahinType::Region(_) => true,
        ShahinType::Struct(name, fields) => {
            if name.contains("String") || name.contains("Vec") || name.contains("Box") {
                return true;
            }
            for (_, field_ty) in fields {
                if needs_drop_field(field_ty, semantic) {
                    return true;
                }
            }
            false
        }
        ShahinType::Enum(name, variants) => {
            if name.contains("String") || name.contains("Box") {
                return true;
            }
            for variant in variants {
                for (_, field_ty) in &variant.fields {
                    if needs_drop_field(field_ty, semantic) {
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// Insert automatic Drop instructions at the last use of each variable
/// This implements automatic memory management without GC
/// E3.3: Uses SemanticArena instead of TypeContext.
pub fn insert_automatic_drops(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
) {
    let mut analyzer = NllAnalyzer::new();
    let cfg = mir.build_cfg();
    analyzer.analyze(mir, &cfg);

    // (1B/D2) Track the live statement index of every pre-existing instruction
    // so records anchored at lowering time can be re-anchored after the inserts
    // below shift them. `pos[b][o]` is the current index of the instruction that
    // was originally at index `o` of block `b`.
    let mut pos: Vec<Vec<usize>> = mir
        .blocks
        .iter()
        .map(|b| (0..b.instructions.len()).collect())
        .collect();

    if std::env::var_os("SHAHIN_NLL_DBG").is_some() {
        let mut r = String::new();
        for (l, d) in mir.locals.iter().enumerate() {
            r.push_str(&format!(
                "local {} ty={} needs_drop={} last_use={:?}\n",
                l,
                d.ty.0,
                needs_drop(&d.ty, semantic),
                analyzer.last_use.get(&l)
            ));
        }
        r.push_str(&format!("fn={:?}\n", mir.name));
        std::fs::write("nll_dbg.txt", r).ok();
    }
    for (local_id, local_decl) in mir.locals.iter().enumerate() {
        if !needs_drop(&local_decl.ty, semantic) {
            continue;
        }
        // A by-value parameter is CALLER memory (continuations 22–23): this
        // frame owns none of it, and `Instruction::Drop` never frees a param.
        // A scheduled drop here would only tell the release axis this frame
        // released the caller's allocation (DBLFREE-RELEASE-R1 on a legal
        // `أرجع ن.الحالة`).
        if local_id < mir.param_count {
            continue;
        }
        if transfers_owned_value_into_destination(mir, semantic, local_id) {
            continue;
        }
        // The callee frees this argument's allocation; a drop here is the
        // second release.
        if consumed_by_consuming_allocator(mir, local_id) {
            continue;
        }
        // `مصفوفة_اضف` returns (an alias of) the array it appended to; the
        // call-result temporary owns nothing.
        if call_result_aliases_array_argument(mir, local_id) {
            continue;
        }
        // A `shahin_array_element_handle` result is a word borrowed from the
        // element slot (a nested array handle, or the box of an aggregate
        // element). The container owns it; a drop scheduled for the temporary
        // would release the container's allocation a second time.
        if call_result_is_borrowed_element_handle(mir, local_id) {
            continue;
        }

        if let Some(last_use) = analyzer.last_use.get(&local_id) {
            // (F-MOVE2) `last_use` is an ORIGINAL coordinate, so compare it with the
            // ORIGINAL block width (`pos` rows are sized to the pre-insert block); the
            // current width grows as this loop inserts drops and would defeat the guard.
            if last_use.statement >= pos[last_use.block].len() {
                let Some(block) = mir.blocks.get(last_use.block) else {
                    continue;
                };
                // A Move in a call/return transfers ownership. A Copy call
                // argument is only a borrow/use; an owning temporary remains
                // ours and must be destroyed on the normal return edge.
                //
                // AO-ARENA-LOOP-FIELD-READ-DROP-01 (#31): bind the Call's own
                // `target` field, NOT `destination: Some((_, target))`. The
                // continuation block exists for BOTH destination variants, so
                // the previous pattern silently skipped VOID calls
                // (`destination: None`, e.g. `اطبع`). A loop- or branch-carried
                // owning temporary consumed by such a call (a `نص` field-read
                // result) is excluded from the Arena return sweep by
                // AO-ARENA-SWEEP-MUST-INIT-01 (the zero-iteration / sibling path
                // never initializes it) and is not a lexical `define_var` local,
                // so `drop_scope_locals` never sees it either. With the void arm
                // missing here, the temporary was dropped NOWHERE and the gate
                // soundly refused `OGA-DROP-MISSING-DROP`. `target` equals the
                // destination tuple's block at every construction site, so this
                // is behavior-preserving for value-returning calls and adds the
                // missing void case. The continuation is the path-correct site:
                // it is reached only on iterations that created the temporary.
                if let Terminator::Call {
                    args,
                    target,
                    ..
                } = &block.terminator
                {
                    let is_copy_argument = args.iter().any(|arg| {
                        matches!(arg, Operand::Copy(_, place) if place.is_simple() && place.local() == local_id)
                    });
                    if !is_copy_argument || *target >= mir.blocks.len() {
                        continue;
                    }
                    let target_id = *target;
                    let already_dropped = mir.blocks[target_id].instructions.iter().any(|instruction| {
                        matches!(instruction, Instruction::Drop(place, _) if place.is_simple() && place.local() == local_id)
                    });
                    if already_dropped {
                        continue;
                    }
                    // (F-WRITE1) The destruction site must precede the first
                    // instruction that WRITES the local in the target block.
                    // The call only borrowed the value (a `Copy` argument), so
                    // the old representation is still in the slot when the
                    // callee returns — but the target block may reinitialize
                    // the slot immediately, which is exactly what a
                    // loop-carried accumulator does (`x = Copy(مؤقت)` on the
                    // normal-return edge). Anchoring on `StorageDead` alone
                    // put the drop AFTER that store, so it destroyed the new
                    // value: measured on `compiler/combined.sha` as
                    // `استخدام بعد حذف` for `المحتوى` at the block that moves
                    // the accumulator into the returned aggregate
                    // (`اقرا_نص` b47, insert index 1 with the store at 0).
                    let insert_idx = mir.blocks[target_id]
                        .instructions
                        .iter()
                        .position(|instruction| match instruction {
                            Instruction::Assign(place, _) => {
                                place.is_simple() && place.local() == local_id
                            }
                            Instruction::StorageDead(local) => *local == local_id,
                            _ => false,
                        })
                        .unwrap_or(mir.blocks[target_id].instructions.len());
                    // Keep the candidate drop even when the normal target is
                    // shared with other predecessors. Drop elaboration has the
                    // CFG initialization state and will retain/guard/remove it
                    // path-correctly; omitting it here leaks the call-local.
                    mir.blocks[target_id].instructions.insert(
                        insert_idx,
                        Instruction::Drop(
                            Place::local_only(local_id),
                            crate::mir::DROP_ID_UNASSIGNED,
                        ),
                    );
                    for position in &mut pos[target_id] {
                        if *position >= insert_idx {
                            *position += 1;
                        }
                    }
                }
                continue;
            }

            // Insert Drop instruction after the last instruction use.
            //
            // If that use was the block's LAST statement, the position "after
            // it" is the terminator boundary, not a statement: clamp to the
            // current width so the drop lands at the end of the block instead of
            // at an index past it (and `pos` stays a true original->current map).
            let drop_location = Location {
                block: last_use.block,
                statement: (pos[last_use.block][last_use.statement] + 1)
                    .min(mir.blocks[last_use.block].instructions.len()),
            };

            if drop_location.block < mir.blocks.len() {
                let block = &mut mir.blocks[drop_location.block];
                let place = Place::local_only(local_id);
                let drop_instr = Instruction::Drop(place, crate::mir::DROP_ID_UNASSIGNED);

                // (F-MOVE2) `last_use.statement` is an ORIGINAL coordinate and this
                // block has already been mutated by earlier iterations of this loop, so
                // translate it through `pos` (original index -> current index) before
                // inserting. Otherwise a later Drop lands one slot early -- on top of the
                // very instruction that was its last use (e.g. the consuming Move) --
                // scheduling the drop of a still-live local and causing a false Reject.
                // Never place a drop past the block's own storage markers: the
                // values are still alive here (that is why they are dropped),
                // so the drop belongs before the `StorageDead` run that closes
                // the scope.
                let storage_dead_start = block
                    .instructions
                    .iter()
                    .position(|instruction| {
                        matches!(instruction, Instruction::StorageDead(local) if *local == local_id)
                    })
                    .unwrap_or(block.instructions.len());
                let insert_idx = drop_location.statement.min(storage_dead_start);
                // F-MOVE2 invariant, applied to the clamped position: a candidate
                // drop must never land at or before the instruction that uses the
                // value. The clamp is what breaks it for a branch arm — the arm's
                // scope-exit sweep writes `StorageDead(ص)` first and the branch
                // result `Assign(نتيجة, Move(ص))` lands *after* it, so clamping to
                // the storage end would schedule the destruction ahead of the very
                // Move that consumes the local (measured: `اذا` / `طابق` arms and
                // `متغير س = اذا (…)`, each reported as `E40001` use-after-drop).
                // No valid site exists in that block, and the slot is transferred
                // at its last use, so nothing is scheduled.
                if insert_idx <= pos[last_use.block][last_use.statement] {
                    continue;
                }
                block.instructions.insert(insert_idx, drop_instr);
                // Mirror that `Vec::insert`: everything at or after `insert_idx`
                // moved one slot down.
                for p in pos[drop_location.block].iter_mut() {
                    if *p >= insert_idx {
                        *p += 1;
                    }
                }
            }
        } else {
            // No liveness point was recorded. That is the normal outcome for a
            // local that is only ever TRANSFERRED: its last use is a whole-place
            // move, which leaves it uninitialized, so it owns nothing to destroy
            // and no site is scheduled. It still needs a destruction record of
            // its own: the gate decides "moved only" from `move_records`, so a
            // local that is moved but never dropped must be reported as such.
            //
            // Without this, the only site the pass could find was the return
            // block, where the value is already moved out — a drop that can
            // never be correct (and used to be pruned, leaving the owner with
            // neither a drop nor a move record).
            // (Move records committed later in the pipeline are not visible
            // here, so "consumed" is read from the MIR itself.)
            let only_moved = analyzer.last_use.get(&local_id).is_none()
                && mir.blocks.iter().any(|block| {
                    let moved_by_instr =
                        block
                            .instructions
                            .iter()
                            .any(|instruction| match instruction {
                                Instruction::Assign(dest, rvalue) => {
                                    dest.local() != local_id && rvalue_moves_local(rvalue, local_id)
                                }
                                _ => false,
                            });
                    let moved_by_call = match &block.terminator {
                        Terminator::Call { args, .. } | Terminator::TailCall { args, .. } => {
                            args.iter().any(|arg| {
                                matches!(arg, Operand::Move(_, place)
                                    if place.is_simple() && place.local() == local_id)
                            })
                        }
                        Terminator::Return {
                            value: Some(Operand::Move(_, place)),
                        } => place.is_simple() && place.local() == local_id,
                        _ => false,
                    };
                    moved_by_instr || moved_by_call
                });
            if only_moved {
                continue;
            }
            // An unused owning temporary still needs destruction, but only on
            // return paths where it was initialized. The previous first-return
            // fallback emitted unconditional drops for values created in sibling
            // branches (and could repeat them across loop exits).
            let return_blocks: Vec<usize> = mir
                .blocks
                .iter()
                .filter(|block| matches!(block.terminator, Terminator::Return { .. }))
                .map(|block| block.id)
                .collect();
            for block_id in return_blocks {
                let Some(block) = mir.blocks.get(block_id) else {
                    continue;
                };
                if block.instructions.iter().any(|instruction| {
                    matches!(instruction, Instruction::Drop(place, _) if place.is_simple() && place.local() == local_id)
                }) {
                    continue;
                }
                let insert_idx = block
                    .instructions
                    .iter()
                    .position(|instruction| matches!(instruction, Instruction::StorageDead(local) if *local == local_id))
                    .unwrap_or(block.instructions.len());
                let initialized = crate::ast_to_mir::definitely_initialized_locals_before_statement(
                    mir, block_id, insert_idx,
                );
                if !initialized.contains(&local_id) {
                    continue;
                }
                let block = &mut mir.blocks[block_id];
                block.instructions.insert(
                    insert_idx,
                    Instruction::Drop(Place::local_only(local_id), crate::mir::DROP_ID_UNASSIGNED),
                );
                for position in &mut pos[block_id] {
                    if *position >= insert_idx {
                        *position += 1;
                    }
                }
            }
        }
    }

    // Re-anchor records to the post-insert coordinates.
    let remap: Vec<(crate::mir::BlockId, Vec<Option<usize>>)> = mir
        .blocks
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let mut map: Vec<Option<usize>> = pos[bi].iter().map(|&p| Some(p)).collect();
            // A location at the old instruction count denotes the terminator
            // boundary (including call-argument MoveFacts). Inserted drops can
            // move that boundary even though it is not an instruction index.
            map.push(Some(b.instructions.len()));
            (b.id, map)
        })
        .collect();
    mir.apply_statement_remap(&remap);
    complete_conditional_text_move_drops(mir, semantic);
}

/// The bounded bypass repair needs a fresh, single-definition text owner, not
/// a borrowed view or a partially owned aggregate. In particular, do not infer
/// ownership from a shallow Copy, a pointer cast, or an unknown call result.
/// Reassignments are excluded: the existing local-level liveness does not
/// distinguish successive values in one slot.
fn is_conditional_text_move_owner(
    mir: &MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    local: LocalId,
) -> bool {
    if local < mir.param_count
        || !matches!(semantic.type_id_to_shahin_type_opt(mir.locals[local].ty), Some(ShahinType::Str))
        || transfers_owned_value_into_destination(mir, semantic, local)
        || consumed_by_consuming_allocator(mir, local)
        || call_result_aliases_array_argument(mir, local)
        || call_result_is_borrowed_element_handle(mir, local)
        || mir.borrows.iter().any(|borrow| borrow.place.local() == local)
    {
        return false;
    }
    let mut definitions = 0;
    let mut has_move = false;
    for block in &mir.blocks {
        for instruction in &block.instructions {
            match instruction {
                Instruction::Assign(dest, value) => {
                    if dest.local() == local {
                        if !dest.is_simple()
                            || !matches!(value, Rvalue::Use(_, Operand::Constant(_, Constant::String(_))))
                        {
                            return false;
                        }
                        definitions += 1;
                    }
                    if rvalue_reads(value, local) {
                        // Only whole transfers into another text slot. Other
                        // uses can create aliases not represented by liveness.
                        if !matches!(value, Rvalue::Use(_, Operand::Move(_, place))
                            if place.is_simple() && place.local() == local)
                            || !dest.is_simple()
                            || !matches!(semantic.type_id_to_shahin_type_opt(mir.locals[dest.local()].ty), Some(ShahinType::Str))
                        {
                            return false;
                        }
                        has_move = true;
                    }
                    if let Rvalue::VirtualCall { receiver, vtable, .. } = value {
                        if receiver.local() == local || vtable.local() == local {
                            return false;
                        }
                    }
                }
                Instruction::Drop(place, _) if place.local() == local && !place.is_simple() => {
                    return false;
                }
                _ => {}
            }
        }
        if let Terminator::Call { destination: Some((place, _)), .. } = &block.terminator {
            if place.local() == local {
                return false;
            }
        }
        if matches!(&block.terminator, Terminator::Throw { catch_local_id, .. } if *catch_local_id == local) {
            return false;
        }
        if terminator_reads_local(&block.terminator, local) {
            match &block.terminator {
                Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
                    if matches!(func, Operand::Copy(_, p) | Operand::Move(_, p) if p.local() == local) {
                        return false;
                    }
                    let print = matches!(func, Operand::Constant(_, Constant::String(name)) if name == "print_str");
                    for arg in args {
                        match arg {
                            Operand::Move(_, place) if place.local() == local && place.is_simple() => {
                                has_move = true;
                            }
                            Operand::Copy(_, place) if place.local() == local && place.is_simple() && print => {}
                            Operand::Copy(_, place) | Operand::Move(_, place) if place.local() == local => {
                                return false;
                            }
                            _ => {}
                        }
                    }
                }
                Terminator::Return { value: Some(Operand::Move(_, place)) } if place.is_simple() => {
                    has_move = true;
                }
                _ => return false,
            }
        }
    }
    definitions == 1 && has_move
}

/// AO-CONDITIONAL-MOVE-FALSE-PATH-LEAK-01: a last-use Move in one arm
/// leaves no destruction on an arm that bypasses it. Complete that missing
/// edge, using the existing liveness and MUST-initialization analyses. Do not
/// weaken the return sweep's must-init check or invent a conditional drop at
/// the join (where the moved source is no longer definitely initialized).
fn complete_conditional_text_move_drops(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
) {
    let candidates: Vec<_> = (mir.param_count..mir.locals.len())
        .filter(|&local| is_conditional_text_move_owner(mir, semantic, local))
        .collect();
    if candidates.is_empty() {
        return;
    }
    let cfg = mir.build_cfg();
    let (live_in, _) = NllAnalyzer::new().compute_liveness(mir, &cfg);
    let mut edges = std::collections::BTreeMap::<(BlockId, BlockId), Vec<LocalId>>::new();
    for (block_id, block) in mir.blocks.iter().enumerate() {
        if !matches!(block.terminator, Terminator::SwitchInt { .. }) {
            continue;
        }
        let successors = cfg.successors(block_id);
        let mixed: Vec<_> = candidates.iter().copied().filter(|local| {
            !terminator_reads_local(&block.terminator, *local)
                && successors.iter().any(|&target| live_in[target].contains(local))
                && successors.iter().any(|&target| !live_in[target].contains(local))
        }).collect();
        if mixed.is_empty() {
            continue;
        }
        let initialized = crate::ast_to_mir::definitely_initialized_locals_at_block_end(mir, block_id);
        for local in mixed {
            if !initialized.contains(&local) {
                continue;
            }
            for &target in successors {
                if !live_in[target].contains(&local) {
                    edges.entry((block_id, target)).or_default().push(local);
                }
            }
        }
    }
    for ((source, target), mut locals) in edges {
        locals.sort_unstable_by(|a, b| b.cmp(a));
        locals.dedup();
        // Append only: all old instruction/terminator fact coordinates remain
        // intact, and a shared target is untouched on every other incoming edge.
        let cleanup = mir.add_block();
        mir.blocks[cleanup].instructions = locals.into_iter().map(|local| {
            Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED)
        }).collect();
        mir.blocks[cleanup].terminator = Terminator::Goto(target);
        if let Terminator::SwitchInt { targets, otherwise, .. } = &mut mir.blocks[source].terminator {
            for (_, successor) in targets {
                if *successor == target {
                    *successor = cleanup;
                }
            }
            if *otherwise == target {
                *otherwise = cleanup;
            }
        }
    }
}

/// Does `rvalue` transfer the whole value of `local` out (a move)?
fn rvalue_moves_local(rvalue: &Rvalue, local: LocalId) -> bool {
    let is_own_move = |op: &Operand| matches!(op, Operand::Move(_, place) if place.is_simple() && place.local() == local);
    match rvalue {
        Rvalue::Use(_, op) => is_own_move(op),
        Rvalue::BinaryOp(_, _, a, b) => is_own_move(a) || is_own_move(b),
        Rvalue::UnaryOp(_, _, a) => is_own_move(a),
        Rvalue::Cast(_, op, _) => is_own_move(op),
        Rvalue::StructConstruct { fields, .. } => fields.iter().any(|(_, op)| is_own_move(op)),
        Rvalue::VirtualCall { args, .. } => args.iter().any(is_own_move),
        _ => false,
    }
}

/// Validate NLL constraints - returns errors for violations.
/// Use-after-move is deliberately not included: callers that emit diagnostics
/// take it from [`validate_move_violations`] so it keeps `E30003`.
pub fn validate_nll(
    mir: &MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
) -> Vec<String> {
    let mut errors = Vec::new();
    let db = FactDatabase::build_from_mir(mir);
    errors.extend(validate_nll_with_db(mir, &db, semantic));
    errors
}

/// Validate NLL using a pre-built FactDatabase (avoids redundant builds)
pub fn validate_nll_with_db(
    mir: &MirFunction,
    db: &FactDatabase,
    semantic: &crate::semantic_arena::SemanticArena,
) -> Vec<String> {
    let mut errors = Vec::new();

    // 1. Polonius-style dataflow analysis (production-grade)
    let mut polonius_engine = PoloniusEngine::new(db);
    let polonius_errors = polonius_engine.analyze(mir);

    // Convert Polonius errors to string errors. Use-after-move is excluded: it
    // is reported by [`validate_move_violations_with_db`] under E30003, so this
    // generic channel never carries the same condition under E40001.
    for perr in polonius_errors {
        if perr.kind == crate::polonius::PoloniusErrorKind::UseAfterMove {
            continue;
        }
        let mut msg = perr.message.clone();
        if !perr.suggestions.is_empty() {
            msg.push_str("\n  اقتراحات:");
            for suggestion in &perr.suggestions {
                msg.push_str(&format!("\n    - {}", suggestion));
            }
        }
        errors.push(msg);
    }

    // 2. Basic NLL analyzer checks (backward compatible)
    let mut analyzer = NllAnalyzer::new();
    let cfg = mir.build_cfg();
    analyzer.analyze(mir, &cfg);

    // Check for mutable borrow conflicts
    for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
        if borrow.kind == BorrowKind::Mutable {
            // Check if there are other borrows active during this one
            if let Some(end) = analyzer.get_borrow_end(borrow_id) {
                for (other_id, other) in mir.borrows.iter().enumerate() {
                    if other_id != borrow_id && other.kind == BorrowKind::Mutable {
                        if let Some(other_end) = analyzer.get_borrow_end(other_id) {
                            // Check for overlap
                            if end.block == other_end.block
                                || (end.block > other_end.block
                                    && other_end.block >= borrow.location.block)
                            {
                                errors.push(format!(
                                    "تعارض استعارة متغيرة: الاستعارة {} و {} تتداخل في نفس الوقت",
                                    borrow_id, other_id
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Comprehensive Ownership System Validation
    // Use-after-move is NOT reported here: it has its own typed detector,
    // [`validate_move_violations`], so the condition keeps one code
    // (`OWN_USE_AFTER_MOVE`, E30003) and one Arabic wording at every host.
    errors.extend(validate_borrows(mir));
    errors.extend(validate_nll_for_ownership(mir));
    errors.extend(validate_dangling_references(mir, semantic));

    errors
}

/// التحقق من المؤشرات المعلقة (Dangling References)
/// إذا مات المتغير المُستعار منه قبل آخر استخدام للمؤشر → خطأ
pub fn validate_dangling_references(
    mir: &MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
) -> Vec<String> {
    let mut errors = Vec::new();

    // Step 1: Find all StorageLive and StorageDead locations for each local
    let mut storage_live: HashMap<LocalId, Location> = HashMap::new();
    let mut storage_dead: HashMap<LocalId, Location> = HashMap::new();

    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let location = Location {
                block: block_id,
                statement: stmt_idx,
            };
            match instr {
                Instruction::StorageLive(local_id) => {
                    // Only set if not already set (first StorageLive)
                    storage_live.entry(*local_id).or_insert(location);
                }
                Instruction::StorageDead(local_id) => {
                    // Use entry() to only set if not already set (first StorageDead)
                    storage_dead.entry(*local_id).or_insert(location);
                }
                _ => {}
            }
        }
    }

    // Step 2: Build borrow map - track which reference was borrowed from which variable
    let mut borrow_map: HashMap<LocalId, LocalId> = HashMap::new();

    // First, collect all borrows: reference_var -> borrowed_var
    // When we have: مرجع_خطر = &س
    // This creates a mapping: borrow_map[ref_local_id] = borrowed_local_id
    for (_block_id, block) in mir.blocks.iter().enumerate() {
        for (_stmt_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                if let Rvalue::Borrow(_, _, borrow_place) = rvalue {
                    // This is a borrow instruction: place = &borrow_place
                    // Store: ref_local -> borrowed_local
                    let ref_local = place.local();
                    let borrowed_local = borrow_place.local();
                    borrow_map.insert(ref_local, borrowed_local);
                }
            }
        }
    }

    // Build a map of borrows: ref_local -> (borrowed_local, borrow_location)
    let mut borrow_info: HashMap<LocalId, (LocalId, Location)> = HashMap::new();
    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                if let Rvalue::Borrow(_, _, borrow_place) = rvalue {
                    let ref_local = place.local();
                    let borrowed_local = borrow_place.local();
                    let borrow_loc = Location {
                        block: block_id,
                        statement: stmt_idx,
                    };
                    borrow_info.insert(ref_local, (borrowed_local, borrow_loc));
                }
            }
        }
    }

    // Build a copy chain: dest -> src (for assignments like y = x where x came from a borrow)
    let mut copy_chain: HashMap<LocalId, LocalId> = HashMap::new();
    for (_block_id, block) in mir.blocks.iter().enumerate() {
        for (_stmt_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                let dest = place.local();
                match rvalue {
                    Rvalue::Use(_, operand) => {
                        if let Operand::Copy(_, src_place) = operand {
                            let src = src_place.local();
                            copy_chain.insert(dest, src);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // Helper function to trace back through copy chain to find original borrow
    fn find_original_borrow(
        local: LocalId,
        borrow_info: &HashMap<LocalId, (LocalId, Location)>,
        copy_chain: &HashMap<LocalId, LocalId>,
    ) -> Option<(LocalId, Location)> {
        // First check if this local is directly a borrow
        if let Some(info) = borrow_info.get(&local) {
            return Some(info.clone());
        }

        // Otherwise trace through copy chain
        let mut current = local;
        let mut visited = HashSet::new();

        while let Some(&src) = copy_chain.get(&current) {
            if visited.contains(&src) {
                break; // Prevent infinite loop
            }
            visited.insert(src);

            // Check if this source is a borrow
            if let Some(info) = borrow_info.get(&src) {
                return Some(info.clone());
            }

            current = src;
        }

        None
    }

    // Step 3: For each dereference, check if the borrowed variable dies before it
    // Key insight: We need to detect when a reference outlives its borrowed variable.
    //
    // The key difference between valid and invalid code:
    // - Valid: Borrow and dereference are in the SAME scope (same block in MIR terms)
    // - Invalid: Borrow is in inner scope, dereference is in outer scope (different blocks)
    //
    // Additionally, we check if StorageDead happens before the dereference.

    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            let deref_loc = Location {
                block: block_id,
                statement: stmt_idx,
            };

            if let Instruction::Assign(_place, rvalue) = instr {
                if let Rvalue::Dereference(_, deref_place) = rvalue {
                    let deref_local = deref_place.local();
                    // Check if this dereference uses a borrowed reference

                    // Find which variable this reference was borrowed from (including through copy chain)
                    if let Some((borrowed_local, borrow_loc)) =
                        find_original_borrow(deref_local, &borrow_info, &copy_chain)
                    {
                        // Found the variable that was borrowed from
                        // Check if the borrowed variable dies AFTER the borrow but BEFORE the dereference
                        if let Some(die_loc) = storage_dead.get(&borrowed_local) {
                            // Determine if died before deref
                            let died_before_deref = if die_loc.block == borrow_loc.block {
                                // Same block check: die must be before deref statement
                                die_loc.statement < deref_loc.statement
                            } else {
                                // Cross-block check
                                // If the die block is earlier than the deref block, it died before the dereference.
                                // Typically, blocks flow linearly or structurally, so a die block < deref block
                                // inside the same function means it went out of scope (like an inner block ending).
                                die_loc.block < deref_loc.block
                                    || (die_loc.block == deref_loc.block
                                        && die_loc.statement < deref_loc.statement)
                            };

                            if died_before_deref {
                                errors.push(format!(
                                    "مؤشر معلق (Dangling Reference): المتغير المقترض {} انتهت صلاحيته وتم حذفه من الذاكرة (في {})، لكنك لا تزال تحاول استخدام المؤشر الخاص به (في {})! هذا غير آمن.",
                                    local_subject_ar(mir.locals.get(borrowed_local).and_then(|d| d.name.as_ref()), borrowed_local),
                                    die_loc.describe_ar(),
                                    deref_loc.describe_ar()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // ============================================================
    // Step 4: Check for returning borrowed references to local variables
    // This detects: fn foo() -> &T { let x = 5; return &x; }
    // ============================================================
    for (block_id, block) in mir.blocks.iter().enumerate() {
        // Check the terminator for Return
        if let Terminator::Return { value } = &block.terminator {
            if let Some(operand) = value {
                // Check if the return value is a borrow of a local variable
                if let Operand::Copy(_, place) = operand {
                    let return_local = place.local();

                    // Check if this local is a reference (borrow)
                    if let Some((borrowed_local, borrow_loc)) =
                        find_original_borrow(return_local, &borrow_info, &copy_chain)
                    {
                        // A borrow rooted at a reference-typed function parameter is
                        // derived from the caller's data, so it cannot dangle on return.
                        // A borrow rooted at an indirection-typed function parameter
                        // (reference or pointer) is derived from the caller's data,
                        // so it cannot dangle on return.
                        let is_ref_param = borrowed_local < mir.param_count
                            && mir
                                .locals
                                .get(borrowed_local)
                                .and_then(|l| semantic.type_id_to_shahin_type_opt(l.ty))
                                .map(|t| {
                                    matches!(t, ShahinType::Ref(..))
                                        || matches!(t, ShahinType::Pointer(..))
                                })
                                .unwrap_or(false);
                        if is_ref_param {
                            continue;
                        }

                        // Now check: does the borrowed_local die at or after the return?
                        if let Some(die_loc) = storage_dead.get(&borrowed_local) {
                            // Find the statement index of the return (last instruction)
                            let return_stmt_idx = block.instructions.len();
                            let return_loc = Location {
                                block: block_id,
                                statement: return_stmt_idx,
                            };

                            // The borrowed variable dies AFTER the borrow location
                            // but at or before the return location = DANGLING!
                            let dies_after_borrow = die_loc.block > borrow_loc.block
                                || (die_loc.block == borrow_loc.block
                                    && die_loc.statement >= borrow_loc.statement);

                            let dies_at_or_before_return = die_loc.block < return_loc.block
                                || (die_loc.block == return_loc.block
                                    && die_loc.statement <= return_loc.statement);

                            if dies_after_borrow && dies_at_or_before_return {
                                errors.push(format!(
                                    "مؤشر معلق (Dangling Reference): لا يمكن إرجاع مرجع لمتغير محلي! \
                                    المتغير {} يموت في {} لكن يُرجَع مرجع له في {}",
                                    local_subject_ar(mir.locals.get(borrowed_local).and_then(|d| d.name.as_ref()), borrowed_local),
                                    die_loc.describe_ar(),
                                    return_loc.describe_ar()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // ============================================================
    // Step 5: Check for mutation while there are active borrows (NLL-aware)
    // This detects: let x = 10; let r = &x; x = 20; // ERROR!
    // But allows: let x = 10; { let r = &x; } x = 20; // OK (borrow ended)
    // ============================================================
    // Build NLL analyzer for proper borrow end detection
    let mut nll_analyzer = NllAnalyzer::new();
    let nll_cfg = mir.build_cfg();
    nll_analyzer.analyze(mir, &nll_cfg);

    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                let assigned_local = place.local();
                let assign_loc = Location {
                    block: block_id,
                    statement: stmt_idx,
                };

                // Skip if this is a borrow instruction itself
                if matches!(rvalue, Rvalue::Borrow(_, _, _)) {
                    continue;
                }

                // Check each borrow on this variable using NLL end locations
                for (_ref_local, (borrowed_local, borrow_loc)) in &borrow_info {
                    if *borrowed_local != assigned_local {
                        continue;
                    }

                    // Borrow must have been created before this assignment
                    let borrow_before_assign = borrow_loc.block < assign_loc.block
                        || (borrow_loc.block == assign_loc.block
                            && borrow_loc.statement < assign_loc.statement);

                    if !borrow_before_assign {
                        continue;
                    }

                    // Use NLL to check if the borrow is still active at the assignment
                    // Find the borrow ID for this borrow_info entry
                    let borrow_still_active =
                        nll_analyzer.has_active_borrows_at(assigned_local, assign_loc);

                    if borrow_still_active {
                        errors.push(format!(
                            "خطأ ملكية: لا يمكن تعديل المتغير {} بينما توجد استعارة نشطة! \
                            تم إنشاء الاستعارة في {} ويتم التعديل في {}",
                            local_subject_ar(
                                mir.locals.get(assigned_local).and_then(|d| d.name.as_ref()),
                                assigned_local
                            ),
                            borrow_loc.describe_ar(),
                            assign_loc.describe_ar()
                        ));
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

    #[test]
    fn test_nll_analyzer_creation() {
        let analyzer = NllAnalyzer::new();
        assert!(analyzer.borrow_ends.is_empty());
    }

    /// Does `instr` read (use) `local`?
    fn instr_uses_local(instr: &Instruction, local: LocalId) -> bool {
        match instr {
            Instruction::Assign(_, rv) => {
                let mut used = Vec::new();
                NllAnalyzer::collect_used_locals_from_rvalue(rv, &mut used);
                used.contains(&local)
            }
            Instruction::Drop(place, _) => place.local() == local,
            _ => false,
        }
    }

    #[test]
    fn copy_argument_last_use_drops_on_normal_call_successor() {
        let sa = crate::semantic_arena::SemanticArena::new();
        let str_ty = sa.string_type();
        let mut mir = MirFunction::new();
        mir.add_local(str_ty, Mutability::Mutable, Some("temporary".into()));
        mir.add_local(sa.number_type(), Mutability::Mutable, None);
        let entry = mir.add_block();
        let consume = mir.add_block();
        let normal = mir.add_block();
        mir.entry = entry;
        mir.blocks[entry].terminator = Terminator::Call {
            func: Operand::Constant(sa.number_type(), Constant::String("make_owned".into())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), consume)),
            target: consume,
            unwind: consume,
            return_type: Some(str_ty),
        };
        mir.blocks[consume].terminator = Terminator::Call {
            func: Operand::Constant(sa.number_type(), Constant::String("consume_borrow".into())),
            args: vec![Operand::Copy(str_ty, Place::local_only(0))],
            destination: Some((Place::local_only(1), normal)),
            target: normal,
            unwind: normal,
            return_type: Some(sa.number_type()),
        };
        mir.blocks[normal].push_instruction(Instruction::StorageDead(0));
        mir.blocks[normal].terminator = Terminator::Return { value: None };

        let mut analyzer = NllAnalyzer::new();
        let cfg = mir.build_cfg();
        analyzer.analyze(&mir, &cfg);
        assert_eq!(
            analyzer.last_use.get(&0),
            Some(&Location {
                block: consume,
                statement: 0
            })
        );

        insert_automatic_drops(&mut mir, &sa);
        assert!(matches!(
            mir.blocks[normal].instructions.as_slice(),
            [Instruction::Drop(place, _), Instruction::StorageDead(0)] if place.is_simple() && place.local() == 0
        ));
    }

    #[test]
    fn automatic_drop_insertion_reanchors_call_terminator_boundary() {
        let sa = crate::semantic_arena::SemanticArena::new();
        let str_ty = sa.string_type();
        let mut mir = MirFunction::new();
        for name in ["l0", "l1", "l2", "l3", "call_arg"] {
            mir.add_local(str_ty, Mutability::Mutable, Some(name.into()));
        }
        let block = mir.add_block();
        let normal = mir.add_block();
        mir.entry = block;
        mir.blocks[block].push_instruction(Instruction::StorageLive(0));
        mir.blocks[block].push_instruction(Instruction::StorageLive(1));
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(0))),
        ));
        mir.blocks[block].push_instruction(Instruction::StorageLive(2));
        mir.blocks[block].push_instruction(Instruction::StorageLive(3));
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(3),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(2))),
        ));
        mir.blocks[block].push_instruction(Instruction::StorageLive(4));
        mir.blocks[block].terminator = Terminator::Call {
            func: Operand::Constant(sa.number_type(), Constant::String("take".into())),
            args: vec![Operand::Move(str_ty, Place::local_only(4))],
            destination: None,
            target: normal,
            unwind: normal,
            return_type: Some(sa.number_type()),
        };
        mir.blocks[normal].terminator = Terminator::Return { value: None };
        mir.move_records.push(crate::mir::MirMoveRecord {
            place: Place::local_only(4),
            ty: str_ty,
            location: Location {
                block,
                statement: 7,
            },
            terminal: false,
            fact: Some(crate::semantic_arena::FactId(0)),
        });

        insert_automatic_drops(&mut mir, &sa);

        assert!(mir.blocks[block].instructions.iter().any(
            |instruction| matches!(instruction, Instruction::Drop(place, _) if place.local() == 2)
        ));
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block,
                statement: mir.blocks[block].instructions.len()
            },
            "call-argument MoveFact must remain at the terminator boundary after an inserted Drop"
        );
    }

    #[test]
    fn string_temp_transferred_into_a_named_binding_is_not_dropped() {
        let sa = crate::semantic_arena::SemanticArena::new();
        let str_ty = sa.string_type();

        // A call result reaches a named binding through an anonymous temporary
        // and a shallow whole-place Copy. The binding owns the allocation; the
        // temporary must not be dropped (that would free the owner's value).
        let mut mir = MirFunction::new();
        mir.name = Some("string_transfer".to_string());
        mir.add_local(str_ty, Mutability::Mutable, Some("مالك".into()));
        mir.add_local(str_ty, Mutability::Mutable, None);
        let b = mir.add_block();
        mir.entry = b;
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(str_ty, Operand::Copy(str_ty, Place::local_only(1))),
        ));
        mir.blocks[b].push_instruction(Instruction::StorageDead(1));
        mir.blocks[b].terminator = Terminator::Return { value: None };

        insert_automatic_drops(&mut mir, &sa);

        assert!(
            !mir.blocks[b].instructions.iter().any(
                |instruction| matches!(instruction, Instruction::Drop(place, _)
                    if place.is_simple() && place.local() == 1)
            ),
            "the anonymous temporary handed its allocation to the named binding"
        );

        // Control: a NAMED source is not a compiler temporary; it keeps its own
        // destruction (the copy is an alias, not a transfer).
        let mut named = MirFunction::new();
        named.name = Some("string_alias".to_string());
        named.add_local(str_ty, Mutability::Mutable, Some("مالك".into()));
        named.add_local(str_ty, Mutability::Mutable, Some("مصدر".into()));
        let b = named.add_block();
        named.entry = b;
        named.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(str_ty, Operand::Copy(str_ty, Place::local_only(1))),
        ));
        named.blocks[b].push_instruction(Instruction::StorageDead(1));
        named.blocks[b].terminator = Terminator::Return { value: None };

        insert_automatic_drops(&mut named, &sa);

        assert!(
            named.blocks[b].instructions.iter().any(
                |instruction| matches!(instruction, Instruction::Drop(place, _)
                    if place.is_simple() && place.local() == 1)
            ),
            "a named source still owns its allocation"
        );
    }

    /// `نص_دمج(أ, ب)` consumes `أ`: the front end retires the handle, so the
    /// automatic drop scheduler must not free it a second time at scope exit.
    /// The destination owns the fresh allocation and is dropped exactly once.
    #[test]
    fn consumed_allocator_argument_is_not_dropped_again() {
        let sa = crate::semantic_arena::SemanticArena::new();
        let str_ty = sa.string_type();
        let mut mir = MirFunction::new();
        mir.name = Some("merge_consumes".to_string());
        mir.add_local(str_ty, Mutability::Mutable, Some("أ".into()));
        mir.add_local(str_ty, Mutability::Mutable, Some("ب".into()));
        let b = mir.add_block();
        let normal = mir.add_block();
        mir.entry = b;
        mir.blocks[b].terminator = Terminator::Call {
            func: Operand::Constant(
                sa.number_type(),
                Constant::String("shahin_str_merge".into()),
            ),
            args: vec![
                Operand::Copy(str_ty, Place::local_only(0)),
                Operand::Constant(str_ty, Constant::String("ب".into())),
            ],
            destination: Some((Place::local_only(1), normal)),
            target: normal,
            unwind: normal,
            return_type: Some(str_ty),
        };
        mir.blocks[normal].push_instruction(Instruction::StorageDead(0));
        mir.blocks[normal].push_instruction(Instruction::StorageDead(1));
        mir.blocks[normal].terminator = Terminator::Return { value: None };

        insert_automatic_drops(&mut mir, &sa);

        let dropped = |local: LocalId| {
            mir.blocks
                .iter()
                .flat_map(|b| &b.instructions)
                .any(|instruction| {
                    matches!(instruction, Instruction::Drop(place, _)
                    if place.is_simple() && place.local() == local)
                })
        };
        assert!(
            !dropped(0),
            "the merged handle was consumed by the allocator"
        );
        assert!(dropped(1), "the destination owns the fresh allocation");
    }

    /// F-MOVE2 regression -- two moves in ONE basic block.
    ///
    /// `insert_automatic_drops` computes `last_use` once, on the pre-insert MIR, and
    /// then inserts into the block it is mutating. Before the fix it inserted at those
    /// stale coordinates, so the first insertion shifted the block and the *second*
    /// drop landed on top of the instruction that was its last use -- the consuming
    /// `Move`. `drop_style_at` then saw the local as still initialised, kept the drop,
    /// and the following move was reported as a use-after-drop (a false Reject).
    #[test]
    fn f_move2_drop_of_second_move_is_not_scheduled_before_it() {
        let sa = crate::semantic_arena::SemanticArena::new();
        let str_ty = sa.string_type();

        let mut mir = MirFunction::new();
        mir.name = Some("f_move2".to_string());
        for name in ["l0", "l1", "l2", "l3"] {
            mir.add_local(str_ty, Mutability::Immutable, Some(name.to_string()));
        }
        let b = mir.add_block();
        mir.entry = b;
        // Mirrors `let l0 = ...; let l1 = l0; let l2 = ...; let l3 = l2;` -- the two
        // value-producing `Assign`s are omitted: drop insertion consults only reads.
        mir.blocks[b].push_instruction(Instruction::StorageLive(0));
        mir.blocks[b].push_instruction(Instruction::StorageLive(1));
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(0))),
        ));
        mir.blocks[b].push_instruction(Instruction::StorageLive(2));
        mir.blocks[b].push_instruction(Instruction::StorageLive(3));
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(3),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(2))),
        ));
        mir.blocks[b].terminator = Terminator::Return { value: None };

        insert_automatic_drops(&mut mir, &sa);

        // (1) The general invariant: no `Drop(L)` may be followed by a later use of L.
        for (i, instr) in mir.blocks[b].instructions.iter().enumerate() {
            if let Instruction::Drop(place, _) = instr {
                let l = place.local();
                assert!(
                    !mir.blocks[b].instructions[i + 1..]
                        .iter()
                        .any(|later| instr_uses_local(later, l)),
                    "F-MOVE2: Drop(local {}) at index {} is scheduled BEFORE a later use",
                    l,
                    i
                );
            }
        }

        // (2) The explicit shape: the drop of local 2 must come after the move that
        // consumes it (index 5 before insertion; idx 6 after the earlier drop shifted it).
        let move2 = mir.blocks[b]
            .instructions
            .iter()
            .position(|i| {
                matches!(i, Instruction::Assign(d, Rvalue::Use(_, Operand::Move(_, s)))
                    if d.local() == 3 && s.local() == 2)
            })
            .expect("the Move(local 2 -> local 3) must survive insertion");
        let drop2 = mir.blocks[b]
            .instructions
            .iter()
            .position(|i| matches!(i, Instruction::Drop(p, _) if p.local() == 2))
            .expect("a Drop of local 2 is expected");
        assert!(
            drop2 > move2,
            "F-MOVE2: Drop(local 2) at index {} must come AFTER its last use (the Move at index {})",
            drop2,
            move2
        );
    }

    // AO-CONDITIONAL-MOVE-FALSE-PATH-LEAK-01: the last use is a Move in
    // one arm. Its post-Move drop is dead, but that says nothing about the
    // allocation still owned by the arm that bypasses the Move.
    fn conditional_move_fixture() -> (crate::semantic_arena::SemanticArena, MirFunction) {
        let sa = crate::semantic_arena::SemanticArena::new();
        let text = sa.string_type();
        let mut mir = MirFunction::new();
        mir.param_count = 1;
        mir.add_local(sa.boolean_type(), Mutability::Immutable, Some("condition".into()));
        mir.add_local(text, Mutability::Immutable, Some("source".into()));
        mir.add_local(text, Mutability::Immutable, Some("destination".into()));
        for _ in 0..3 {
            mir.add_block();
        }
        mir.blocks[0].instructions = vec![
            Instruction::StorageLive(1),
            Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(text, Operand::Constant(text, Constant::String("payload".into()))),
            ),
        ];
        mir.blocks[0].terminator = Terminator::SwitchInt {
            discr: Operand::Copy(sa.boolean_type(), Place::local_only(0)),
            targets: vec![(1, 1)],
            otherwise: 2,
        };
        mir.blocks[1].instructions = vec![
            Instruction::StorageLive(2),
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(text, Operand::Move(text, Place::local_only(1))),
            ),
            Instruction::Drop(Place::local_only(2), crate::mir::DROP_ID_UNASSIGNED),
            Instruction::StorageDead(2),
        ];
        mir.blocks[1].terminator = Terminator::Goto(2);
        mir.blocks[2].instructions = vec![Instruction::StorageDead(1)];
        mir.blocks[2].terminator = Terminator::Return { value: None };
        (sa, mir)
    }

    fn conditional_move_path_drops(mir: &MirFunction, take_move: bool) -> Vec<LocalId> {
        let mut block = mir.entry;
        let mut drops = Vec::new();
        let mut visited = HashSet::new();
        loop {
            assert!(visited.insert(block), "fixture path must terminate");
            for instruction in &mir.blocks[block].instructions {
                if let Instruction::Drop(place, _) = instruction {
                    assert!(place.is_simple());
                    drops.push(place.local());
                }
            }
            block = match &mir.blocks[block].terminator {
                Terminator::SwitchInt { targets, otherwise, .. } => {
                    if take_move { targets[0].1 } else { *otherwise }
                }
                Terminator::Goto(target) => *target,
                Terminator::Return { .. } => return drops,
                other => panic!("unexpected fixture terminator: {other:?}"),
            };
        }
    }

    #[test]
    fn conditional_move_bypass_destroys_the_original_only_on_the_false_path() {
        let (sa, mut mir) = conditional_move_fixture();
        insert_automatic_drops(&mut mir, &sa);
        let (_, failed) = crate::drop_elaboration::elaborate_drops_reporting_failures(
            &mut mir, &sa, sa.boolean_type(),
        );
        assert!(!failed);
        assert_eq!(conditional_move_path_drops(&mir, false), vec![1],
            "bypassing the Move must still release the original allocation");
        assert_eq!(conditional_move_path_drops(&mir, true), vec![2],
            "the Move arm destroys only the destination, never the moved source");
    }

    #[test]
    fn conditional_move_bypass_preserves_shared_target_and_fact_anchors() {
        let (sa, mut mir) = conditional_move_fixture();
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(1),
            ty: sa.string_type(),
            location: Location { block: 1, statement: 1 },
            terminal: false,
            fact: Some(crate::semantic_arena::FactId(17)),
        });
        let instructions: Vec<_> = mir.blocks.iter().map(|b| format!("{:?}", b.instructions)).collect();
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 4);
        assert!(matches!(mir.blocks[0].terminator, Terminator::SwitchInt { otherwise: 3, .. }));
        assert!(matches!(mir.blocks[1].terminator, Terminator::Goto(2)));
        assert!(matches!(mir.blocks[3].terminator, Terminator::Goto(2)));
        for (block, before) in instructions.iter().enumerate() {
            assert_eq!(&format!("{:?}", mir.blocks[block].instructions), before);
        }
        assert_eq!(mir.move_records[0].location, Location { block: 1, statement: 1 });
        assert_eq!(mir.move_records[0].fact, Some(crate::semantic_arena::FactId(17)));
        assert_eq!(conditional_move_path_drops(&mir, false), vec![1]);
        assert_eq!(conditional_move_path_drops(&mir, true), vec![2]);
    }

    #[test]
    fn conditional_move_bypass_is_idempotent_after_elaboration() {
        let (sa, mut mir) = conditional_move_fixture();
        for _ in 0..2 {
            insert_automatic_drops(&mut mir, &sa);
            let (_, failed) = crate::drop_elaboration::elaborate_drops_reporting_failures(
                &mut mir, &sa, sa.boolean_type(),
            );
            assert!(!failed);
            assert_eq!(mir.blocks.len(), 4);
            assert_eq!(conditional_move_path_drops(&mir, false), vec![1]);
            assert_eq!(conditional_move_path_drops(&mir, true), vec![2]);
        }
    }

    #[test]
    fn conditional_move_bypass_does_not_split_two_move_arms() {
        let (sa, mut mir) = conditional_move_fixture();
        let second = mir.add_block();
        mir.blocks[second].instructions = mir.blocks[1].instructions.clone();
        mir.blocks[second].terminator = Terminator::Goto(2);
        if let Terminator::SwitchInt { otherwise, .. } = &mut mir.blocks[0].terminator {
            *otherwise = second;
        }
        assert!(is_conditional_text_move_owner(&mir, &sa, 1));
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 4);
        assert_eq!(conditional_move_path_drops(&mir, false), vec![2]);
        assert_eq!(conditional_move_path_drops(&mir, true), vec![2]);
    }

    #[test]
    fn conditional_move_bypass_does_not_destroy_before_a_join_read() {
        let (sa, mut mir) = conditional_move_fixture();
        let exit = mir.add_block();
        mir.blocks[exit].terminator = Terminator::Return { value: None };
        mir.blocks[2].instructions.clear();
        mir.blocks[2].terminator = Terminator::Call {
            func: Operand::Constant(sa.string_type(), Constant::String("print_str".into())),
            args: vec![Operand::Copy(sa.string_type(), Place::local_only(1))],
            destination: None, target: exit, unwind: exit, return_type: Some(sa.void_type()),
        };
        assert!(is_conditional_text_move_owner(&mir, &sa, 1));
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 4, "the illegal join read remains for the ownership checker");
    }

    #[test]
    fn conditional_move_bypass_requires_must_initialization() {
        // A forward diamond with the canonical entry block 0: the source text
        // is assigned on ONE incoming path of the fork only, so it is MaybeInit
        // (not MUST-init) at the fork. The bypass completion must refuse to
        // release a slot that is not definitely initialized on every path.
        // (Entry stays 0: MirCfg's dominator intersect uses raw block ids and
        // loops on a non-minimal entry — a separate latent defect, not this one.)
        let (sa, mut mir) = conditional_move_fixture();
        let text = sa.string_type();
        let fork = mir.add_block(); // 3
        let move_arm = mir.add_block(); // 4
        let join = mir.add_block(); // 5
        mir.entry = 0;
        mir.blocks[0].instructions = vec![];
        mir.blocks[0].terminator = Terminator::SwitchInt {
            discr: Operand::Copy(sa.boolean_type(), Place::local_only(0)),
            targets: vec![(1, 1)], otherwise: 2,
        };
        mir.blocks[1].instructions = vec![
            Instruction::StorageLive(1),
            Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(text, Operand::Constant(text, Constant::String("payload".into()))),
            ),
        ];
        mir.blocks[1].terminator = Terminator::Goto(fork);
        mir.blocks[2].instructions = vec![];
        mir.blocks[2].terminator = Terminator::Goto(fork);
        mir.blocks[fork].terminator = Terminator::SwitchInt {
            discr: Operand::Copy(sa.boolean_type(), Place::local_only(0)),
            targets: vec![(1, move_arm)], otherwise: join,
        };
        mir.blocks[move_arm].instructions = vec![
            Instruction::StorageLive(2),
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(text, Operand::Move(text, Place::local_only(1))),
            ),
            Instruction::Drop(Place::local_only(2), crate::mir::DROP_ID_UNASSIGNED),
            Instruction::StorageDead(2),
        ];
        mir.blocks[move_arm].terminator = Terminator::Goto(join);
        mir.blocks[join].instructions = vec![Instruction::StorageDead(1)];
        mir.blocks[join].terminator = Terminator::Return { value: None };
        assert!(is_conditional_text_move_owner(&mir, &sa, 1));
        assert!(!crate::ast_to_mir::definitely_initialized_locals_at_block_end(&mir, fork).contains(&1));
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 6, "MaybeInit is not permission to release a slot");
    }

    #[test]
    fn conditional_move_bypass_excludes_borrowed_referents() {
        let (mut sa, mut mir) = conditional_move_fixture();
        let reference = sa.ref_type(sa.string_type(), false);
        let holder = mir.add_local(reference, Mutability::Immutable, Some("holder".into()));
        mir.blocks[0].instructions.push(Instruction::Assign(
            Place::local_only(holder),
            Rvalue::Borrow(reference, BorrowKind::Shared, Place::local_only(1)),
        ));
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 3);
        // Also exclude a recorded borrow whose instruction has been transformed.
        mir.blocks[0].instructions.pop();
        mir.borrows.push(BorrowData {
            place: Place::local_only(1), kind: BorrowKind::Shared, region: 2,
            location: Location { block: 0, statement: 2 }, fact: None, origin: BorrowOrigin::Source,
        });
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 3);
    }

    #[test]
    fn conditional_move_bypass_excludes_partial_aggregate_ownership() {
        let (mut sa, mut mir) = conditional_move_fixture();
        let text = sa.string_type();
        let aggregate = sa.intern_shahin_type(&ShahinType::Struct(
            "Pair".into(), vec![("first".into(), ShahinType::Str), ("second".into(), ShahinType::Str)],
        ));
        mir.locals[1].ty = aggregate;
        mir.blocks[1].instructions[1] = Instruction::Assign(
            Place::local_only(2), Rvalue::Use(text, Operand::Move(text, Place::Local {
                local: 1, projection: vec![Projection::Field(0)],
            })),
        );
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 3);
    }

    #[test]
    fn conditional_move_bypass_excludes_redefinitions_aliases_and_parameters() {
        let (sa, original) = conditional_move_fixture();
        let mut rewritten = original.clone();
        rewritten.blocks[2].instructions.insert(0, original.blocks[0].instructions[1].clone());
        assert!(!is_conditional_text_move_owner(&rewritten, &sa, 1));
        let mut alias = original.clone();
        alias.blocks[1].instructions.insert(0, Instruction::Assign(
            Place::local_only(2), Rvalue::Use(sa.string_type(), Operand::Copy(sa.string_type(), Place::local_only(1))),
        ));
        assert!(!is_conditional_text_move_owner(&alias, &sa, 1));
        let mut parameter = original;
        parameter.param_count = 2;
        assert!(!is_conditional_text_move_owner(&parameter, &sa, 1));
    }

    #[test]
    fn conditional_move_bypass_deduplicates_switch_targets() {
        let (sa, mut mir) = conditional_move_fixture();
        if let Terminator::SwitchInt { targets, .. } = &mut mir.blocks[0].terminator {
            targets.push((2, 2));
            targets.push((3, 2));
        }
        complete_conditional_text_move_drops(&mut mir, &sa);
        assert_eq!(mir.blocks.len(), 4);
        assert_eq!(mir.blocks[3].instructions.len(), 1);
        assert!(matches!(&mir.blocks[0].terminator, Terminator::SwitchInt { targets, otherwise, .. }
            if targets == &vec![(1, 1), (2, 3), (3, 3)] && *otherwise == 3));
    }

    #[test]
    fn test_last_use_tracking() {
        let mut analyzer = NllAnalyzer::new();

        // Create simple MIR with a local
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Immutable, Some("x".to_string()));

        let block = mir.add_block();

        // Add instruction that uses local 0
        let place = Place::local_only(0);
        let operand = Operand::Copy(TypeId(0), place.clone());
        let rvalue = Rvalue::Use(TypeId(0), operand);
        mir.blocks[block].push_instruction(Instruction::Assign(place, rvalue));

        let cfg = ControlFlowGraph::new(1);
        analyzer.analyze(&mir, &cfg);

        // Should track last use of local 0
        assert!(analyzer.last_use.contains_key(&0));
    }

    #[test]
    fn test_borrow_end_from_last_use() {
        let mut analyzer = NllAnalyzer::new();

        // Create MIR with borrow
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Immutable, Some("x".to_string()));

        let _block = mir.add_block();

        // Add borrow
        let borrow_data = BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        };
        mir.add_borrow(borrow_data);

        let cfg = ControlFlowGraph::new(1);
        analyzer.analyze(&mir, &cfg);

        // Should have computed borrow end
        assert!(!analyzer.borrow_ends.is_empty());
    }

    #[test]
    fn test_can_mutate_after_borrow() {
        let mut analyzer = NllAnalyzer::new();

        // Borrow ends at block 1
        analyzer.borrow_ends.insert(
            0,
            Location {
                block: 1,
                statement: 0,
            },
        );

        // Can mutate at block 2 (after borrow ends)
        assert!(analyzer.can_mutate_at(
            0,
            Location {
                block: 2,
                statement: 0
            }
        ));

        // Cannot mutate at block 0 (before borrow ends)
        assert!(!analyzer.can_mutate_at(
            0,
            Location {
                block: 0,
                statement: 10
            }
        ));
    }

    #[test]
    fn test_is_dead_after_last_use() {
        let mut analyzer = NllAnalyzer::new();

        // Local is dead after statement 5 in block 1
        analyzer.dead_after.insert(
            0,
            Location {
                block: 1,
                statement: 5,
            },
        );

        // Dead at statement 6 in same block
        assert!(analyzer.is_dead_at(
            0,
            Location {
                block: 1,
                statement: 6
            }
        ));

        // Not dead at statement 4
        assert!(!analyzer.is_dead_at(
            0,
            Location {
                block: 1,
                statement: 4
            }
        ));
    }

    // ========================================================================
    // اختبارات نظام الملكية - Ownership System Tests
    // ========================================================================

    #[test]
    fn test_validate_moves_detects_double_use() {
        // Create MIR: y = move(z); x = move(z); (second move of z after it's already moved)
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("z".to_string()));
        mir.add_local(TypeId(0), Mutability::Mutable, Some("y".to_string()));
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        let place_z = Place::local_only(0);
        let place_y = Place::local_only(1);
        let place_x = Place::local_only(2);

        // y = move(z)  — move z into y
        mir.blocks[block].push_instruction(Instruction::Assign(
            place_y.clone(),
            Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), place_z.clone())),
        ));

        // x = move(z)  — use after move! z was already moved
        mir.blocks[block].push_instruction(Instruction::Assign(
            place_x.clone(),
            Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), place_z.clone())),
        ));

        let errors = validate_moves(&mir);
        // Should detect the use after move
        assert!(!errors.is_empty(), "Should detect use after move");
        // WP-D1: the condition speaks Arabic, names the place, and carries no
        // MIR `Debug` dump of the locations.
        assert!(
            errors[0].contains("استخدام متغير منقول") && errors[0].contains("'z'"),
            "unexpected wording: {}",
            errors[0]
        );
        assert!(
            !errors[0].contains("Location {"),
            "no Rust debug leak: {}",
            errors[0]
        );

        let violations = validate_move_violations(&mir);
        assert_eq!(
            violations.len(),
            1,
            "one condition, one violation: {violations:?}"
        );
        assert_eq!(violations[0].name.as_deref(), Some("z"));
        assert_eq!(violations[0].context, MoveUseContext::Assignment);
        assert_eq!(
            violations[0].used_at,
            Location {
                block: 0,
                statement: 1
            }
        );
        assert_eq!(
            violations[0].moved_at,
            Some(Location {
                block: 0,
                statement: 0
            }),
            "straight-line: the move site is known"
        );
    }

    #[test]
    fn test_validate_borrows_detects_conflict() {
        // Create MIR with two mutable borrows
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));

        let block = mir.add_block();
        let place = Place::local_only(0);

        // First mutable borrow
        mir.blocks[block].push_instruction(Instruction::Assign(
            place.clone(),
            Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, place.clone()),
        ));

        // Second mutable borrow (conflict!)
        mir.blocks[block].push_instruction(Instruction::Assign(
            place.clone(),
            Rvalue::Borrow(TypeId(0), BorrowKind::Mutable, place.clone()),
        ));

        // Add borrow data
        mir.add_borrow(BorrowData {
            place: place.clone(),
            kind: BorrowKind::Mutable,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });

        let errors = validate_borrows(&mir);
        // Should detect the conflict
        assert!(
            !errors.is_empty(),
            "Should detect mutable borrow conflict: {:?}",
            errors
        );
    }

    #[test]
    fn test_validate_ownership_comprehensive() {
        // Test the comprehensive validation
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("x".to_string()));
        mir.add_local(TypeId(0), Mutability::Mutable, Some("y".to_string()));

        let block = mir.add_block();
        let place_x = Place::local_only(0);
        let place_y = Place::local_only(1);

        // x = y (copy)
        mir.blocks[block].push_instruction(Instruction::Assign(
            place_x.clone(),
            Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), place_y.clone())),
        ));

        // This should pass validation
        let errors = validate_ownership(&mir);
        assert!(
            errors.is_empty(),
            "Basic ownership should pass: {:?}",
            errors
        );
    }

    #[test]
    fn test_move_semantics_with_strings() {
        // Test that strings are properly handled as Move types
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(0), Mutability::Mutable, Some("s".to_string()));

        let block = mir.add_block();
        let place = Place::local_only(0);

        // Assign a string (constant)
        mir.blocks[block].push_instruction(Instruction::Assign(
            place.clone(),
            Rvalue::Use(
                TypeId(0),
                Operand::Constant(TypeId(0), Constant::String("hello".to_string())),
            ),
        ));

        // Move the string
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1), // new local
            Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), place.clone())),
        ));

        // Try to use after move
        let _errors = validate_moves(&mir);
    }

    #[test]
    fn test_borrow_lifetime_tracking() {
        // Test NLL borrow lifetime tracking
        let mut analyzer = NllAnalyzer::new();

        // Setup: borrow from block 0, statement 0 ends at block 2
        analyzer.borrow_ends.insert(
            0,
            Location {
                block: 2,
                statement: 0,
            },
        );

        // Can mutate at block 3 (after borrow ends)
        assert!(analyzer.can_mutate_at(
            0,
            Location {
                block: 3,
                statement: 0
            }
        ));

        // Cannot mutate at block 1 (during borrow)
        assert!(!analyzer.can_mutate_at(
            0,
            Location {
                block: 1,
                statement: 5
            }
        ));
    }

    #[test]
    fn test_has_active_borrows() {
        let mut analyzer = NllAnalyzer::new();

        // Setup: local 0 has a borrow that ends at block 2
        analyzer.local_borrows.insert(0, vec![0]);
        analyzer.borrow_kinds.insert(0, BorrowKind::Shared);
        analyzer.borrow_ends.insert(
            0,
            Location {
                block: 2,
                statement: 0,
            },
        );

        // Should have active borrows at block 1
        assert!(analyzer.has_active_borrows_at(
            0,
            Location {
                block: 1,
                statement: 0
            }
        ));

        // Should not have active borrows at block 3
        assert!(!analyzer.has_active_borrows_at(
            0,
            Location {
                block: 3,
                statement: 0
            }
        ));
    }

    #[test]
    fn test_has_mutable_borrows() {
        let mut analyzer = NllAnalyzer::new();

        // Setup: local 0 has a mutable borrow that ends at block 2
        analyzer.local_borrows.insert(0, vec![0]);
        analyzer.borrow_kinds.insert(0, BorrowKind::Mutable);
        analyzer.borrow_ends.insert(
            0,
            Location {
                block: 2,
                statement: 0,
            },
        );

        // Should have mutable borrows at block 1
        assert!(analyzer.has_mutable_borrows_at(
            0,
            Location {
                block: 1,
                statement: 0
            }
        ));

        // Should not have mutable borrows at block 3
        assert!(!analyzer.has_mutable_borrows_at(
            0,
            Location {
                block: 3,
                statement: 0
            }
        ));
    }

    #[test]
    fn test_is_storage_live() {
        let mut analyzer = NllAnalyzer::new();

        // Setup: local 0 is live from block 0 to block 2
        analyzer.storage_live.insert(
            0,
            Location {
                block: 0,
                statement: 0,
            },
        );
        analyzer.storage_dead.insert(
            0,
            Location {
                block: 2,
                statement: 0,
            },
        );

        // Should be live at block 1
        assert!(analyzer.is_storage_live_at(
            0,
            Location {
                block: 1,
                statement: 0
            }
        ));

        // Should not be live at block 3
        assert!(!analyzer.is_storage_live_at(
            0,
            Location {
                block: 3,
                statement: 0
            }
        ));
    }
}

/// Schedule destruction for a destructor-bearing local whose last write is
/// followed only by the `StorageDead` run that closes its scope.
///
/// `insert_automatic_drops` places a drop (or none, when the value is
/// transferred) after the local's last USE. Two shapes escape that:
///  * the value is written inside a guarded scope (`اذا`/loop) into a local
///    declared outside it, so the walk's last-use point is not the path that
///    initialized it;
///  * the value is never read at all, so it has no last-use point and the
///    fallback only looks at return blocks.
///
/// Both end with the local's own `StorageDead` closing the scope while the value
/// is still there. That statement is therefore the candidate site. Whether the
/// local is really initialized on that path is drop elaboration's question, not
/// this pass's: the scheduled site is pruned where the per-point state says the
/// local holds nothing.
pub fn insert_escape_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena) {
    // Only a drop STATEMENT placed by the last-use walk counts as a schedule;
    // `drop_records` are the consumer's committed view and do not exist yet.
    let mut scheduled: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
    for block in &mir.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                let local = place.local();
                scheduled.insert(local);
            }
        }
    }

    let mut candidates: Vec<LocalId> = Vec::new();
    for (local, declaration) in mir.locals.iter().enumerate() {
        if scheduled.contains(&local) || !needs_drop(&declaration.ty, semantic) {
            continue;
        }
        // By-value parameters are CALLER memory: the caller destroys them, not
        // this frame (see `insert_automatic_drops`).
        if local < mir.param_count {
            continue;
        }
        // An owning temporary copied into a named binding is not a leave-scope
        // destruction candidate: the binding owns the shared handle. This is
        // the same ownership-transfer judgement `insert_automatic_drops` makes;
        // without it the escape pass re-creates the temporary's drop that the
        // last-use walk deliberately skipped (a double free of `ع = س.اسم`).
        if transfers_owned_value_into_destination(mir, semantic, local) {
            continue;
        }
        // A `مصفوفة_اضف` result temporary aliases the array argument; it is a
        // view, not an owner, so the scope sweep must not destroy it.
        if call_result_aliases_array_argument(mir, local) {
            continue;
        }
        let written = mir.blocks.iter().any(|block| {
            block
                .instructions
                .iter()
                .any(|instruction| match instruction {
                    Instruction::Assign(place, _)
                        if place.local() == local && place.is_simple() =>
                    {
                        true
                    }
                    // A projected field store of a MOVED value installs ownership
                    // into this local: the aggregate now owns the value it holds
                    // (the source is nulled by the emitter), so the local is a
                    // destruction candidate even though it was never assigned as a
                    // whole.
                    Instruction::Assign(place, Rvalue::Use(_, Operand::Move(_, source)))
                        if place.local() == local
                            && !place.projection().is_empty()
                            && source.local() != local =>
                    {
                        true
                    }
                    _ => false,
                })
        });
        if std::env::var_os("SHAHIN_CAND_DBG").is_some() {
            let mut t = std::fs::read_to_string("cand_dbg.txt").unwrap_or_default();
            t.push_str(&format!(
                "fn={:?} local={} ty={} needs={} written={} scheduled={}\n",
                mir.name,
                local,
                declaration.ty.0,
                needs_drop(&declaration.ty, semantic),
                written,
                scheduled.contains(&local)
            ));
            std::fs::write("cand_dbg.txt", t).ok();
        }
        if written {
            candidates.push(local);
        }
    }

    // Elaboration sees the executable END of each block as the terminator
    // boundary, i.e. index == instruction count, so a drop appended to the end
    // of a block is exactly what its state machine evaluates.
    for local in candidates {
        // Site: the END of the last block (in layout order) that reads the value.
        //
        // That block consumes the value: the read is where it is still live, and
        // the destruction belongs immediately after it. Using a block that only
        // writes the value would destroy it while a later block still reads it.
        // "After the last read" is exactly the address the last-use walk would
        // have chosen — it simply did not reach this path.
        // A terminator operand read is still a read: `Return Expr(local)` — for
        // example a `Move` back to the caller — is the value's LAST use, and a
        // drop placed among the block's instructions would run before it.
        let read_blocks: Vec<usize> = mir
            .blocks
            .iter()
            .filter(|block| {
                block
                    .instructions
                    .iter()
                    .any(|instruction| match instruction {
                        Instruction::Assign(place, rvalue) => {
                            place.local() != local && rvalue_reads(rvalue, local)
                        }
                        _ => false,
                    })
                    || terminator_reads_local(&block.terminator, local)
            })
            .map(|block| block.id)
            .collect();
        let last_block_mentioning = mir
            .blocks
            .iter()
            .rev()
            .find(|block| {
                block
                    .instructions
                    .iter()
                    .any(|instruction| match instruction {
                        Instruction::Assign(place, rvalue) => {
                            place.local() == local || rvalue_reads(rvalue, local)
                        }
                        Instruction::Drop(place, _) => place.local() == local,
                        _ => false,
                    })
                    || terminator_reads_local(&block.terminator, local)
            })
            .map(|block| block.id);
        // A value that is written but never read is destroyed at the end of the
        // block that leaves its scope.
        let target = read_blocks.iter().copied().max().or(last_block_mentioning);
        let Some(block) = target else {
            continue;
        };

        // A block whose TERMINATOR transfers the value (a `Return` of the local,
        // or the local passed by value to a call) hands ownership to the
        // caller/callee. The value escapes; a drop appended before that
        // terminator would destroy storage the receiver still owns — exactly the
        // double free this pass exists to prevent.
        if let Some(target_block) = mir.blocks.get(block) {
            if terminator_transfers_local(&target_block.terminator, local) {
                continue;
            }
        }

        // The chosen block's terminator itself reads the value (a by-value call
        // argument, a condition, ...). An in-block drop would run BEFORE that
        // read, destroying a value the terminator still uses. When the read is a
        // call argument the value survives the call and the normal continuation
        // is the correct destruction site (the same site the last-use walk uses);
        // any other read keeps the value owned past the block, where this pass
        // has no statement to anchor a site to.
        let terminator_reads = mir
            .blocks
            .get(block)
            .is_some_and(|b| terminator_reads_local(&b.terminator, local));
        if terminator_reads {
            let call_target = match mir.blocks.get(block).map(|b| &b.terminator) {
                Some(Terminator::Call { target, .. }) => Some(*target),
                _ => None,
            };
            let Some(target_block) = call_target.filter(|&t| t < mir.blocks.len()) else {
                continue;
            };
            let Some(target) = mir.blocks.get(target_block) else {
                continue;
            };
            if target.instructions.iter().any(|instruction| {
                matches!(instruction, Instruction::Drop(place, _) if place.local() == local)
            }) {
                continue;
            }
            let existing_len = target.instructions.len();
            let block_ref = mir.blocks.get_mut(target_block).expect("block exists");
            block_ref.instructions.insert(
                0,
                Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
            );
            // The continuation may be shared with paths that never initialized
            // the local; elaboration prunes the site there.
            mir.escape_drop_sites
                .entry(local)
                .or_default()
                .push((target_block, 0));
            let map: Vec<Option<usize>> = (0..existing_len)
                .map(|original| Some(original + 1))
                .chain(std::iter::once(Some(existing_len + 1)))
                .collect();
            mir.apply_statement_remap(&[(target_block, map)]);
            continue;
        }

        // Within that block the site is the first statement after the last read.
        let Some(current) = mir.blocks.get(block) else {
            continue;
        };
        let after_last_read = current
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| match instruction {
                Instruction::Assign(place, rvalue) => {
                    place.local() != local && rvalue_reads(rvalue, local)
                }
                _ => false,
            })
            .map(|(idx, _)| idx + 1)
            .max();
        let existing_len = current.instructions.len();
        let idx = after_last_read.unwrap_or(existing_len);
        if current
            .instructions
            .iter()
            .any(|instruction| matches!(instruction, Instruction::Drop(place, _) if place.local() == local))
        {
            continue;
        }
        let block_ref = mir.blocks.get_mut(block).expect("block exists");
        block_ref.instructions.insert(
            idx,
            Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
        );
        // A site this pass scheduled may prune itself where the path holds
        // nothing; a last-use site never can.
        mir.escape_drop_sites
            .entry(local)
            .or_default()
            .push((block, idx));
        let map: Vec<Option<usize>> = (0..existing_len)
            .map(|original| {
                Some(if original >= idx {
                    original + 1
                } else {
                    original
                })
            })
            .chain(std::iter::once(Some(existing_len + 1)))
            .collect();
        mir.apply_statement_remap(&[(block, map)]);
    }
}

/// Does this terminator move `local` out of the function's ownership — either
/// back to the caller (`Return`) or into a callee (by-value argument)?
fn terminator_transfers_local(terminator: &Terminator, local: LocalId) -> bool {
    let transfers = |op: &Operand| matches!(op, Operand::Move(_, place) if place.local() == local && place.is_simple());
    let consumes_first = |func: &Operand| {
        // A consume-plus-mint allocator (`shahin_str_merge`) frees its first
        // argument. The operand stays a `Copy` (a fact-less `Move` would be a
        // false Move at the Gate), but ownership leaves the caller all the same:
        // the backend passes the local's own pointer and the callee destroys it.
        matches!(
            func,
            Operand::Constant(_, Constant::String(sym))
                if crate::ownership_gate::DBLFREE_CONSUMING_ALLOC_SYMBOLS
                    .contains(&sym.as_str())
        )
    };
    let consumed = |args: &[Operand]| {
        matches!(
            args.first(),
            Some(Operand::Copy(_, place) | Operand::Move(_, place))
                if place.local() == local && place.is_simple()
        )
    };
    match terminator {
        Terminator::Return { value: Some(value) } => transfers(value),
        Terminator::Call { func, args, .. } => {
            args.iter().any(transfers) || (consumes_first(func) && consumed(args))
        }
        Terminator::TailCall { args, .. } => args.iter().any(transfers),
        _ => false,
    }
}

/// Does this terminator read `local` (any operand, copy or move)?
fn terminator_reads_local(terminator: &Terminator, local: LocalId) -> bool {
    let reads = |op: &Operand| matches!(op, Operand::Copy(_, p) | Operand::Move(_, p) if p.local() == local);
    match terminator {
        Terminator::SwitchInt { discr, .. } => reads(discr),
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args, .. } => {
            reads(func) || args.iter().any(reads)
        }
        Terminator::Return { value: Some(value) }
        | Terminator::Throw { value, .. }
        | Terminator::Yield { value, .. } => reads(value),
        Terminator::DropAndContinue(place, _) => place.local() == local,
        Terminator::InlineAsm { operands, .. } => operands.iter().any(|operand| match operand {
            InlineAsmOperand::In { value, .. }
            | InlineAsmOperand::InOut {
                in_value: value, ..
            } => reads(value),
            InlineAsmOperand::Out {
                place: Some(place), ..
            } => place.local() == local,
            _ => false,
        }),
        _ => false,
    }
}

/// A plain `dest = source` copy/move (no aggregate rebuild, no arithmetic).
fn rvalue_is_plain_use(rvalue: &Rvalue) -> bool {
    matches!(rvalue, Rvalue::Use(_, _) | Rvalue::FieldAccess { .. })
}

/// Does `rvalue` read `local` anywhere (any operand, including moves)?
fn rvalue_reads(rvalue: &Rvalue, local: LocalId) -> bool {
    let reads = |op: &Operand| matches!(op, Operand::Copy(_, p) | Operand::Move(_, p) if p.local() == local);
    match rvalue {
        Rvalue::Use(_, op) => reads(op),
        Rvalue::BinaryOp(_, _, a, b) => reads(a) || reads(b),
        Rvalue::UnaryOp(_, _, a) => reads(a),
        Rvalue::Cast(_, op, _) => reads(op),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => place.local() == local,
        Rvalue::FieldAccess { object, .. } => reads(object),
        Rvalue::StructConstruct { fields, .. } => fields.iter().any(|(_, op)| reads(op)),
        Rvalue::VirtualCall { args, .. } => args.iter().any(|op| reads(op)),
    }
}
