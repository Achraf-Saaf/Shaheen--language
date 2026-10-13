//! # Drop Elaboration — تنفيذ الإسقاط المتقدم
//!
//! Based on Rust's `elaborate_drops.rs` and `elaborate_drop.rs`.
//!
//! This module converts simple Drop instructions into conditional drops
//! based on initialization state. It tracks which variables are:
//! - **Initialized**: Always initialized → unconditional drop (Static)
//! - **Moved**: Never initialized → no drop (Dead)
//! - **Maybe-initialized**: Conditionally initialized → drop with flag check (Conditional)
//! - **Partially moved**: Some fields moved → open drop per field (Open)
//!
//! ## Algorithm (from Rust):
//! 1. Build initialization dataflow (MaybeInitializedPlaces)
//! 2. For each Drop instruction in MIR:
//!    - Determine DropStyle based on init state
//!    - Dead → remove drop (goto target)
//!    - Static → keep unconditional drop
//!    - Conditional → insert drop flag + check before drop
//!    - Open → expand to field-level drops
//! 3. Insert drop flag assignments at move/assignment points
//! 4. Initialize all drop flags to `true` at function entry

use crate::mir::*;
use std::collections::{HashMap, HashSet};

/// How a value should be dropped (from Rust's DropStyle)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropStyle {
    /// Value is already dead (moved/uninitialized) — skip drop
    Dead,
    /// Value is always initialized — unconditional drop
    Static,
    /// Value may or may not be initialized — check drop flag
    Conditional,
    /// Only some fields need dropping (partial move) — expand field-by-field
    Open,
}

/// Which drop flags to affect (from Rust's DropFlagMode)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropFlagMode {
    /// Only the top-level flag
    Shallow,
    /// All nested flags (fields, elements)
    Deep,
}

/// State of a drop flag
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropFlagState {
    /// Value is present (initialized)
    Present,
    /// Value is absent (moved/uninitialized)
    Absent,
}

impl DropFlagState {
    pub fn value(self) -> bool {
        matches!(self, DropFlagState::Present)
    }
}

/// Initialization state of a variable at a program point
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitState {
    /// Definitely initialized
    Init,
    /// Definitely moved (uninitialized)
    Uninit,
    /// Maybe initialized (depends on control flow)
    MaybeInit,
}

/// AO-DROP-SCHEDULE-FIX-01 (S2): whole-local initialization state at a single
/// program point, produced by a forward CFG dataflow.
///
/// Only *whole-local* availability is tracked per point. Partial (field-level)
/// moves keep their existing final-state treatment — see the Open disposition
/// in the closure report; per-point partial-move soundness is NOT claimed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PointState {
    /// Whole-local initialization state. Seeded for every local at entry.
    locals: HashMap<LocalId, InitState>,
}

/// Lattice join: equal states stay, differing states become `MaybeInit`.
fn join_init_state(a: InitState, b: InitState) -> InitState {
    if a == b {
        a
    } else {
        InitState::MaybeInit
    }
}

/// Pointwise join of two program-point states. A local missing from one side is
/// treated as `Init` (conservative: keep, never silently prune).
fn join_point_state(a: &PointState, b: &PointState) -> PointState {
    let mut locals: HashMap<LocalId, InitState> = HashMap::new();
    let mut keys: Vec<LocalId> = a.locals.keys().chain(b.locals.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    for k in keys {
        let av = a.locals.get(&k).copied().unwrap_or(InitState::Init);
        let bv = b.locals.get(&k).copied().unwrap_or(InitState::Init);
        locals.insert(k, join_init_state(av, bv));
    }
    PointState { locals }
}

/// Drop elaboration context
pub struct DropElaboration<'tcx> {
    /// Map from LocalId to its initialization state
    init_states: HashMap<LocalId, InitState>,
    /// Map from (LocalId, FieldId) to field-level initialization state
    field_init_states: HashMap<(LocalId, FieldId), InitState>,
    /// Set of struct-typed locals that have at least one field moved out
    partially_moved_locals: HashSet<LocalId>,
    /// Drop flags: LocalId → drop flag variable name
    drop_flags: HashMap<LocalId, LocalId>,
    /// Per-field drop flags: (LocalId, FieldId) → drop flag variable name
    field_drop_flags: HashMap<(LocalId, FieldId), LocalId>,
    /// Set of locals that have been moved
    moved_locals: HashSet<LocalId>,
    /// Set of locals that need drop flags (conditionally initialized)
    needs_flag: HashSet<LocalId>,
    /// Next available local ID for drop flags
    next_flag_id: LocalId,
    /// Semantic arena for struct field lookups (E3.3: replaced TypeContext)
    semantic: &'tcx crate::semantic_arena::SemanticArena,
    /// Cached bool TypeId for drop flags
    bool_type: TypeId,
    /// Dataflow-based move tracking (built from MIR for supplementary analysis)
    move_data: Option<crate::move_tracking::MoveData>,
    /// AO-DROP-SCHEDULE-FIX-01 (S2): per-program-point whole-local
    /// initialization state, computed by a forward CFG dataflow. The key is the
    /// point *before* the instruction at `(block, statement)`. A location
    /// absent from the map is unreachable/unknown and is handled conservatively
    /// (no pruning). This is the authoritative input to the drop-pruning
    /// decision; `init_states` remains a summary for the manual/unit surface
    /// and as a fallback.
    point_states: HashMap<Location, PointState>,
}

impl<'tcx> DropElaboration<'tcx> {
    /// E3.3: Uses SemanticArena instead of TypeContext.
    pub fn new(mir_local_count: usize, semantic: &'tcx crate::semantic_arena::SemanticArena, bool_type: TypeId) -> Self {
        Self {
            init_states: HashMap::new(),
            field_init_states: HashMap::new(),
            partially_moved_locals: HashSet::new(),
            drop_flags: HashMap::new(),
            field_drop_flags: HashMap::new(),
            moved_locals: HashSet::new(),
            needs_flag: HashSet::new(),
            next_flag_id: mir_local_count + 10000,
            semantic,
            bool_type,
            move_data: None,
            point_states: HashMap::new(),
        }
    }

    /// Build dataflow-based move tracking from MIR for supplementary analysis
    pub fn build_move_data(&mut self, mir: &MirFunction) {
        self.move_data = Some(crate::move_tracking::MoveData::build_from_mir(mir));
    }

    /// Determine the DropStyle for a variable based on initialization state
    /// This is the core of Rust's drop_style() function
    pub fn drop_style(&self, local_id: LocalId) -> DropStyle {
        // Check for partial moves first — if any field of this struct was moved,
        // use Open to expand to per-field drops (skipping moved fields)
        if self.partially_moved_locals.contains(&local_id) {
            return DropStyle::Open;
        }

        match self.init_states.get(&local_id) {
            Some(InitState::Init) => DropStyle::Static,
            Some(InitState::Uninit) => DropStyle::Dead,
            Some(InitState::MaybeInit) => DropStyle::Conditional,
            None => {
                // Unknown state — conservative: Static (always drop)
                // This is safe because dropping an already-dropped value
                // with our null check is a no-op
                DropStyle::Static
            }
        }
    }

    /// AO-DROP-SCHEDULE-FIX-01 (S2): drop style based on the state at the
    /// *actual* drop point, not a single global final state.
    ///
    /// Partial moves keep their existing treatment (`partially_moved_locals` →
    /// `Open`); the per-point refinement applies to whole-local state only. An
    /// unknown/unreachable point falls back to the conservative `drop_style`,
    /// which never prunes.
    pub fn drop_style_at(&self, local_id: LocalId, location: Location) -> DropStyle {
        if self.partially_moved_locals.contains(&local_id) {
            return DropStyle::Open;
        }
        if let Some(state) = self.point_states.get(&location) {
            if let Some(st) = state.locals.get(&local_id) {
                return match st {
                    InitState::Init => DropStyle::Static,
                    InitState::Uninit => DropStyle::Dead,
                    InitState::MaybeInit => DropStyle::Conditional,
                };
            }
        }
        self.drop_style(local_id)
    }

    /// AO-DROP-SCHEDULE-FIX-01 (S2): the state of `local_id` at `location`, if
    /// the point is reachable. Exposed for regression tests.
    pub fn state_at(&self, location: Location, local_id: LocalId) -> Option<InitState> {
        self.point_states
            .get(&location)
            .and_then(|s| s.locals.get(&local_id).copied())
    }

    // ========================================================================
    // AO-DROP-SCHEDULE-FIX-01 (S2): control-flow-correct per-point analysis
    // ========================================================================

    /// Entry state: parameters are initialized; every other local is not, until
    /// an `Assign` initializes it on the path.
    fn entry_state(&self, mir: &MirFunction) -> PointState {
        let mut locals = HashMap::new();
        for id in 0..mir.locals.len() {
            let st = if id < mir.param_count {
                InitState::Init
            } else {
                InitState::Uninit
            };
            locals.insert(id, st);
        }
        PointState { locals }
    }

    /// Apply the transfer function for one instruction (in program order).
    fn transfer_instr(st: &mut PointState, instr: &Instruction) {
        match instr {
            // I1: storage markers are liveness only — no value change.
            Instruction::StorageLive(_) | Instruction::StorageDead(_) => {}
            Instruction::Assign(place, rvalue) => {
                // I2: a move uninitializes exactly its place.
                Self::apply_rvalue_moves(st, rvalue);
                // I2: an assignment (re)initializes its destination.
                if place.is_simple() {
                    st.locals.insert(place.local(), InitState::Init);
                }
            }
            Instruction::Drop(place) => {
                // I3: destruction consumes its place.
                if place.is_simple() {
                    st.locals.insert(place.local(), InitState::Uninit);
                }
            }
        }
    }

    /// Mark every whole-local source moved by `rvalue` as `Uninit`.
    fn apply_rvalue_moves(st: &mut PointState, rvalue: &Rvalue) {
        let mut mark = |place: &Place| {
            if place.is_simple() {
                st.locals.insert(place.local(), InitState::Uninit);
            }
        };
        match rvalue {
            Rvalue::Use(_, Operand::Move(_, p)) => mark(p),
            Rvalue::Use(_, _) => {}
            Rvalue::FieldAccess { object, .. } => {
                if let Operand::Move(_, p) = object {
                    mark(p);
                }
            }
            Rvalue::StructConstruct { fields, .. } => {
                for (_, op) in fields {
                    if let Operand::Move(_, p) = op {
                        mark(p);
                    }
                }
            }
            Rvalue::BinaryOp(_, _, a, b) => {
                if let Operand::Move(_, p) = a {
                    mark(p);
                }
                if let Operand::Move(_, p) = b {
                    mark(p);
                }
            }
            Rvalue::UnaryOp(_, _, a) => {
                if let Operand::Move(_, p) = a {
                    mark(p);
                }
            }
            Rvalue::Cast(_, op, _) => {
                if let Operand::Move(_, p) = op {
                    mark(p);
                }
            }
            Rvalue::VirtualCall { args, .. } => {
                for op in args {
                    if let Operand::Move(_, p) = op {
                        mark(p);
                    }
                }
            }
            Rvalue::Borrow(_, _, _) | Rvalue::Dereference(_, _) => {}
        }
    }

    /// Run the transfer function over a whole block.
    fn transfer_block(&self, in_state: &PointState, block: &BasicBlock) -> PointState {
        let mut st = in_state.clone();
        for instr in &block.instructions {
            Self::transfer_instr(&mut st, instr);
        }
        st
    }

    /// Forward CFG dataflow (worklist to fixpoint) computing the whole-local
    /// initialization state at every instruction point.
    fn compute_point_states(&mut self, mir: &MirFunction) {
        self.point_states.clear();
        let n = mir.blocks.len();
        if n == 0 {
            return;
        }

        let cfg = mir.build_cfg();
        let mut block_in: Vec<Option<PointState>> = vec![None; n];
        let mut block_out: Vec<Option<PointState>> = vec![None; n];

        if mir.entry < n {
            block_in[mir.entry] = Some(self.entry_state(mir));
        }

        let mut work: Vec<BlockId> = Vec::new();
        if mir.entry < n {
            work.push(mir.entry);
        }

        while let Some(b) = work.pop() {
            let in_state = match &block_in[b] {
                Some(s) => s.clone(),
                None => continue,
            };
            let out_state = self.transfer_block(&in_state, &mir.blocks[b]);
            if block_out[b].as_ref() != Some(&out_state) {
                block_out[b] = Some(out_state.clone());
                for &s in cfg.successors(b) {
                    if s >= n {
                        continue;
                    }
                    let merged = match &block_in[s] {
                        None => out_state.clone(),
                        Some(prev) => join_point_state(prev, &out_state),
                    };
                    if block_in[s].as_ref() != Some(&merged) {
                        block_in[s] = Some(merged);
                        work.push(s);
                    }
                }
            }
        }

        // Record the "before" state at each instruction point.
        for block in &mir.blocks {
            if let Some(in_state) = block_in.get(block.id).and_then(|s| s.as_ref()) {
                let mut cur = in_state.clone();
                for (k, instr) in block.instructions.iter().enumerate() {
                    self.point_states.insert(
                        Location {
                            block: block.id,
                            statement: k,
                        },
                        cur.clone(),
                    );
                    Self::transfer_instr(&mut cur, instr);
                }
            }
        }
    }

    /// Mark a variable as moved
    pub fn mark_moved(&mut self, local_id: LocalId) {
        self.moved_locals.insert(local_id);
        self.init_states.insert(local_id, InitState::Uninit);
    }

    /// Mark a variable as initialized (after assignment)
    pub fn mark_initialized(&mut self, local_id: LocalId) {
        if self.moved_locals.contains(&local_id) {
            // Was moved, now re-initialized
            self.init_states.insert(local_id, InitState::MaybeInit);
            self.needs_flag.insert(local_id);
        } else {
            self.init_states.insert(local_id, InitState::Init);
        }
    }

    /// Mark a variable as maybe-initialized (after conditional branch merge)
    pub fn mark_maybe_initialized(&mut self, local_id: LocalId) {
        self.init_states.insert(local_id, InitState::MaybeInit);
        self.needs_flag.insert(local_id);
    }

    /// Get or create a drop flag for a variable
    pub fn get_or_create_drop_flag(&mut self, local_id: LocalId) -> LocalId {
        if let Some(&flag_id) = self.drop_flags.get(&local_id) {
            flag_id
        } else {
            let flag_id = self.next_flag_id;
            self.next_flag_id += 1;
            self.drop_flags.insert(local_id, flag_id);
            flag_id
        }
    }

    /// Check if a variable needs a drop flag
    pub fn needs_drop_flag(&self, local_id: LocalId) -> bool {
        self.needs_flag.contains(&local_id)
    }

    /// Get or create a per-field drop flag
    pub fn get_or_create_field_drop_flag(&mut self, local_id: LocalId, field_id: FieldId) -> LocalId {
        let key = (local_id, field_id);
        if let Some(&flag_id) = self.field_drop_flags.get(&key) {
            flag_id
        } else {
            let flag_id = self.next_flag_id;
            self.next_flag_id += 1;
            self.field_drop_flags.insert(key, flag_id);
            flag_id
        }
    }

    /// Check if a ShahinType needs dropping (struct, string, etc.)
    fn type_needs_drop(&self, ty: &crate::semantic::ShahinType) -> bool {
        match ty {
            crate::semantic::ShahinType::Number
            | crate::semantic::ShahinType::Int32
            | crate::semantic::ShahinType::Int64
            | crate::semantic::ShahinType::Float
            | crate::semantic::ShahinType::Float32
            | crate::semantic::ShahinType::Float64
            | crate::semantic::ShahinType::Boolean
            | crate::semantic::ShahinType::Char
            | crate::semantic::ShahinType::Byte
            | crate::semantic::ShahinType::Void
            | crate::semantic::ShahinType::Ref(_, _)
            | crate::semantic::ShahinType::Function(_, _)
            | crate::semantic::ShahinType::Unknown
            | crate::semantic::ShahinType::Send
            | crate::semantic::ShahinType::Sync => false,
            crate::semantic::ShahinType::Str => true,
            crate::semantic::ShahinType::Pointer(_) => true,
            crate::semantic::ShahinType::Array(..) => true,
            crate::semantic::ShahinType::Optional(inner) => self.type_needs_drop(inner),
            crate::semantic::ShahinType::Future(_) => true,
            crate::semantic::ShahinType::Region(_) => true,
            crate::semantic::ShahinType::Struct(_, fields) => {
                fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))
            }
            crate::semantic::ShahinType::Enum(_, variants) => {
                variants.iter().any(|v| {
                    v.fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))
                })
            }
            crate::semantic::ShahinType::TypeVar(_) | crate::semantic::ShahinType::Generic(_, _) => {
                true // conservative
            }
            crate::semantic::ShahinType::EnumVariant(_, _) => true,
            crate::semantic::ShahinType::TraitObject(_) => true, // Trait objects need drop (vtable + data)
        }
    }

    /// Save current state (for control flow branching)
    pub fn snapshot(&self) -> DropElaborationSnapshot {
        DropElaborationSnapshot {
            init_states: self.init_states.clone(),
            moved_locals: self.moved_locals.clone(),
            field_init_states: self.field_init_states.clone(),
            partially_moved_locals: self.partially_moved_locals.clone(),
        }
    }

    /// Merge two branch states (for if/else)
    /// A variable is:
    /// - Init if both branches have it Init
    /// - Uninit if both branches have it Uninit
    /// - MaybeInit otherwise (one branch has it, the other doesn't)
    pub fn merge_branches(
        &mut self,
        then_snap: &DropElaborationSnapshot,
        else_snap: &DropElaborationSnapshot,
    ) {
        let all_vars: HashSet<LocalId> = then_snap
            .init_states
            .keys()
            .chain(else_snap.init_states.keys())
            .copied()
            .collect();

        for var_id in all_vars {
            let then_state = then_snap
                .init_states
                .get(&var_id)
                .copied()
                .unwrap_or(InitState::Uninit);
            let else_state = else_snap
                .init_states
                .get(&var_id)
                .copied()
                .unwrap_or(InitState::Uninit);

            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => {
                    self.needs_flag.insert(var_id);
                    InitState::MaybeInit
                }
            };
            self.init_states.insert(var_id, merged);
        }

        // Merge field-level initialization states
        let all_field_keys: HashSet<(LocalId, FieldId)> = then_snap
            .field_init_states
            .keys()
            .chain(else_snap.field_init_states.keys())
            .copied()
            .collect();

        for field_key in all_field_keys {
            let then_state = then_snap
                .field_init_states
                .get(&field_key)
                .copied()
                .unwrap_or(InitState::Init); // Not in snapshot means Init (never moved)
            let else_state = else_snap
                .field_init_states
                .get(&field_key)
                .copied()
                .unwrap_or(InitState::Init);

            let merged = match (then_state, else_state) {
                (InitState::Init, InitState::Init) => InitState::Init,
                (InitState::Uninit, InitState::Uninit) => InitState::Uninit,
                _ => InitState::MaybeInit,
            };
            self.field_init_states.insert(field_key, merged);
        }

        // Recompute partially_moved_locals based on merged field states
        self.partially_moved_locals.clear();
        let mut seen_locals: HashSet<LocalId> = HashSet::new();
        for ((local, _), state) in &self.field_init_states {
            if *state != InitState::Init && seen_locals.insert(*local) {
                self.partially_moved_locals.insert(*local);
            }
        }
    }

    /// Elaborate drops in a MIR function
    /// This is the main entry point — equivalent to Rust's ElaborateDrops pass
    pub fn elaborate_function(&mut self, mir: &mut MirFunction) {
        // Phase 1: Collect initialization states from the MIR
        // (field/partial-move tracking; the whole-local `init_states` summary is
        // retained for the manual/unit surface and as a conservative fallback).
        self.collect_init_states(mir);

        // Phase 1b (AO-DROP-SCHEDULE-FIX-01 S2): control-flow-correct
        // per-program-point whole-local initialization state.
        self.compute_point_states(mir);

        // Phase 2: Elaborate each Drop instruction
        self.elaborate_drops_in_mir(mir);

        // Phase 3: Insert drop flag initializations at function entry
        self.insert_drop_flag_inits(mir);
    }

    /// Phase 1: Walk the MIR to collect initialization states
    fn collect_init_states(&mut self, mir: &MirFunction) {
        for block in &mir.blocks {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location { block: block.id, statement: stmt_idx };

                match instr {
                    Instruction::Assign(place, rvalue) => {
                        let local = place.local();
                        self.mark_initialized(local);

                        // Detect field re-initialization: assigning to a field of a struct
                        // (e.g., s.x = val after s.x was moved out)
                        let projections = place.projection();
                        if projections.len() == 1 {
                            if let Projection::Field(field_id) = projections[0] {
                                self.mark_field_reinitialized(local, field_id);
                            }
                        }

                        // Detect field access on struct locals — marks the struct's field as "moved out"
                        // so the struct-level drop will skip that field (avoid double-free)
                        if let Rvalue::FieldAccess { result_ty: _, object, field, struct_type } = rvalue {
                            if let Operand::Copy(_, base_place) = object {
                                let base_local = base_place.local();
                                if let Some(field_idx) = self.find_field_index(struct_type, field) {
                                    // Mark this specific field of the struct as uninit (moved out)
                                    self.mark_field_moved(base_local, field_idx);

                                    // Cross-validate with dataflow MoveData if available
                                    if let Some(ref md) = self.move_data {
                                        let field_place = Place::Local { local: base_local, projection: vec![Projection::Field(field_idx)] };
                                        if let Some(path_id) = md.find_path(&field_place) {
                                            if !md.is_moved(path_id) {
                                                // The field is not explicitly moved in the MIR dataflow,
                                                // but our manual tracking considers it moved. This is
                                                // expected because MoveData tracks explicit MIR moves,
                                                // while Shahin's partial moves are tracked through
                                                // FieldAccess + Operand::Move(_, result_tmp).
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Use MoveData to detect additional field-level moves from StructConstruct
                        // This catches cases where a struct field is consumed by construction
                        let detected_field_moves: Vec<(usize, u32)> = self.move_data.as_ref().map_or(Vec::new(), |md| {
                            let moves_at_loc = md.moves_at(&location);
                            moves_at_loc.iter().filter_map(|mov| {
                                let path = md.get_path(mov.path)?;
                                if path.place.projection().len() == 1 {
                                    if let Projection::Field(field_id) = path.place.projection()[0] {
                                        return Some((path.place.local(), field_id));
                                    }
                                }
                                None
                            }).collect()
                        });
                        for (local_id, field_id) in detected_field_moves {
                            self.mark_field_moved(local_id, field_id);
                        }
                    }
                    Instruction::StorageLive(_) => {
                        // Variable just came into scope — initialized by Assign
                    }
                    Instruction::StorageDead(_) => {
                        // AO-DROP-SCHEDULE-FIX-01 (S1): the end of a storage
                        // lifetime is NOT a move and must not change
                        // value-availability. (Previously this arm consulted the
                        // final `MoveData::is_moved` snapshot and called
                        // `mark_uninitialized`, which globally pruned a
                        // required drop.)
                    }
                    Instruction::Drop(place) => {
                        let local = place.local();
                        // If the variable was maybe-initialized, it needs a flag
                        if self.init_states.get(&local) == Some(&InitState::MaybeInit) {
                            self.needs_flag.insert(local);
                        }
                        // If dropping a field (Projection::Field), mark that field as uninit
                        for proj in place.projection() {
                            if let &Projection::Field(field_id) = proj {
                                self.mark_field_moved(local, field_id);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Mark a variable as uninitialized.
    ///
    /// AO-DROP-SCHEDULE-FIX-01: retained for the manual/unit surface and for a
    /// future per-point partial-move extension; the production pruning decision
    /// now uses `point_states` instead.
    #[allow(dead_code)]
    fn mark_uninitialized(&mut self, local: LocalId) {
        self.init_states.insert(local, InitState::Uninit);
        self.moved_locals.insert(local);
    }

    /// Look up field index by struct type name and field name
    /// E3.3: Uses SemanticArena instead of TypeContext.
    fn find_field_index(&self, struct_type_name: &str, field_name: &str) -> Option<FieldId> {
        let type_id = self.semantic.lookup_type_id_by_name(struct_type_name)?;
        if let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) = self.semantic.lookup_type_by_id(type_id) {
            let field_pairs: Vec<(String, crate::semantic::ShahinType)> = fields
                .iter()
                .map(|(fsym, ftid)| {
                    (self.semantic.pool().get(*fsym).to_string(),
                     self.semantic.type_id_to_shahin_type(*ftid))
                })
                .collect();
            field_pairs.iter().position(|(name, _)| name == field_name).map(|i| i as FieldId)
        } else {
            None
        }
    }

    /// Mark a field of a struct as moved out (partial move)
    fn mark_field_moved(&mut self, local: LocalId, field_id: FieldId) {
        self.field_init_states.insert((local, field_id), InitState::Uninit);
        self.partially_moved_locals.insert(local);
    }

    /// Mark a field of a struct as re-initialized (partial reinit)
    /// If all previously moved fields are now init, remove from partially_moved_locals
    fn mark_field_reinitialized(&mut self, local: LocalId, field_id: FieldId) {
        self.field_init_states.insert((local, field_id), InitState::Init);
        // Check if this struct still has any moved-out fields
        let any_still_moved = self.field_init_states.iter().any(|((l, _f), state)| {
            *l == local && *state == InitState::Uninit
        });
        if !any_still_moved {
            self.partially_moved_locals.remove(&local);
        }
    }

    /// Phase 2: Elaborate Drop instructions based on initialization state
    fn elaborate_drops_in_mir(&self, mir: &mut MirFunction) {
        for block in &mut mir.blocks {
            let mut new_instructions = Vec::new();

            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                if let Instruction::Drop(place) = instr {
                    let local = place.local();
                    // AO-DROP-SCHEDULE-FIX-01 (S2): decide from the state at
                    // THIS drop point, not a global final snapshot.
                    let style = self.drop_style_at(
                        local,
                        Location {
                            block: block.id,
                            statement: stmt_idx,
                        },
                    );

                    match style {
                        DropStyle::Dead => {
                            // Variable is definitely moved — skip drop entirely
                        }
                        DropStyle::Static => {
                            // Variable is definitely initialized — unconditional drop
                            new_instructions.push(instr.clone());
                        }
                        DropStyle::Conditional => {
                            // Variable may or may not be initialized
                            if let Some(&flag_id) = self.drop_flags.get(&local) {
                                let cond_reg = self.next_flag_id + 1000 + local;
                                let flag_place = Place::local_only(flag_id);
                                new_instructions.push(Instruction::Assign(
                                    Place::local_only(cond_reg),
                                    Rvalue::Use(self.bool_type, Operand::Copy(self.bool_type, flag_place)),
                                ));
                                new_instructions.push(instr.clone());
                                new_instructions.push(Instruction::Assign(
                                    Place::local_only(flag_id),
                                    Rvalue::Use(self.bool_type, Operand::Constant(self.bool_type, Constant::Bool(false))),
                                ));
                            } else {
                                new_instructions.push(instr.clone());
                            }
                        }
                        DropStyle::Open => {
                            // Partial move — expand to per-field conditional drops
                            // Look up the struct type of the dropped variable
                            if local >= mir.locals.len() {
                                new_instructions.push(instr.clone());
                                continue;
                            }
                            let local_decl = &mir.locals[local];
                            // E3.3: Uses SemanticArena instead of TypeContext.
                            let struct_fields = if let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) = self.semantic.lookup_type_by_id(local_decl.ty) {
                                fields
                                    .iter()
                                    .map(|(fsym, ftid)| {
                                        (self.semantic.pool().get(*fsym).to_string(),
                                         self.semantic.type_id_to_shahin_type(*ftid))
                                    })
                                    .collect::<Vec<_>>()
                            } else {
                                Vec::new()
                            };

                            if struct_fields.is_empty() {
                                // Not a struct or no fields — fallback to whole drop
                                new_instructions.push(instr.clone());
                                continue;
                            }

                            for (field_idx, (_field_name, field_type)) in struct_fields.iter().enumerate() {
                                if !self.type_needs_drop(field_type) {
                                    continue; // Skip fields that don't need dropping
                                }
                                let field_id = field_idx as FieldId;

                                // Skip fields that were moved out of the struct (partial move)
                                if self.field_init_states.get(&(local, field_id)) == Some(&InitState::Uninit) {
                                    continue;
                                }

                                let field_place = Place::Local { local, projection: vec![Projection::Field(field_id)] };

                                // Check if this field has its own drop flag
                                if let Some(&flag_id) = self.field_drop_flags.get(&(local, field_id)) {
                                    let cond_reg = self.next_flag_id + 2000 + local * 100 + field_id as usize;
                                    let flag_place = Place::local_only(flag_id);
                                    new_instructions.push(Instruction::Assign(
                                        Place::local_only(cond_reg),
                                        Rvalue::Use(self.bool_type, Operand::Copy(self.bool_type, flag_place)),
                                    ));
                                    new_instructions.push(Instruction::Drop(field_place));
                                    new_instructions.push(Instruction::Assign(
                                        Place::local_only(flag_id),
                                        Rvalue::Use(self.bool_type, Operand::Constant(self.bool_type, Constant::Bool(false))),
                                    ));
                                } else {
                                    // No per-field flag — generate unconditional field drop
                                    new_instructions.push(Instruction::Drop(field_place));
                                }
                            }

                            // Also clear the parent drop flag if it exists
                            if let Some(&flag_id) = self.drop_flags.get(&local) {
                                new_instructions.push(Instruction::Assign(
                                    Place::local_only(flag_id),
                                    Rvalue::Use(self.bool_type, Operand::Constant(self.bool_type, Constant::Bool(false))),
                                ));
                            }
                        }
                    }
                } else {
                    new_instructions.push(instr.clone());
                }
            }

            block.instructions = new_instructions;
        }
    }

    /// Phase 3: Insert drop flag initializations at function entry
    fn insert_drop_flag_inits(&self, mir: &mut MirFunction) {
        if mir.blocks.is_empty() {
            return;
        }

        let mut init_instructions = Vec::new();

        for (&local_id, &flag_id) in &self.drop_flags {
            let state = self
                .init_states
                .get(&local_id)
                .copied()
                .unwrap_or(InitState::Init);
            let initial_value = match state {
                InitState::Init => true,
                InitState::Uninit => false,
                InitState::MaybeInit => true,
            };

            init_instructions.push(Instruction::Assign(
                Place::local_only(flag_id),
                Rvalue::Use(self.bool_type, Operand::Constant(self.bool_type, Constant::Bool(initial_value))),
            ));
        }

        // Initialize per-field drop flags
        for (&(local_id, _field_id), &flag_id) in &self.field_drop_flags {
            let state = self
                .init_states
                .get(&local_id)
                .copied()
                .unwrap_or(InitState::Init);
            let initial_value = match state {
                InitState::Init => true,
                InitState::Uninit => false,
                InitState::MaybeInit => true,
            };

            init_instructions.push(Instruction::Assign(
                Place::local_only(flag_id),
                Rvalue::Use(self.bool_type, Operand::Constant(self.bool_type, Constant::Bool(initial_value))),
            ));
        }

        if !init_instructions.is_empty() {
            let block = &mut mir.blocks[0];
            let existing = std::mem::take(&mut block.instructions);
            block.instructions = init_instructions;
            block.instructions.extend(existing);
        }
    }
}

/// Snapshot of initialization state for control flow merging
#[derive(Debug, Clone)]
pub struct DropElaborationSnapshot {
    pub init_states: HashMap<LocalId, InitState>,
    pub moved_locals: HashSet<LocalId>,
    pub field_init_states: HashMap<(LocalId, FieldId), InitState>,
    pub partially_moved_locals: HashSet<LocalId>,
}

/// Run drop elaboration on a MIR function
/// This is the entry point called from the MIR transformation pipeline
/// E3.3: Uses SemanticArena instead of TypeContext.
pub fn elaborate_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena, bool_type: TypeId) {
    let mut elaboration = DropElaboration::new(mir.locals.len(), semantic, bool_type);
    elaboration.build_move_data(mir);
    elaboration.elaborate_function(mir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::ShahinType;
    use crate::semantic_arena::SemanticArena;

    #[test]
    fn test_drop_style_static() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);
        assert_eq!(de.drop_style(0), DropStyle::Static);
    }

    #[test]
    fn test_drop_style_dead() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_moved(0);
        assert_eq!(de.drop_style(0), DropStyle::Dead);
    }

    #[test]
    fn test_drop_style_conditional() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);
        de.mark_moved(0);
        de.mark_initialized(0); // Re-init after move → MaybeInit
        assert_eq!(de.drop_style(0), DropStyle::Conditional);
        assert!(de.needs_drop_flag(0));
    }

    #[test]
    fn test_merge_branches_both_init() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        let mut then_snap = DropElaborationSnapshot {
            init_states: HashMap::new(),
            moved_locals: HashSet::new(),
            field_init_states: HashMap::new(),
            partially_moved_locals: HashSet::new(),
        };
        let mut else_snap = DropElaborationSnapshot {
            init_states: HashMap::new(),
            moved_locals: HashSet::new(),
            field_init_states: HashMap::new(),
            partially_moved_locals: HashSet::new(),
        };
        then_snap.init_states.insert(0, InitState::Init);
        else_snap.init_states.insert(0, InitState::Init);

        de.merge_branches(&then_snap, &else_snap);
        assert_eq!(de.drop_style(0), DropStyle::Static);
    }

    #[test]
    fn test_merge_branches_one_init_one_uninit() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        let mut then_snap = DropElaborationSnapshot {
            init_states: HashMap::new(),
            moved_locals: HashSet::new(),
            field_init_states: HashMap::new(),
            partially_moved_locals: HashSet::new(),
        };
        let mut else_snap = DropElaborationSnapshot {
            init_states: HashMap::new(),
            moved_locals: HashSet::new(),
            field_init_states: HashMap::new(),
            partially_moved_locals: HashSet::new(),
        };
        then_snap.init_states.insert(0, InitState::Init);
        else_snap.init_states.insert(0, InitState::Uninit);

        de.merge_branches(&then_snap, &else_snap);
        assert_eq!(de.drop_style(0), DropStyle::Conditional);
        assert!(de.needs_drop_flag(0));
    }

    #[test]
    fn test_snapshot_and_merge() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);
        de.mark_initialized(1);

        let snap = de.snapshot();
        de.mark_moved(0);
        assert_eq!(de.drop_style(0), DropStyle::Dead);
        assert_eq!(de.drop_style(1), DropStyle::Static);

        // Merge back
        let else_snap = snap;
        let then_snap = de.snapshot();
        de.merge_branches(&then_snap, &else_snap);
        // 0: was Init (else) and Uninit (then) → MaybeInit
        assert_eq!(de.drop_style(0), DropStyle::Conditional);
    }

    #[test]
    fn test_drop_style_open() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Mark field 0 of local 0 as moved (partial move)
        de.mark_field_moved(0, 0);

        // Struct is partially moved → Open
        assert_eq!(de.drop_style(0), DropStyle::Open);
    }

    #[test]
    fn test_drop_style_open_not_partial() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // No fields moved → not Open
        assert_eq!(de.drop_style(0), DropStyle::Static);
    }

    #[test]
    fn test_find_field_index() {
        // Register a simple struct type with two fields in SemanticArena
        let mut sa = SemanticArena::new();
        let fields = vec![
            ("x".to_string(), ShahinType::Number),
            ("y".to_string(), ShahinType::Boolean),
        ];
        sa.register_struct_legacy("Point", fields);

        let de = DropElaboration::new(10, &sa, TypeId(0));

        // Find field "x" → should be index 0
        let idx = de.find_field_index("Point", "x");
        assert_eq!(idx, Some(0));

        // Find field "y" → should be index 1
        let idx = de.find_field_index("Point", "y");
        assert_eq!(idx, Some(1));

        // Find non-existent field
        let idx = de.find_field_index("Point", "z");
        assert_eq!(idx, None);
    }

    #[test]
    fn test_open_expand_all_fields() {
        // Register a struct with two fields that need drop in SemanticArena
        let mut sa = SemanticArena::new();

        // Create a type that needs drop (can use Pointer as proxy for "needs drop")
        let inner_type = ShahinType::Number; // doesn't need drop but we'll use Pointer wrapper
        let field_type = ShahinType::Pointer(Box::new(inner_type));

        let fields = vec![
            ("a".to_string(), field_type.clone()),
            ("b".to_string(), field_type),
        ];
        sa.register_struct_legacy("Pair", fields);

        // Look up the correct TypeId for the Pair struct
        let struct_type_id = sa.lookup_type_id_by_name("Pair").expect("Pair should be registered");

        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Mark field 0 as moved out (partial move)
        de.mark_field_moved(0, 0);

        assert_eq!(de.drop_style(0), DropStyle::Open);

        // Now test elaborate_drops_in_mir: should only drop field 1 (not field 0)
        let mut mir = MirFunction::new();
        mir.name = Some("test_func".to_string());
        mir.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));

        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Drop(Place::local_only(0)));

        // Set local type to the struct type so lookup works
        // (already done via add_local with struct_type_id)

        de.elaborate_drops_in_mir(&mut mir);

        // Should have generated a Drop for field 1 but not field 0
        let drop_count = mir.blocks[block]
            .instructions
            .iter()
            .filter(|i| matches!(i, Instruction::Drop(_)))
            .count();
        assert_eq!(drop_count, 1, "Should drop only 1 field (the non-moved one)");

        // Verify the dropped field is the right one
        let has_field1_drop = mir.blocks[block]
            .instructions
            .iter()
            .any(|i| matches!(i, Instruction::Drop(Place::Local { local: 0, projection } )
                if !projection.is_empty()
            ));
        assert!(has_field1_drop, "Should have Drop instruction for field 1");
    }

    #[test]
    fn test_partial_reinit_single_field() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Move field 0 out → Open
        de.mark_field_moved(0, 0);
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert!(de.partially_moved_locals.contains(&0));

        // Reinitialize field 0 → back to Static
        de.mark_field_reinitialized(0, 0);
        assert_eq!(de.drop_style(0), DropStyle::Static);
        assert!(!de.partially_moved_locals.contains(&0));
    }

    #[test]
    fn test_partial_reinit_multiple_fields() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Move fields 0 and 1 out
        de.mark_field_moved(0, 0);
        de.mark_field_moved(0, 1);
        assert_eq!(de.drop_style(0), DropStyle::Open);

        // Reinit field 0 only → still Open (field 1 still moved)
        de.mark_field_reinitialized(0, 0);
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert!(de.partially_moved_locals.contains(&0));

        // Reinit field 1 → all reinit, back to Static
        de.mark_field_reinitialized(0, 1);
        assert_eq!(de.drop_style(0), DropStyle::Static);
        assert!(!de.partially_moved_locals.contains(&0));
    }

    #[test]
    fn test_merge_branches_field_level_partial() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Move field 0 out in both branches
        let then_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Uninit )].into_iter().collect(),
            partially_moved_locals: [0].into_iter().collect(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Uninit )].into_iter().collect(),
            partially_moved_locals: [0].into_iter().collect(),
        };

        de.merge_branches(&then_snap, &else_snap);
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert!(de.partially_moved_locals.contains(&0));
        assert_eq!(de.field_init_states.get(&(0, 0)), Some(&InitState::Uninit));
    }

    #[test]
    fn test_merge_branches_field_reinit_one_branch() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Then branch: field 0 was moved but then reinit
        // Else branch: field 0 was moved and NOT reinit
        let then_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Init )].into_iter().collect(),
            partially_moved_locals: HashSet::new(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Uninit )].into_iter().collect(),
            partially_moved_locals: [0].into_iter().collect(),
        };

        de.merge_branches(&then_snap, &else_snap);
        // After merge: field 0 is MaybeInit → still in partially_moved_locals
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert_eq!(de.field_init_states.get(&(0, 0)), Some(&InitState::MaybeInit));
    }

    #[test]
    fn test_merge_branches_field_reinit_both_branches() {
        let sa = SemanticArena::new();
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);

        // Both branches reinit field 0 after moving it
        let then_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Init )].into_iter().collect(),
            partially_moved_locals: HashSet::new(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [( (0, 0), InitState::Init )].into_iter().collect(),
            partially_moved_locals: HashSet::new(),
        };

        de.merge_branches(&then_snap, &else_snap);
        // After merge: field 0 is Init → back to Static
        assert_eq!(de.drop_style(0), DropStyle::Static);
        assert_eq!(de.field_init_states.get(&(0, 0)), Some(&InitState::Init));
        assert!(!de.partially_moved_locals.contains(&0));
    }

    #[test]
    fn test_partial_reinit_from_collect_init_states() {
        let mut sa = SemanticArena::new();
        let fields = vec![
            ("x".to_string(), ShahinType::Pointer(Box::new(ShahinType::Number))),
            ("y".to_string(), ShahinType::Pointer(Box::new(ShahinType::Number))),
        ];
        sa.register_struct_legacy("Pair", fields);
        let struct_type_id = sa.lookup_type_id_by_name("Pair").expect("Pair should be registered");

        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        let mut mir = MirFunction::new();
        mir.name = Some("test".to_string());
        mir.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));

        // Step 1: mark s as init (like after construction)
        de.mark_initialized(0);

        // Step 2: simulate field move-out: tmp = FieldAccess(Copy(s), "x")
        // collect_init_states should see this and mark field 0 as Uninit
        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::FieldAccess { result_ty: struct_type_id,
                object: Operand::Copy(struct_type_id, Place::local_only(0)),
                field: "x".to_string(),
                struct_type: "Pair".to_string(),
            },
        ));

        de.collect_init_states(&mir);
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert_eq!(de.field_init_states.get(&(0, 0)), Some(&InitState::Uninit));

        // Step 3: simulate field reinit: s.x = val
        // After collect_init_states, field 0 should be Init again
        let mut de2 = DropElaboration::new(10, &sa, TypeId(0));
        de2.mark_initialized(0);
        // Replay step 2 state
        de2.mark_field_moved(0, 0);
        assert_eq!(de2.drop_style(0), DropStyle::Open);

        // Add reinit instruction
        let mut mir2 = MirFunction::new();
        mir2.name = Some("test".to_string());
        mir2.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));
        mir2.add_local(struct_type_id, Mutability::Mutable, Some("val".to_string())); // dummy src
        let block2 = mir2.add_block();
        mir2.blocks[block2].push_instruction(Instruction::Assign(
            Place::Local { local: 0, projection: vec![Projection::Field(0)] },
            Rvalue::Use(struct_type_id, Operand::Copy(struct_type_id, Place::local_only(1))),
        ));

        de2.collect_init_states(&mir2);
        assert_eq!(
            de2.field_init_states.get(&(0, 0)),
            Some(&InitState::Init),
            "Field should be reinit after assignment to it"
        );
        assert_eq!(
            de2.drop_style(0),
            DropStyle::Static,
            "After all fields reinit, drop style should be Static"
        );
        assert!(
            !de2.partially_moved_locals.contains(&0),
            "Should not be in partially_moved_locals after all fields reinit"
        );
    }

    #[test]
    fn test_type_needs_drop() {
        let sa = SemanticArena::new();
        let de = DropElaboration::new(10, &sa, TypeId(0));

        assert!(!de.type_needs_drop(&ShahinType::Number));
        assert!(!de.type_needs_drop(&ShahinType::Boolean));
        assert!(!de.type_needs_drop(&ShahinType::Ref(Box::new(ShahinType::Number), false)));
        assert!(de.type_needs_drop(&ShahinType::Str));
        assert!(de.type_needs_drop(&ShahinType::Pointer(Box::new(ShahinType::Number))));

        // Struct with all primitive fields → doesn't need drop
        let prim_fields = vec![
            ("x".to_string(), ShahinType::Number),
            ("y".to_string(), ShahinType::Boolean),
        ];
        assert!(!de.type_needs_drop(&ShahinType::Struct("Prim".to_string(), prim_fields)));

        // Struct with a pointer field → needs drop
        let ptr_fields = vec![
            ("p".to_string(), ShahinType::Pointer(Box::new(ShahinType::Number))),
            ("x".to_string(), ShahinType::Number),
        ];
        assert!(de.type_needs_drop(&ShahinType::Struct("Mixed".to_string(), ptr_fields)));
    }

    /// AO-DROP-SCHEDULE-AUDIT-01 — deterministic reproduction of the Path B
    /// drop-schedule defect (CONTRACT/EVIDENCE ONLY; no fix, no gate change).
    ///
    /// `ast_to_mir::lower_block_statement` emits the scope-exit
    /// `StorageDead(local)` on the *body* block, while the scheduled
    /// `Drop(local)` is swept on the *cleanup* block. `elaborate_drops` then:
    ///   1. `MoveData::build_from_mir` marks ANY `StorageDead(local)` path as
    ///      `is_moved = true` — a FINAL snapshot, not location-ordered;
    ///   2. `collect_init_states` reads that snapshot at the `StorageDead` and
    ///      calls `mark_uninitialized`, so the local's single FINAL init state
    ///      becomes `Uninit`;
    ///   3. phase 2 `drop_style(local)` therefore returns `Dead` for EVERY
    ///      Drop of that local and deletes them all — including the Drop that
    ///      PRECEDES the `StorageDead` on the body block.
    ///
    /// The control case (identical schedule, NO `StorageDead`) keeps the Drop,
    /// isolating the `StorageDead` marker as the trigger.
    #[test]
    fn storage_dead_marks_path_moved_and_prunes_scheduled_drop() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        fn count_drops(m: &MirFunction) -> usize {
            m.blocks
                .iter()
                .flat_map(|b| b.instructions.iter())
                .filter(|i| matches!(i, Instruction::Drop(_)))
                .count()
        }

        // ---- Defect case: body-block StorageDead + cleanup-block Drop ----
        let mut mir = MirFunction::new();
        mir.name = Some("storage_dead_defect".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let body = mir.add_block();
        let cleanup = mir.add_block();
        mir.entry = body;
        mir.blocks[body].push_instruction(Instruction::StorageLive(0));
        mir.blocks[body].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(str_ty, Operand::Constant(str_ty, Constant::String("بيكل".to_string()))),
        ));
        // `lower_block_statement` scope exit emits StorageDead on the body block:
        mir.blocks[body].push_instruction(Instruction::StorageDead(0));
        mir.blocks[body].terminator = Terminator::Goto(cleanup);
        // `drop_all_active_locals` cleanup sweep emits the scheduled Drop:
        mir.blocks[cleanup].push_instruction(Instruction::Drop(Place::local_only(0)));
        mir.blocks[cleanup].push_instruction(Instruction::StorageDead(0));
        mir.blocks[cleanup].terminator = Terminator::Return { value: None };

        assert!(
            count_drops(&mir) >= 1,
            "the schedule must carry a Drop before elaboration"
        );

        crate::nll::insert_automatic_drops(&mut mir, &sa);
        elaborate_drops(&mut mir, &sa, bool_ty);

        assert_eq!(
            count_drops(&mir),
            0,
            "DEFECT: the scheduled Drop is pruned because a StorageDead marked the path moved"
        );

        // ---- Control case: identical schedule, NO StorageDead anywhere ----
        let mut ctl = MirFunction::new();
        ctl.name = Some("storage_dead_control".to_string());
        ctl.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let cb = ctl.add_block();
        let cc = ctl.add_block();
        ctl.entry = cb;
        ctl.blocks[cb].push_instruction(Instruction::StorageLive(0));
        ctl.blocks[cb].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(str_ty, Operand::Constant(str_ty, Constant::String("بيكل".to_string()))),
        ));
        ctl.blocks[cb].terminator = Terminator::Goto(cc);
        ctl.blocks[cc].push_instruction(Instruction::Drop(Place::local_only(0)));
        ctl.blocks[cc].terminator = Terminator::Return { value: None };

        elaborate_drops(&mut ctl, &sa, bool_ty);

        assert_eq!(
            count_drops(&ctl),
            1,
            "CONTROL: without a StorageDead the scheduled Drop survives — isolating the marker"
        );
    }
}
