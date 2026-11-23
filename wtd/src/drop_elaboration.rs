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

/// AO-DROP-SCHEDULE-FIX-01 (S2): whole-local and projected-field initialization
/// states at a single program point, produced by forward CFG dataflow.
///
/// A field absent from `fields` inherits its containing local's state. When a
/// field is `MaybeInit` at an Open drop, elaboration fails closed with a
/// diagnostic; it never silently accepts a leak or an unconditional double drop.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PointState {
    /// Whole-local initialization state. Seeded for every local at entry.
    locals: HashMap<LocalId, InitState>,
    /// Per-field initialization state for partially moved aggregates.
    /// Keyed by (local, field). A field absent from this map defaults to
    /// the local's whole-state (Init if the local is Init/unknown, Uninit
    /// if the local is Uninit).
    fields: HashMap<(LocalId, FieldId), InitState>,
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
    // Per-field join: a field missing on one side derives its state from that
    // side's whole-local state (Uninit if the local is Uninit, else Init).
    let mut fields: HashMap<(LocalId, FieldId), InitState> = HashMap::new();
    let mut fkeys: Vec<(LocalId, FieldId)> =
        a.fields.keys().chain(b.fields.keys()).copied().collect();
    fkeys.sort_unstable();
    fkeys.dedup();
    for fk in fkeys {
        let av = a.fields.get(&fk).copied().unwrap_or_else(|| {
            if a.locals.get(&fk.0).copied().unwrap_or(InitState::Init) == InitState::Uninit {
                InitState::Uninit
            } else {
                InitState::Init
            }
        });
        let bv = b.fields.get(&fk).copied().unwrap_or_else(|| {
            if b.locals.get(&fk.0).copied().unwrap_or(InitState::Init) == InitState::Uninit {
                InitState::Uninit
            } else {
                InitState::Init
            }
        });
        fields.insert(fk, join_init_state(av, bv));
    }
    PointState { locals, fields }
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
    /// Per-program-point whole-local initialization state (S2 dataflow).
    point_states: HashMap<Location, PointState>,
    /// Block-entry states for on-demand derivation (Option 3 fix).
    /// Populated during compute_point_states; used as fallback in
    /// drop_style_at when a point state is missing (e.g., cleanup blocks).
    block_entry_states: Vec<Option<PointState>>,
    /// Collected elaboration failures (controlled error path).
    errors: Vec<String>,
    /// Points no incoming edge reached during the CFG walk (destructor and
    /// cleanup scopes laid out off the entry's edges). The walk cannot say what
    /// the locals hold there: the value may already have been moved out, so a
    /// site there is destroyed CONDITIONALLY, never outright.
    unvisited_points: std::collections::HashSet<Location>,
    /// The MIR body as it was before this elaboration rebuilt it: the scan
    /// source for "was this field moved before that drop?" (a dominating move
    /// makes the field consumed at the drop point).
    mir_before_elaboration: Option<Vec<crate::mir::BasicBlock>>,
    /// Immediate dominators of the CFG the per-point dataflow walked. A move
    /// only makes a field consumed at the drop point when it executes on EVERY
    /// path there; block order alone does not establish that at a join.
    cfg_idom: HashMap<BlockId, BlockId>,
    /// A drop target whose field state is genuinely `MaybeInit` (conditional
    /// initialization that the scheduler cannot express).
    had_maybe_init_failure: bool,
    /// Coordinates of the destruction sites the escape pass scheduled. These are
    /// prunable: a site the path never initialized is dropped there, not kept.
    escape_sites: std::collections::HashSet<Location>,
}

impl<'tcx> DropElaboration<'tcx> {
    /// E3.3: Uses SemanticArena instead of TypeContext.
    pub fn new(
        mir_local_count: usize,
        semantic: &'tcx crate::semantic_arena::SemanticArena,
        bool_type: TypeId,
    ) -> Self {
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
            block_entry_states: Vec::new(),
            errors: Vec::new(),
            mir_before_elaboration: None,
            cfg_idom: HashMap::new(),
            had_maybe_init_failure: false,
            unvisited_points: std::collections::HashSet::new(),
            escape_sites: std::collections::HashSet::new(),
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
    /// Resolution order (most specific to least):
    /// 1. Per-point whole-local state — authoritative for value availability.
    ///    `Dead` (Uninit) short-circuits to `Dead` even if the global set
    ///    says otherwise, so a re-initialized struct whose fields were later
    ///    re-taken doesn't get spuriously expanded, and a fully-consumed local
    ///    isn't re-dropped. (AO-DROP-SCHEDULE-AUDIT-01 remediation: the old
    ///    code checked `partially_moved_locals` first, returning `Open` even
    ///    when the per-point state was `Dead`, which caused Pass 2 to skip
    ///    required projected drops or emit duplicate ones.)
    /// 2. Per-point field scan — if any tracked field is non-`Init`, the
    ///    struct still has a residual to drop → `Open`.
    /// 3. Global `partially_moved_locals` — legacy fallback for points not
    ///    in the CFG dataflow (cleanup blocks, etc.).
    /// 4. Conservative `drop_style` when nothing matches.
    pub fn drop_style_at(&mut self, local_id: LocalId, location: Location) -> DropStyle {
        // (1) Per-point whole-local state takes precedence.
        if let Some(state) = self.point_states.get(&location) {
            if let Some(st) = state.locals.get(&local_id) {
                match st {
                    // Fully consumed at this point — no residual, no double drop.
                    InitState::Uninit => return DropStyle::Dead,
                    // Fully present — whole-struct drop is sufficient here;
                    // don't Open-expand just because the global set says partial.
                    InitState::Init => {
                        // Fall through to field check only if a field-level
                        // state exists showing a partial move at this point.
                    }
                    // A value that is only present on some path is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,
                }
            }
            // (2) Even if whole-local says Init, check whether any tracked
            // field is non-Init at this exact point. If so, the struct is
            // genuinely partially moved here → Open.
            let point_has_moved_field = state.fields.iter().any(|((local, _), field_state)| {
                *local == local_id && *field_state != InitState::Init
            });
            if point_has_moved_field {
                return DropStyle::Open;
            }
            // Whole-local Init and no partially-moved field at this point:
            // even if the global set says partial, the residual is fully
            // re-initialized here, so a whole-struct Static drop is correct.
            if let Some(st) = state.locals.get(&local_id) {
                if *st == InitState::Init && self.partially_moved_locals.contains(&local_id) {
                    // Check if ALL fields that were moved are now reinit.
                    let still_partial =
                        self.field_init_states
                            .iter()
                            .any(|((local, _), field_state)| {
                                *local == local_id && *field_state != InitState::Init
                            });
                    if !still_partial {
                        return DropStyle::Static;
                    }
                }
            }
        }

        // (2b) A site scheduled as a scope exit may hold nothing on this path:
        // the value was written inside a guarded scope that this path skipped,
        // so it is pruned here instead of being destroyed uninitialized. Last-use
        // sites never take this branch (a value that must be destroyed is
        // present there whenever it exists at all).
        if let Some(state) = self.point_states.get(&location) {
            if self.escape_sites.contains(&location)
                && state.locals.get(&local_id).copied() == Some(InitState::MaybeInit)
            {
                return DropStyle::Dead;
            }
        }

        // (2b) A site the escape pass scheduled after the last read is a real
        // end-of-scope destruction: the value was live there by construction, so
        // an unvisited point must NOT downgrade it to conditional (which no
        // carrier can express for a whole local).
        if self.escape_sites.contains(&location) {
            if std::env::var_os("SHAHIN_ESC_WHY").is_some() {
                let mut t = std::fs::read_to_string("esc_why.txt").unwrap_or_default();
                t.push_str(&format!(
                    "local={} loc={:?} point={:?} global={:?} partial={} fields={:?}\n",
                    local_id,
                    location,
                    self.point_states
                        .get(&location)
                        .map(|p| p.locals.get(&local_id).copied()),
                    self.init_states.get(&local_id),
                    self.partially_moved_locals.contains(&local_id),
                    self.point_states.get(&location).map(|p| p
                        .fields
                        .iter()
                        .filter(|((l, _), _)| *l == local_id)
                        .collect::<Vec<_>>())
                ));
                std::fs::write("esc_why.txt", t).ok();
            }
            return DropStyle::Static;
        }

        // (2c) A point no edge reached during the walk: the local may already
        // be moved out there, so the destruction is conditional, never outright.
        if self.unvisited_points.contains(&location)
            && self.drop_style(local_id) == DropStyle::Static
        {
            return DropStyle::Conditional;
        }

        // (3) Legacy fallback: global `partially_moved_locals` for points
        // not captured in the CFG dataflow (e.g. unreachable/cleanup blocks).
        //
        // A point state that says the whole local is present (`Init`) is not
        // overwritten by this fallback: a move that happened elsewhere in the
        // body does not reach this point, and `Open`-expanding here would both
        // duplicate an existing residual destruction and turn a field's state
        // into a `MaybeInit` failure.
        let point_says_present = self
            .point_states
            .get(&location)
            .and_then(|state| state.locals.get(&local_id).copied())
            == Some(InitState::Init);
        if !point_says_present && self.partially_moved_locals.contains(&local_id) {
            return DropStyle::Open;
        }

        // (4) Conservative: use the global summary or fall back to Static.
        //
        // A reachable point that the CFG dataflow simply did not record (a block
        // it never reached, e.g. outside its walk) must not be destroyed
        // unconditionally: the local may be moved there. Only an `Init`/`Uninit`
        // summary is definite; anything else stays conditional. Pruning an
        // actually-live site is reported by the gate as a missing drop, which is
        // exactly the fail-closed outcome we want.
        let style = self.drop_style(local_id);
        if !self.point_states.contains_key(&location) && style == DropStyle::Static {
            return DropStyle::Conditional;
        }
        style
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
    ///
    /// `StorageLive` is liveness only (`transfer_instr` I1): it allocates the
    /// slot, it does not put a value in it. Treating the entry block's leading
    /// `StorageLive` run as initialization made a local whose only write sits
    /// inside one branch look definitely initialized at the join, so the drop
    /// was scheduled unconditionally on the path that never wrote it. Carriers
    /// record their parameters in `param_count`; that is the only entry evidence
    /// this analysis accepts.
    fn entry_state(&self, mir: &MirFunction) -> PointState {
        let entry_initialized = mir.param_count.min(mir.locals.len());
        let mut locals = HashMap::new();
        for id in 0..mir.locals.len() {
            let st = if id < entry_initialized {
                InitState::Init
            } else {
                InitState::Uninit
            };
            locals.insert(id, st);
        }
        PointState {
            locals,
            fields: HashMap::new(),
        }
    }

    /// Apply the transfer function for one instruction (in program order).
    fn transfer_instr(&self, st: &mut PointState, instr: &Instruction) {
        match instr {
            // I1: storage markers are liveness only — no value change.
            Instruction::StorageLive(_) | Instruction::StorageDead(_) => {}
            Instruction::Assign(place, rvalue) => {
                // I2: a move uninitializes exactly its place; an aggregate
                // rebuild re-initializes the fields it writes.
                self.apply_rvalue_moves_dest(st, rvalue, place);
                // I2: an assignment (re)initializes its destination.
                let projections = place.projection();
                if projections.is_empty() {
                    // The new whole value owns each field again. Clear stale
                    // projected move facts from the value formerly at this local.
                    st.fields.retain(|(l, _), _| *l != place.local());
                    st.locals.insert(place.local(), InitState::Init);
                } else if projections.len() == 1 {
                    if let Projection::Field(field_id) = projections[0] {
                        // Field (re)assignment.
                        st.fields.insert((place.local(), field_id), InitState::Init);
                        // Ensure the whole local is at least MaybeInit if it was
                        // moved previously.
                        let cur = st
                            .locals
                            .get(&place.local())
                            .copied()
                            .unwrap_or(InitState::Init);
                        st.locals.insert(
                            place.local(),
                            if cur == InitState::Uninit {
                                InitState::MaybeInit
                            } else {
                                cur
                            },
                        );
                    }
                }
            }
            Instruction::Drop(place, _) => {
                // I3: destruction consumes its place.
                if place.projection().is_empty() {
                    st.locals.insert(place.local(), InitState::Uninit);
                    // Whole drop consumes all fields: mark them all as dropped.
                    let local = place.local();
                    st.fields.retain(|(l, _), _| *l != local);
                } else if place.projection().len() == 1 {
                    if let Projection::Field(field_id) = place.projection()[0] {
                        st.fields
                            .insert((place.local(), field_id), InitState::Uninit);
                        // NOTE: Do NOT set st.locals to Uninit here. A projected
                        // drop only consumes one field; the whole local remains
                        // partially initialized. Setting it to Uninit would cause
                        // subsequent drops to be skipped (Dead), losing drops for
                        // other initialized fields.
                    }
                }
            }
        }
    }

    /// Mark every whole-local source moved by `rvalue` as `Uninit`, and mark the
    /// fields an aggregate rebuilds into its destination `dest` as `Init`.
    fn apply_rvalue_moves_dest(&self, st: &mut PointState, rvalue: &Rvalue, dest: &Place) {
        self.apply_rvalue_moves(st, rvalue);
        if let Rvalue::StructConstruct {
            fields,
            struct_type,
            ..
        } = rvalue
        {
            // Building an aggregate re-creates every field it writes: a field
            // consumed earlier is present again after this statement. Without
            // this a re-initialized struct looks partially moved forever, and
            // its drop is expanded into a field the statement just rebuilt.
            if dest.is_simple() {
                for (name, _) in fields {
                    if let Some(field_idx) = self.find_field_index(struct_type, name) {
                        st.fields.insert((dest.local(), field_idx), InitState::Init);
                    }
                }
            }
        }
    }

    /// Mark every whole-local source moved by `rvalue` as `Uninit`.
    fn apply_rvalue_moves(&self, st: &mut PointState, rvalue: &Rvalue) {
        let mut mark = |place: &Place| Self::mark_moved_place(st, place);
        match rvalue {
            Rvalue::Use(_, Operand::Move(_, p)) => mark(p),
            Rvalue::Use(_, _) => {}
            Rvalue::FieldAccess {
                object,
                field,
                struct_type,
                result_ty: _,
            } => {
                if let Operand::Move(_, p) = object {
                    // Resolve field index from struct_type and field name.
                    // Do NOT mark the whole base as moved — only the field.
                    if p.is_simple() {
                        if let Some(field_idx) = self.find_field_index(struct_type, field) {
                            st.fields.insert((p.local(), field_idx), InitState::Uninit);
                        } else {
                            // Can't resolve field index — mark whole local as moved (conservative)
                            st.locals.insert(p.local(), InitState::Uninit);
                            st.fields.retain(|(l, _), _| *l != p.local());
                        }
                    } else {
                        mark(p);
                    }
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

    /// Does block `a` execute on every path from entry to block `b`?
    fn block_dominates(&self, a: BlockId, b: BlockId) -> bool {
        let mut cur = b;
        loop {
            if cur == a {
                return true;
            }
            match self.cfg_idom.get(&cur) {
                Some(&parent) if parent != cur => cur = parent,
                _ => return false,
            }
        }
    }

    /// Was the field `(local, field_id)` moved out at some statement BEFORE the
    /// drop at `drop_loc` on EVERY path there?
    ///
    /// The per-point dataflow can leave a field unmentioned at a join (it only
    /// carries keys that changed on some path), so the local's per-point view
    /// is not the whole story. A projected move that dominates the drop point
    /// makes the field consumed there; this scan recovers exactly that fact and
    /// nothing more (it never looks after the drop).
    ///
    /// Dominance, not block order: at a join where only one predecessor moved
    /// the field, that predecessor's statement is still "earlier" in layout
    /// order, but the field is only `MaybeInit` at the join and must fail
    /// closed rather than be pruned as if every path had moved it.
    fn field_moved_before(&self, key: &(LocalId, FieldId), drop_loc: Location) -> bool {
        // The scan source is the MIR body being elaborated: it is installed in
        // `mir_before_elaboration` for exactly this pass.
        let Some(blocks) = self.mir_before_elaboration.as_ref() else {
            return false;
        };
        let (local, field_id) = *key;
        let is_target_field = |place: &Place| {
            place.local() == local && place.projection() == [Projection::Field(field_id)]
        };
        for block in blocks {
            let executes_before_drop = if block.id == drop_loc.block {
                true
            } else {
                self.block_dominates(block.id, drop_loc.block)
            };
            if !executes_before_drop {
                continue;
            }
            for (idx, instr) in block.instructions.iter().enumerate() {
                if block.id == drop_loc.block && idx >= drop_loc.statement {
                    continue;
                }
                let consumed = match instr {
                    Instruction::Assign(_, rvalue) => {
                        let mut hit = false;
                        self.for_each_move_place(rvalue, &mut |place: &Place| {
                            if is_target_field(place) {
                                hit = true;
                            }
                        });
                        hit
                    }
                    Instruction::Drop(place, _) => {
                        is_target_field(place) || (place.is_simple() && place.local() == local)
                    }
                    _ => false,
                };
                if consumed {
                    return true;
                }
            }
        }
        false
    }

    fn for_each_move_place(&self, rvalue: &Rvalue, f: &mut impl FnMut(&Place)) {
        match rvalue {
            Rvalue::Use(_, Operand::Move(_, p)) => f(p),
            Rvalue::StructConstruct { fields, .. } => {
                for (_, op) in fields {
                    if let Operand::Move(_, p) = op {
                        f(p);
                    }
                }
            }
            Rvalue::FieldAccess {
                object: Operand::Move(_, p),
                ..
            } => f(p),
            _ => {}
        }
    }

    /// Mark a moved MIR place in the drop-schedule lattice.
    fn mark_moved_place(st: &mut PointState, place: &Place) {
        if place.is_simple() {
            st.locals.insert(place.local(), InitState::Uninit);
            // A whole move consumes all fields of this local.
            st.fields.retain(|(l, _), _| *l != place.local());
            // NOTE: A move is NOT a drop. Do not add to `dropped`.
            // The `dropped` set tracks only actual Drop instructions.
        } else if place.projection().len() == 1 {
            if let Projection::Field(field_id) = place.projection()[0] {
                st.fields
                    .insert((place.local(), field_id), InitState::Uninit);
                // NOTE: A move is NOT a drop. Do not add to `dropped`.
            }
        }
    }

    /// Run the transfer function over a whole block.
    fn transfer_block(&self, in_state: &PointState, block: &BasicBlock) -> PointState {
        let mut st = in_state.clone();
        for instr in &block.instructions {
            self.transfer_instr(&mut st, instr);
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
        self.cfg_idom = crate::mir_cfg::MirCfg::build(mir).idom;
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
                    let mut edge_state = out_state.clone();
                    if let Terminator::Call { func, args, .. } = &mir.blocks[b].terminator {
                        // Call arguments transfer ownership at the call site.
                        // Apply those moves on every successor (normal and
                        // unwind); the callee owns and destroys transferred
                        // values even when control leaves through cleanup.
                        //
                        // A consume-plus-mint allocator (`shahin_str_merge`)
                        // frees its first argument even though the operand is a
                        // `Copy` (a fact-less `Move` would be a false Move at
                        // the Gate). The backend passes the local's own pointer
                        // to such a call, so the place is dead on every edge and
                        // must be marked moved here; otherwise drop elaboration
                        // schedules a release of the allocation the callee
                        // already destroyed.
                        // B17 (#68, D43): `مصفوفة_حرر` is a public release of
                        // the CONTAINER its first argument names, so the place
                        // is dead on every edge exactly like a consume-plus-mint
                        // allocator's first argument. Retiring it here (the one
                        // CFG point both routes share) is what keeps the scope
                        // sweep from scheduling a second release.
                        let consumes_first_arg = matches!(
                            func,
                            Operand::Constant(_, Constant::String(sym))
                                if crate::ownership_gate::DBLFREE_CONSUMING_ALLOC_SYMBOLS
                                    .contains(&sym.as_str())
                                    || crate::ownership_gate::ARRAY_RELEASE_SYMBOLS
                                        .contains(&sym.as_str())
                        );
                        for (index, arg) in args.iter().enumerate() {
                            match arg {
                                Operand::Move(_, place) => {
                                    Self::mark_moved_place(&mut edge_state, place);
                                }
                                Operand::Copy(_, place) if consumes_first_arg && index == 0 => {
                                    Self::mark_moved_place(&mut edge_state, place);
                                }
                                _ => {}
                            }
                        }
                    } else if let Terminator::TailCall { args, .. } = &mir.blocks[b].terminator {
                        for arg in args {
                            if let Operand::Move(_, place) = arg {
                                Self::mark_moved_place(&mut edge_state, place);
                            }
                        }
                    }
                    if let Terminator::Call {
                        destination: Some((place, destination)),
                        ..
                    } = &mir.blocks[b].terminator
                    {
                        // The callee writes its result only on the normal
                        // return edge. In the current backend, equal target and
                        // unwind blocks denote the normal-only call convention:
                        // MIR-to-IR emits a plain call and ignores `unwind`.
                        if *destination == s && place.is_simple() {
                            edge_state.locals.insert(place.local(), InitState::Init);
                        }
                    }
                    let merged = match &block_in[s] {
                        None => edge_state,
                        Some(prev) => join_point_state(prev, &edge_state),
                    };
                    if block_in[s].as_ref() != Some(&merged) {
                        block_in[s] = Some(merged);
                        work.push(s);
                    }
                }
            }
        }

        // Store block-entry states for on-demand derivation (Option 3 fix).
        self.block_entry_states = block_in.clone();

        // Record the "before" state at each instruction point.
        //
        // A block the worklist never reached has no point state: the drop walk
        // then falls back to the global summary instead of inventing a state for
        // a point it never analyzed.
        self.unvisited_points.clear();
        for block in &mir.blocks {
            let Some(in_state) = block_in.get(block.id).and_then(|s| s.as_ref()) else {
                // No incoming edge was ever joined into this block: record the
                // gap instead of pretending the local is absent.
                for (statement, _) in block.instructions.iter().enumerate() {
                    self.unvisited_points.insert(Location {
                        block: block.id,
                        statement,
                    });
                }
                continue;
            };
            let mut cur = in_state.clone();
            for (k, instr) in block.instructions.iter().enumerate() {
                self.point_states.insert(
                    Location {
                        block: block.id,
                        statement: k,
                    },
                    cur.clone(),
                );
                self.transfer_instr(&mut cur, instr);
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
    pub fn get_or_create_field_drop_flag(
        &mut self,
        local_id: LocalId,
        field_id: FieldId,
    ) -> LocalId {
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
            | crate::semantic::ShahinType::UnsafeFunction(_, _)
            | crate::semantic::ShahinType::Unknown
            | crate::semantic::ShahinType::Send
            | crate::semantic::ShahinType::Sync => false,
            crate::semantic::ShahinType::Str => true,
            // Spec 04_ownership.md §3.6: `مؤشر` is a non-owning raw address.
            crate::semantic::ShahinType::Pointer(_) => false,
            crate::semantic::ShahinType::Array(..) => true,
            crate::semantic::ShahinType::Optional(inner) => self.type_needs_drop(inner),
            crate::semantic::ShahinType::Future(_) => true,
            crate::semantic::ShahinType::Region(_) => true,
            crate::semantic::ShahinType::Struct(_, fields) => {
                fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))
            }
            crate::semantic::ShahinType::Enum(_, variants) => variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, f_ty)| self.type_needs_drop(f_ty))),
            crate::semantic::ShahinType::TypeVar(_)
            | crate::semantic::ShahinType::Generic(_, _) => {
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
    /// Did this elaboration meet a `MaybeInit` field it could not schedule?
    pub fn had_maybe_init_failure(&self) -> bool {
        self.had_maybe_init_failure
    }

    pub fn elaborate_function(&mut self, mir: &mut MirFunction) -> Vec<String> {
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

        std::mem::take(&mut self.errors)
    }

    /// Phase 1: Walk the MIR to collect initialization states
    fn collect_init_states(&mut self, mir: &MirFunction) {
        for block in &mir.blocks {
            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let location = Location {
                    block: block.id,
                    statement: stmt_idx,
                };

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

                        // AO-B1A (RC-2): only a real field CONSUME marks the
                        // struct's field as "moved out" so the struct-level drop
                        // skips it (avoid double-free). A field READ
                        // (`Operand::Copy`) is NOT a move: codegen deep-copies
                        // the payload (strdup / deep struct copy), so the source
                        // field stays live and must still be destroyed at scope
                        // exit. The MoveData witness below stays independent.
                        if let Rvalue::FieldAccess {
                            result_ty: _,
                            object,
                            field,
                            struct_type,
                        } = rvalue
                        {
                            let base_local = match object {
                                Operand::Move(_, base_place) => base_place.local(),
                                Operand::Copy(_, base_place) => {
                                    // For field accesses on structs that need drop, the MIR
                                    // lowering converts Move to Copy. Track the field move
                                    // only if the base local was moved (i.e., this is a
                                    // consume, not a read). Note: moved_locals may have been
                                    // cleared by lower_field_access for non‑primitive types that
                                    // need drop; in that case we fall back to partially_moved_locals
                                    // which is populated when any field of the struct was previously
                                    // marked as moved (e.g. via partial move assignment).
                                    if self.moved_locals.contains(&base_place.local())
                                        || self.partially_moved_locals.contains(&base_place.local())
                                    {
                                        base_place.local()
                                    } else {
                                        // Not a moved local — this is a read, not a consume
                                        break;
                                    }
                                }
                                _ => break,
                            };
                            if let Some(field_idx) = self.find_field_index(struct_type, field) {
                                // Mark this specific field of the struct as uninit (moved out)
                                self.mark_field_moved(base_local, field_idx);

                                // Cross-validate with dataflow MoveData if available
                                if let Some(ref md) = self.move_data {
                                    let field_place = Place::Local {
                                        local: base_local,
                                        projection: vec![Projection::Field(field_idx)],
                                    };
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

                        // Handle Rvalue::Use with Operand::Move containing a projected place
                        // This catches field moves from lower_consuming_expression when a MoveFact exists
                        if let Rvalue::Use(_, operand) = rvalue {
                            if let Operand::Move(_, projected_place) = operand {
                                let projections = projected_place.projection();
                                if projections.len() == 1 {
                                    if let Projection::Field(field_id) = projections[0] {
                                        let base_local = projected_place.local();
                                        self.mark_field_moved(base_local, field_id);
                                    }
                                }
                            }
                        }

                        // Use MoveData to detect additional field-level moves from StructConstruct
                        // This catches cases where a struct field is consumed by construction
                        let detected_field_moves: Vec<(usize, u32)> =
                            self.move_data.as_ref().map_or(Vec::new(), |md| {
                                let moves_at_loc = md.moves_at(&location);
                                moves_at_loc
                                    .iter()
                                    .filter_map(|mov| {
                                        let path = md.get_path(mov.path)?;
                                        if path.place.projection().len() == 1 {
                                            if let Projection::Field(field_id) =
                                                path.place.projection()[0]
                                            {
                                                return Some((path.place.local(), field_id));
                                            }
                                        }
                                        None
                                    })
                                    .collect()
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
                    Instruction::Drop(place, _) => {
                        let local = place.local();
                        // If the variable was maybe-initialized, it needs a flag
                        if self.init_states.get(&local) == Some(&InitState::MaybeInit) {
                            self.needs_flag.insert(local);
                        }
                        // F-PMF3 idempotency: a Drop is a *consumer* of its place,
                        // not a move out of it. Field-level "moved out" state is
                        // established solely by real moves (the `Assign` arm and
                        // `MoveData` above); it is never inferred from observing an
                        // already-emitted Drop. Inferring a move here made the whole
                        // analysis non-idempotent: a second `elaborate_drops` pass
                        // (run by `borrow_check`) would read a residual projection
                        // drop emitted by the first pass as evidence that the field
                        // had been moved out, then skip re-emitting it and silently
                        // delete a still-required destruction (residual-field leak).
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
        if let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) =
            self.semantic.lookup_type_by_id(type_id)
        {
            let field_pairs: Vec<(String, crate::semantic::ShahinType)> = fields
                .iter()
                .map(|(fsym, ftid)| {
                    (
                        self.semantic.pool().get(*fsym).to_string(),
                        self.semantic.type_id_to_shahin_type(*ftid),
                    )
                })
                .collect();
            field_pairs
                .iter()
                .position(|(name, _)| name == field_name)
                .map(|i| i as FieldId)
        } else {
            None
        }
    }

    /// Mark a field of a struct as moved out (partial move)
    fn mark_field_moved(&mut self, local: LocalId, field_id: FieldId) {
        self.field_init_states
            .insert((local, field_id), InitState::Uninit);
        self.partially_moved_locals.insert(local);
    }

    /// Mark a field of a struct as re-initialized (partial reinit)
    /// If all previously moved fields are now init, remove from partially_moved_locals
    fn mark_field_reinitialized(&mut self, local: LocalId, field_id: FieldId) {
        self.field_init_states
            .insert((local, field_id), InitState::Init);
        // Check if this struct still has any moved-out fields
        let any_still_moved = self
            .field_init_states
            .iter()
            .any(|((l, _f), state)| *l == local && *state == InitState::Uninit);
        if !any_still_moved {
            self.partially_moved_locals.remove(&local);
        }
    }

    /// Phase 2: Elaborate Drop instructions based on initialization state
    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {
        // Coordinates this pass decided to leave empty (a scope-exit
        // destruction whose value the path never initialized).
        let mut escape_pruned: std::collections::HashSet<Location> =
            std::collections::HashSet::new();
        self.escape_sites = mir
            .escape_drop_sites
            .values()
            .flatten()
            .map(|&(block, statement)| Location { block, statement })
            .collect();
        self.mir_before_elaboration = Some(mir.blocks.clone());
        if std::env::var_os("SHAHIN_STYLE_DBG3").is_some() {
            let mut report = String::new();
            report.push_str(&format!("CURRENT {:#?}\n", mir));
            report.push_str(&format!("BEFORE {:#?}\n", self.mir_before_elaboration));
            let cfg = mir.build_cfg();
            for b in &mir.blocks {
                report.push_str(&format!(
                    "succ block={} -> {:?} term={:?}\n",
                    b.id,
                    cfg.successors(b.id),
                    std::mem::discriminant(&b.terminator)
                ));
            }
            report.push_str(&format!("\n=== POINTS ===\n"));
            let mut keys: Vec<_> = self.point_states.iter().collect();
            keys.sort_by_key(|(l, _)| (l.block, l.statement));
            for (loc, st) in keys {
                report.push_str(&format!(
                    "{:?} local0={:?} local6={:?} l0fields={:?}\n",
                    loc,
                    st.locals.get(&0),
                    st.locals.get(&6),
                    st.fields
                        .iter()
                        .filter(|((l, _), _)| *l == 0 || *l == 6)
                        .collect::<Vec<_>>()
                ));
            }
            report.push_str(&format!(
                "\n=== STATIC ===\n{:?}\nPARTIAL {:?}\nFIELDS {:?}\n",
                self.init_states, self.partially_moved_locals, self.field_init_states
            ));
            std::fs::write("style3.txt", report).ok();
        }

        // (1B/D2) This rebuild changes statement coordinates: a `Dead` drop
        // emits nothing (a removal) and every other drop may emit one or more
        // instructions (an expansion). Records were anchored at lowering time,
        // so build the per-block old -> new map here and re-anchor afterwards.
        let mut remap: Vec<(BlockId, Vec<Option<usize>>)> = Vec::with_capacity(mir.blocks.len());
        for block in &mut mir.blocks {
            let mut new_instructions = Vec::new();
            let mut map: Vec<Option<usize>> = Vec::with_capacity(block.instructions.len());

            for (stmt_idx, instr) in block.instructions.iter().enumerate() {
                let new_idx = new_instructions.len();
                if let Instruction::Drop(place, _) = instr {
                    let local = place.local();
                    let drop_loc = Location {
                        block: block.id,
                        statement: stmt_idx,
                    };
                    // Already-projected drops (from a previous elaboration pass)
                    // are evaluated against per-point state. If the local or
                    // the specific field is Dead at this point, prune it.
                    // Re-expanding them would duplicate (R*R).
                    // AO-DROP-PROJECTED-REEXPANSION-FIX-01.
                    if !place.projection().is_empty() {
                        // Check per-point state for this projected drop.
                        let should_drop = if let Some(ps) = self.point_states.get(&drop_loc) {
                            if let Some(st) = ps.locals.get(&local) {
                                match st {
                                    InitState::Uninit => false, // whole local dead
                                    InitState::MaybeInit => {
                                        // Check field state at this point
                                        if place.projection().len() == 1 {
                                            if let Projection::Field(field_id) =
                                                place.projection()[0]
                                            {
                                                if let Some(field_state) =
                                                    ps.fields.get(&(local, field_id))
                                                {
                                                    *field_state != InitState::Uninit
                                                } else {
                                                    true // conservative: drop it
                                                }
                                            } else {
                                                true
                                            }
                                        } else {
                                            true // conservative
                                        }
                                    }
                                    InitState::Init => {
                                        // Check if this specific field is Uninit
                                        if place.projection().len() == 1 {
                                            if let Projection::Field(field_id) =
                                                place.projection()[0]
                                            {
                                                if let Some(field_state) =
                                                    ps.fields.get(&(local, field_id))
                                                {
                                                    *field_state != InitState::Uninit
                                                } else {
                                                    true // field not tracked -> drop it
                                                }
                                            } else {
                                                true
                                            }
                                        } else {
                                            true // conservative
                                        }
                                    }
                                }
                            } else {
                                true // conservative
                            }
                        } else {
                            // No per-point state: fall back to global field state
                            if place.projection().len() == 1 {
                                if let Projection::Field(field_id) = place.projection()[0] {
                                    self.field_init_states
                                        .get(&(local, field_id))
                                        .copied()
                                        .unwrap_or(InitState::Init)
                                        != InitState::Uninit
                                } else {
                                    true
                                }
                            } else {
                                true
                            }
                        };
                        if should_drop {
                            new_instructions.push(instr.clone());
                            map.push(Some(new_idx));
                        } else {
                            map.push(None); // pruned
                        }
                        continue;
                    }
                    // AO-DROP-SCHEDULE-FIX-01 (S2): decide from the state at
                    // THIS drop point, not a global final snapshot.
                    let style = self.drop_style_at(local, drop_loc);
                    if style == DropStyle::Dead && self.escape_sites.contains(&drop_loc) {
                        escape_pruned.insert(drop_loc);
                    }
                    if std::env::var_os("SHAHIN_SITE_DBG").is_some() {
                        let mut t = std::fs::read_to_string("site_dbg.txt").unwrap_or_default();
                        t.push_str(&format!(
                            "local={} loc={:?} style={:?} escape={} point={:?} fields={:?}\n",
                            local,
                            drop_loc,
                            style,
                            self.escape_sites.contains(&drop_loc),
                            self.point_states
                                .get(&drop_loc)
                                .map(|p| p.locals.get(&local).copied()),
                            self.point_states.get(&drop_loc).map(|p| p
                                .fields
                                .iter()
                                .filter(|((l, _), _)| *l == local)
                                .collect::<Vec<_>>()),
                        ));
                        std::fs::write("site_dbg.txt", t).ok();
                    }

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
                                    Rvalue::Use(
                                        self.bool_type,
                                        Operand::Copy(self.bool_type, flag_place),
                                    ),
                                ));
                                new_instructions.push(instr.clone());
                                new_instructions.push(Instruction::Assign(
                                    Place::local_only(flag_id),
                                    Rvalue::Use(
                                        self.bool_type,
                                        Operand::Constant(self.bool_type, Constant::Bool(false)),
                                    ),
                                ));
                            } else {
                                new_instructions.push(instr.clone());
                            }
                        }
                        DropStyle::Open => {
                            // AO-DROP-PROJECTED-REEXPANSION-FIX-01: an
                            // already-projected drop is the residual destruction
                            // emitted by the first elaboration pass. Keeping it
                            // preserves exactly-once destruction; re-expanding it
                            // would duplicate it (R*R). See
                            // AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md.
                            if !place.projection().is_empty() {
                                new_instructions.push(instr.clone());
                                map.push(Some(new_idx));
                                continue;
                            }
                            // Partial move — expand to per-field conditional drops
                            // Look up the struct type of the dropped variable
                            if local >= mir.locals.len() {
                                new_instructions.push(instr.clone());
                                map.push(Some(new_idx));
                                continue;
                            }
                            let local_decl = &mir.locals[local];
                            // E3.3: Uses SemanticArena instead of TypeContext.
                            let struct_fields = if let Some(
                                crate::semantic_arena::ArenaTypeKind::Struct(_, fields),
                            ) =
                                self.semantic.lookup_type_by_id(local_decl.ty)
                            {
                                fields
                                    .iter()
                                    .map(|(fsym, ftid)| {
                                        (
                                            self.semantic.pool().get(*fsym).to_string(),
                                            self.semantic.type_id_to_shahin_type(*ftid),
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            } else {
                                Vec::new()
                            };

                            if struct_fields.is_empty() {
                                // Not a struct or no fields — fallback to whole drop
                                new_instructions.push(instr.clone());
                                map.push(Some(new_idx));
                                continue;
                            }

                            // For unreachable blocks (missing point state), fall back to
                            // global field_init_states (original behavior). Unreachable
                            // blocks do not execute, so this is safe.
                            let point_state_available = self.point_states.contains_key(&drop_loc);

                            for (field_idx, (_field_name, field_type)) in
                                struct_fields.iter().enumerate()
                            {
                                if !self.type_needs_drop(field_type) {
                                    continue; // Skip fields that don't need dropping
                                }
                                let field_id = field_idx as FieldId;

                                // Prefer per-point field state (from CFG dataflow) so that
                                // MaybeInit fields are correctly detected at this drop point.
                                // Fall back to global field_init_states for unreachable blocks.
                                //
                                // A per-point state that never mentions this field but
                                // records a MOVE of it *from an earlier statement* can
                                // still say the field is gone from here ON: such a move
                                // dominates the drop point, so the field is already
                                // consumed and must not be dropped again. The scan stops
                                // at this drop and skips the drop's own block prefix, so
                                // a later re-initialization is never hidden by it.
                                let moved_before_point = self.point_states.contains_key(&drop_loc)
                                    && self.field_moved_before(&(local, field_id), drop_loc);
                                let field_state = if moved_before_point {
                                    InitState::Uninit
                                } else if let Some(ps) = self.point_states.get(&drop_loc) {
                                    ps.fields.get(&(local, field_id)).copied().unwrap_or_else(
                                        || {
                                            if ps
                                                .locals
                                                .get(&local)
                                                .copied()
                                                .unwrap_or(InitState::Init)
                                                == InitState::Uninit
                                            {
                                                InitState::Uninit
                                            } else {
                                                InitState::Init
                                            }
                                        },
                                    )
                                } else {
                                    self.field_init_states
                                        .get(&(local, field_id))
                                        .copied()
                                        .unwrap_or(InitState::Init)
                                };

                                match field_state {
                                    InitState::Uninit => continue, // moved - do not drop
                                    InitState::MaybeInit => {
                                        // Fail-closed: emit controlled error for ambiguous field.
                                        self.had_maybe_init_failure = true;
                                        self.errors.push(format!(
                                            "drop elaboration: MaybeInit field {} of local {} at {:?} - cannot safely drop or skip",
                                            field_id, local, drop_loc
                                        ));
                                        continue; // skip (leak) rather than double-free
                                    }
                                    InitState::Init => {} // drop unconditionally
                                }

                                let field_place = Place::Local {
                                    local,
                                    projection: vec![Projection::Field(field_id)],
                                };

                                // Check if this field has its own drop flag
                                if let Some(&flag_id) =
                                    self.field_drop_flags.get(&(local, field_id))
                                {
                                    let cond_reg =
                                        self.next_flag_id + 2000 + local * 100 + field_id as usize;
                                    let flag_place = Place::local_only(flag_id);
                                    new_instructions.push(Instruction::Assign(
                                        Place::local_only(cond_reg),
                                        Rvalue::Use(
                                            self.bool_type,
                                            Operand::Copy(self.bool_type, flag_place),
                                        ),
                                    ));
                                    new_instructions.push(Instruction::Drop(
                                        field_place,
                                        crate::mir::DROP_ID_UNASSIGNED,
                                    ));
                                    new_instructions.push(Instruction::Assign(
                                        Place::local_only(flag_id),
                                        Rvalue::Use(
                                            self.bool_type,
                                            Operand::Constant(
                                                self.bool_type,
                                                Constant::Bool(false),
                                            ),
                                        ),
                                    ));
                                } else {
                                    // No per-field flag — generate unconditional field drop
                                    new_instructions.push(Instruction::Drop(
                                        field_place,
                                        crate::mir::DROP_ID_UNASSIGNED,
                                    ));
                                }
                            }

                            // Also clear the parent drop flag if it exists
                            if let Some(&flag_id) = self.drop_flags.get(&local) {
                                new_instructions.push(Instruction::Assign(
                                    Place::local_only(flag_id),
                                    Rvalue::Use(
                                        self.bool_type,
                                        Operand::Constant(self.bool_type, Constant::Bool(false)),
                                    ),
                                ));
                            }
                        }
                    }
                } else {
                    // A drop this pass decided not to schedule (a scope-exit
                    // destruction of a value the path never initialized) is
                    // removed here, just like a `Dead` style.
                    let pruned = matches!(instr, Instruction::Drop(_, _))
                        && escape_pruned.contains(&Location {
                            block: block.id,
                            statement: stmt_idx,
                        });
                    if !pruned {
                        new_instructions.push(instr.clone());
                    }
                }

                let emitted = new_instructions.len() > new_idx;
                map.push(if emitted { Some(new_idx) } else { None });
            }

            // The implicit terminator boundary is also a valid location for
            // call-argument MoveRecords. Preserve it across Drop removal or
            // expansion so a record anchored at the call remains on that call.
            map.push(Some(new_instructions.len()));

            block.instructions = new_instructions;
            remap.push((block.id, map));
        }
        mir.apply_statement_remap(&remap);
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
                Rvalue::Use(
                    self.bool_type,
                    Operand::Constant(self.bool_type, Constant::Bool(initial_value)),
                ),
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
                Rvalue::Use(
                    self.bool_type,
                    Operand::Constant(self.bool_type, Constant::Bool(initial_value)),
                ),
            ));
        }

        if !init_instructions.is_empty() {
            let k = init_instructions.len();
            let block_id;
            let existing_len;
            {
                let block = &mut mir.blocks[0];
                block_id = block.id;
                let existing = std::mem::take(&mut block.instructions);
                existing_len = existing.len();
                block.instructions = init_instructions;
                block.instructions.extend(existing);
            }
            // (1B/D2) The prepend shifted every existing instruction of block 0
            // down by `k`; re-anchor that block's records so lowering-time
            // coordinates stay valid.
            let mut map: Vec<Option<usize>> = (0..existing_len).map(|o| Some(o + k)).collect();
            map.push(Some(existing_len + k));
            mir.apply_statement_remap(&[(block_id, map)]);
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
pub fn elaborate_drops(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    bool_type: TypeId,
) -> Vec<String> {
    elaborate_drops_reporting_failures(mir, semantic, bool_type).0
}

/// `elaborate_drops`, also answering whether the elaborator met a drop it
/// could not schedule (`MaybeInit` field).
///
/// The SECOND pass (inside the unified borrow checker) runs after this one; a
/// failure it meets is a real unscheduled destruction. A caller that needs to
/// tell "legacy host" from "genuine failure" uses this flag, because the first
/// pass legitimately reports the same shape on MIR that the second pass then
/// resolves.
pub fn elaborate_drops_reporting_failures(
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    bool_type: TypeId,
) -> (Vec<String>, bool) {
    let mut elaboration = DropElaboration::new(mir.locals.len(), semantic, bool_type);
    elaboration.build_move_data(mir);
    let errors = elaboration.elaborate_function(mir);
    let failed = elaboration.had_maybe_init_failure();
    (errors, failed)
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

        // A heap string is a real droppable field type.
        let field_type = ShahinType::Str;

        let fields = vec![
            ("a".to_string(), field_type.clone()),
            ("b".to_string(), field_type),
        ];
        sa.register_struct_legacy("Pair", fields);

        // Look up the correct TypeId for the Pair struct
        let struct_type_id = sa
            .lookup_type_id_by_name("Pair")
            .expect("Pair should be registered");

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
        mir.blocks[block].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));

        // Set local type to the struct type so lookup works
        // (already done via add_local with struct_type_id)

        de.elaborate_drops_in_mir(&mut mir);

        // Should have generated a Drop for field 1 but not field 0
        let drop_count = mir.blocks[block]
            .instructions
            .iter()
            .filter(|i| matches!(i, Instruction::Drop(_, _)))
            .count();
        assert_eq!(
            drop_count, 1,
            "Should drop only 1 field (the non-moved one)"
        );

        // Verify the dropped field is the right one
        let has_field1_drop = mir.blocks[block].instructions.iter().any(|i| {
            matches!(i, Instruction::Drop(Place::Local { local: 0, projection }, _ )
                if !projection.is_empty()
            )
        });
        assert!(has_field1_drop, "Should have Drop instruction for field 1");
    }

    #[test]
    fn f_proj_reexpansion_elaborate_drops_is_idempotent_at_r2() {
        // AO-DROP-PROJECTED-REEXPANSION-FIX-01 regression: a partially-moved
        // struct with TWO residual drop-owning fields (R = 2) must be dropped
        // exactly twice, and a second elaboration pass must not multiply that
        // to R*R = 4. See AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md section 6.
        let mut sa = SemanticArena::new();
        let field_type = ShahinType::Str;
        let fields = vec![
            ("a".to_string(), field_type.clone()),
            ("b".to_string(), field_type.clone()),
            ("c".to_string(), field_type),
        ];
        sa.register_struct_legacy("Triple", fields);

        let struct_type_id = sa
            .lookup_type_id_by_name("Triple")
            .expect("Triple should be registered");

        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);
        de.mark_field_moved(0, 0); // partial move of field 0 -> R = 2

        assert_eq!(de.drop_style(0), DropStyle::Open);

        let mut mir = MirFunction::new();
        mir.name = Some("f_proj".to_string());
        mir.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));
        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));

        fn drop_count(mir: &MirFunction, block: usize) -> usize {
            mir.blocks[block]
                .instructions
                .iter()
                .filter(|i| matches!(i, Instruction::Drop(_, _)))
                .count()
        }

        // Pass 1 expands the whole-local drop into the R = 2 residual field drops.
        de.elaborate_drops_in_mir(&mut mir);
        assert_eq!(
            drop_count(&mir, block),
            2,
            "pass 1 must emit one drop per residual field (R = 2)"
        );

        // Pass 2 is the shipping second call (from borrow_check): it must be a
        // no-op on already-projected drops, NOT R*R.
        de.elaborate_drops_in_mir(&mut mir);
        assert_eq!(
            drop_count(&mir, block),
            2,
            "second elaboration pass must be idempotent (R, not R*R)"
        );

        // Every surviving drop must be a projected field drop of local 0.
        let all_projected = mir.blocks[block]
            .instructions
            .iter()
            .filter(|i| matches!(i, Instruction::Drop(_, _)))
            .all(|i| {
                matches!(i, Instruction::Drop(Place::Local { local: 0, projection }, _)
                if !projection.is_empty())
            });
        assert!(
            all_projected,
            "all drops must be projected field drops of local 0"
        );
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
            field_init_states: [((0, 0), InitState::Uninit)].into_iter().collect(),
            partially_moved_locals: [0].into_iter().collect(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [((0, 0), InitState::Uninit)].into_iter().collect(),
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
            field_init_states: [((0, 0), InitState::Init)].into_iter().collect(),
            partially_moved_locals: HashSet::new(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [((0, 0), InitState::Uninit)].into_iter().collect(),
            partially_moved_locals: [0].into_iter().collect(),
        };

        de.merge_branches(&then_snap, &else_snap);
        // After merge: field 0 is MaybeInit → still in partially_moved_locals
        assert_eq!(de.drop_style(0), DropStyle::Open);
        assert_eq!(
            de.field_init_states.get(&(0, 0)),
            Some(&InitState::MaybeInit)
        );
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
            field_init_states: [((0, 0), InitState::Init)].into_iter().collect(),
            partially_moved_locals: HashSet::new(),
        };
        let else_snap = DropElaborationSnapshot {
            init_states: [(0, InitState::Init)].into_iter().collect(),
            moved_locals: HashSet::new(),
            field_init_states: [((0, 0), InitState::Init)].into_iter().collect(),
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
            ("x".to_string(), ShahinType::Str),
            ("y".to_string(), ShahinType::Str),
        ];
        sa.register_struct_legacy("Pair", fields);
        let struct_type_id = sa
            .lookup_type_id_by_name("Pair")
            .expect("Pair should be registered");

        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        let mut mir = MirFunction::new();
        mir.name = Some("test".to_string());
        mir.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));

        // Step 1: mark s as init (like after construction)
        de.mark_initialized(0);

        // Step 2: simulate a real field move-out: tmp = FieldAccess(Move(s), "x")
        // collect_init_states should see this consume and mark field 0 as Uninit.
        // (A `Copy` object is a READ, not a move -- see the AO-B1A test below.)
        let block = mir.add_block();
        mir.blocks[block].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::FieldAccess {
                result_ty: struct_type_id,
                object: Operand::Move(struct_type_id, Place::local_only(0)),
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
            Place::Local {
                local: 0,
                projection: vec![Projection::Field(0)],
            },
            Rvalue::Use(
                struct_type_id,
                Operand::Copy(struct_type_id, Place::local_only(1)),
            ),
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

    /// AO-B1A (RC-2): a field READ (`Operand::Copy` object) must not be marked
    /// as a field move -- codegen deep-copies the payload, so the source field
    /// is still live and must be destroyed at scope exit. A real consume
    /// (`Operand::Move` object) must keep marking, exactly as before.
    #[test]
    fn test_copy_field_read_does_not_mark_field_moved() {
        let mut sa = SemanticArena::new();
        let fields = vec![
            ("x".to_string(), ShahinType::Str),
            ("y".to_string(), ShahinType::Str),
        ];
        sa.register_struct_legacy("Pair", fields);
        let struct_type_id = sa
            .lookup_type_id_by_name("Pair")
            .expect("Pair should be registered");

        let build = |operand_is_move: bool| {
            let mut mir = MirFunction::new();
            mir.name = Some("b1a".to_string());
            mir.add_local(struct_type_id, Mutability::Mutable, Some("s".to_string()));
            mir.add_local(struct_type_id, Mutability::Mutable, Some("tmp".to_string()));
            let block = mir.add_block();
            let object = if operand_is_move {
                Operand::Move(struct_type_id, Place::local_only(0))
            } else {
                Operand::Copy(struct_type_id, Place::local_only(0))
            };
            mir.blocks[block].push_instruction(Instruction::Assign(
                Place::local_only(1),
                Rvalue::FieldAccess {
                    result_ty: struct_type_id,
                    object,
                    field: "x".to_string(),
                    struct_type: "Pair".to_string(),
                },
            ));
            mir.blocks[block].terminator = Terminator::Return { value: None };
            mir
        };

        // READ: no partial move, the struct stays fully initialised.
        let mut de = DropElaboration::new(10, &sa, TypeId(0));
        de.mark_initialized(0);
        de.collect_init_states(&build(false));
        assert!(
            !de.partially_moved_locals.contains(&0),
            "a field READ must not mark the struct partially moved"
        );
        assert_ne!(
            de.field_init_states.get(&(0, 0)),
            Some(&InitState::Uninit),
            "a field READ must not mark the field Uninit"
        );
        assert_eq!(
            de.drop_style(0),
            DropStyle::Static,
            "a read-only struct keeps its whole-local destruction"
        );

        // CONSUME: still marks (negative control for the predicate change).
        let mut de2 = DropElaboration::new(10, &sa, TypeId(0));
        de2.mark_initialized(0);
        de2.collect_init_states(&build(true));
        assert!(
            de2.partially_moved_locals.contains(&0),
            "a real field consume must still mark the struct partially moved"
        );
        assert_eq!(de2.field_init_states.get(&(0, 0)), Some(&InitState::Uninit));
        assert_eq!(de2.drop_style(0), DropStyle::Open);
    }

    #[test]
    fn test_type_needs_drop() {
        let sa = SemanticArena::new();
        let de = DropElaboration::new(10, &sa, TypeId(0));

        assert!(!de.type_needs_drop(&ShahinType::Number));
        assert!(!de.type_needs_drop(&ShahinType::Boolean));
        assert!(!de.type_needs_drop(&ShahinType::Ref(Box::new(ShahinType::Number), false)));
        assert!(de.type_needs_drop(&ShahinType::Str));
        // Spec 04_ownership.md §3.6: a raw pointer is a non-owning address.
        assert!(!de.type_needs_drop(&ShahinType::Pointer(Box::new(ShahinType::Number))));

        // Struct with all primitive fields → doesn't need drop
        let prim_fields = vec![
            ("x".to_string(), ShahinType::Number),
            ("y".to_string(), ShahinType::Boolean),
        ];
        assert!(!de.type_needs_drop(&ShahinType::Struct("Prim".to_string(), prim_fields)));

        // A struct with only a pointer field owns nothing.
        let ptr_fields = vec![
            (
                "p".to_string(),
                ShahinType::Pointer(Box::new(ShahinType::Number)),
            ),
            ("x".to_string(), ShahinType::Number),
        ];
        assert!(!de.type_needs_drop(&ShahinType::Struct("Raw".to_string(), ptr_fields)));

        // Positive control: a heap-owning field still forces destructor glue.
        let str_fields = vec![
            ("s".to_string(), ShahinType::Str),
            ("x".to_string(), ShahinType::Number),
        ];
        assert!(de.type_needs_drop(&ShahinType::Struct("Mixed".to_string(), str_fields)));
    }

    // ========================================================================
    // AO-DROP-SCHEDULE-FIX-01 regression tests
    //
    // The audit defect (AO-DROP-SCHEDULE-AUDIT-01) was: `StorageDead` was
    // (mis)treated as a move, so a single global final `Uninit` pruned every
    // `Drop` for a local — including a `Drop` that precedes the `StorageDead`
    // or lives on a cleanup block. These tests pin the repaired, per-point
    // behavior. The old test `storage_dead_marks_path_moved_and_prunes_...`
    // asserted the *defect* (count == 0) and has been replaced.
    // ========================================================================

    fn count_drops(m: &MirFunction) -> usize {
        m.blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .filter(|i| matches!(i, Instruction::Drop(_, _)))
            .count()
    }

    fn str_const(sa: &SemanticArena, s: &str) -> Rvalue {
        let str_ty = sa.string_type();
        Rvalue::Use(
            str_ty,
            Operand::Constant(str_ty, Constant::String(s.to_string())),
        )
    }

    /// Precompute the per-point analysis on a hand-built MIR and assert the
    /// state/style at a point, so the test can distinguish per-point
    /// correctness from the final-MIR outcome.
    fn assert_point(
        mir: &MirFunction,
        sa: &SemanticArena,
        bool_ty: TypeId,
        loc: Location,
        local: LocalId,
        expect_state: InitState,
        expect_style: DropStyle,
    ) {
        let mut de = DropElaboration::new(mir.locals.len(), sa, bool_ty);
        de.build_move_data(mir);
        de.collect_init_states(mir);
        de.compute_point_states(mir);
        assert_eq!(
            de.state_at(loc, local),
            Some(expect_state),
            "per-point state at {:?} for local {}",
            loc,
            local
        );
        assert_eq!(
            de.drop_style_at(local, loc),
            expect_style,
            "per-point drop style at {:?} for local {}",
            loc,
            local
        );
    }

    #[test]
    fn call_destination_initializes_only_on_normal_return() {
        let sa = SemanticArena::new();
        let ty = sa.string_type();
        let mut mir = MirFunction::new();
        mir.add_local(ty, Mutability::Mutable, None);

        let call = mir.add_block();
        let normal = mir.add_block();
        let unwind = mir.add_block();
        mir.entry = call;
        mir.blocks[call].terminator = Terminator::Call {
            func: Operand::Constant(ty, Constant::String("callee".to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), normal)),
            target: normal,
            unwind,
            return_type: Some(ty),
        };
        mir.blocks[normal].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[normal].terminator = Terminator::Return { value: None };
        mir.blocks[unwind].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[unwind].terminator = Terminator::Return { value: None };

        let mut de = DropElaboration::new(mir.locals.len(), &sa, ty);
        de.build_move_data(&mir);
        de.collect_init_states(&mir);
        de.compute_point_states(&mir);

        assert_eq!(
            de.state_at(
                Location {
                    block: normal,
                    statement: 0
                },
                0
            ),
            Some(InitState::Init),
            "the returned value is initialized on the normal edge"
        );
        assert_eq!(
            de.state_at(
                Location {
                    block: unwind,
                    statement: 0
                },
                0
            ),
            Some(InitState::Uninit),
            "a call that unwinds has not initialized its destination"
        );

        let mut elaborated = mir.clone();
        DropElaboration::new(elaborated.locals.len(), &sa, ty).elaborate_function(&mut elaborated);
        assert_eq!(
            count_drops(&elaborated),
            1,
            "elaboration keeps the normal-return drop and prunes the unwind drop"
        );
    }

    #[test]
    fn call_destination_is_initialized_when_backend_uses_shared_normal_target() {
        let sa = SemanticArena::new();
        let ty = sa.string_type();
        let mut mir = MirFunction::new();
        mir.add_local(ty, Mutability::Mutable, None);

        let call = mir.add_block();
        let continuation = mir.add_block();
        mir.entry = call;
        mir.blocks[call].terminator = Terminator::Call {
            func: Operand::Constant(ty, Constant::String("callee".to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), continuation)),
            target: continuation,
            unwind: continuation,
            return_type: Some(ty),
        };
        mir.blocks[continuation].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[continuation].terminator = Terminator::Return { value: None };

        let mut de = DropElaboration::new(mir.locals.len(), &sa, ty);
        de.build_move_data(&mir);
        de.collect_init_states(&mir);
        de.compute_point_states(&mir);

        assert_eq!(
            de.state_at(
                Location {
                    block: continuation,
                    statement: 0
                },
                0
            ),
            Some(InitState::Init),
            "the current backend emits a plain call and follows the shared normal target"
        );
    }

    /// FIX-1 — `Drop` immediately before `StorageDead` (same block). The drop
    /// must survive; the `StorageDead` must not flip the state to `Uninit`.
    #[test]
    fn fix1_drop_before_storage_dead_is_kept() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix1".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let b = mir.add_block();
        mir.entry = b;
        mir.blocks[b].push_instruction(Instruction::StorageLive(0));
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "بيكل"),
        ));
        mir.blocks[b].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[b].push_instruction(Instruction::StorageDead(0));
        mir.blocks[b].terminator = Terminator::Return { value: None };

        let loc = Location {
            block: b,
            statement: 2,
        };
        assert_point(
            &mir,
            &sa,
            bool_ty,
            loc,
            0,
            InitState::Init,
            DropStyle::Static,
        );

        elaborate_drops(&mut mir, &sa, bool_ty);
        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-1: a Drop before StorageDead must not be pruned"
        );
    }

    /// FIX-2 — the audit fixture: `StorageDead` on the body block while the
    /// scheduled `Drop` lands on a cleanup block. Exactly one `Drop` must
    /// survive on the path (the body/cleanup duplicate collapses), and the
    /// pre-`StorageDead` state must be `Init`.
    #[test]
    fn fix2_body_storage_dead_and_cleanup_drop_survive_once() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix2".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("ش".to_string()));
        let body = mir.add_block();
        let cleanup = mir.add_block();
        mir.entry = body;
        mir.blocks[body].push_instruction(Instruction::StorageLive(0));
        mir.blocks[body].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "بيكل"),
        ));
        // `lower_block_statement` scope exit emits StorageDead on the body block:
        mir.blocks[body].push_instruction(Instruction::StorageDead(0));
        mir.blocks[body].terminator = Terminator::Goto(cleanup);
        // `drop_all_active_locals` cleanup sweep emits the scheduled Drop:
        mir.blocks[cleanup].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[cleanup].push_instruction(Instruction::StorageDead(0));
        mir.blocks[cleanup].terminator = Terminator::Return { value: None };

        // The cleanup-block drop sees the body block's post-state (Init).
        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: cleanup,
                statement: 0,
            },
            0,
            InitState::Init,
            DropStyle::Static,
        );

        // Mirrors the real pipeline (NLL inserts an extra drop at the return).
        crate::nll::insert_automatic_drops(&mut mir, &sa);
        assert!(count_drops(&mir) >= 1, "schedule must carry a Drop");
        elaborate_drops(&mut mir, &sa, bool_ty);

        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-2: exactly one Drop must survive (body StorageDead + cleanup Drop)"
        );
    }

    /// FIX-2 control — identical schedule with NO `StorageDead` anywhere keeps
    /// the drop, isolating `StorageDead` as the trigger.
    #[test]
    fn fix2_control_without_storage_dead_keeps_drop() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix2_control".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let cb = mir.add_block();
        let cc = mir.add_block();
        mir.entry = cb;
        mir.blocks[cb].push_instruction(Instruction::StorageLive(0));
        mir.blocks[cb].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "بيكل"),
        ));
        mir.blocks[cb].terminator = Terminator::Goto(cc);
        mir.blocks[cc].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[cc].terminator = Terminator::Return { value: None };

        elaborate_drops(&mut mir, &sa, bool_ty);
        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-2 control: without a StorageDead the scheduled Drop survives"
        );
    }

    /// FIX-3 — a genuinely moved value must not be dropped; an initialized
    /// value must be. `Drop(local0)` is `Dead` (local0 was moved into local1);
    /// `Drop(local1)` is `Static` and survives.
    #[test]
    fn fix3_moved_value_drop_is_pruned() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix3".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("ش1".to_string()));
        mir.add_local(str_ty, Mutability::Immutable, Some("ش2".to_string()));
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        mir.entry = b0;
        mir.blocks[b0].push_instruction(Instruction::StorageLive(0));
        mir.blocks[b0].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "بيكل"),
        ));
        mir.blocks[b0].push_instruction(Instruction::StorageLive(1));
        mir.blocks[b0].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(0))),
        ));
        mir.blocks[b0].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        )); // stmt 4
        mir.blocks[b0].push_instruction(Instruction::Drop(
            Place::local_only(1),
            crate::mir::DROP_ID_UNASSIGNED,
        )); // stmt 5
        mir.blocks[b0].push_instruction(Instruction::StorageDead(1));
        mir.blocks[b0].push_instruction(Instruction::StorageDead(0));
        mir.blocks[b0].terminator = Terminator::Goto(b1);
        mir.blocks[b1].terminator = Terminator::Return { value: None };

        // local0 is Uninit (moved) at its drop → Dead; local1 is Init → Static.
        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: b0,
                statement: 4,
            },
            0,
            InitState::Uninit,
            DropStyle::Dead,
        );
        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: b0,
                statement: 5,
            },
            1,
            InitState::Init,
            DropStyle::Static,
        );

        elaborate_drops(&mut mir, &sa, bool_ty);

        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-3: only the initialized value's Drop may survive"
        );
        let surviving_is_local1 = mir
            .blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .any(|i| matches!(i, Instruction::Drop(p, _) if p.local() == 1 && p.is_simple()));
        assert!(
            surviving_is_local1,
            "FIX-3: the surviving Drop must be for local 1"
        );
    }

    /// FIX-5 — multiple control-flow paths with different initialization
    /// states: one branch initializes the local, the other does not → after
    /// the merge the state is `MaybeInit` → the drop is retained as
    /// `Conditional` (conservative), never pruned.
    #[test]
    fn fix5_multi_path_maybe_init_is_conditional() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix5".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let entry = mir.add_block();
        let then_b = mir.add_block();
        let else_b = mir.add_block();
        let merge = mir.add_block();
        mir.entry = entry;
        mir.blocks[entry].push_instruction(Instruction::StorageLive(0));
        mir.blocks[entry].terminator = Terminator::SwitchInt {
            discr: Operand::Constant(bool_ty, Constant::Bool(true)),
            targets: vec![(1, then_b)],
            otherwise: else_b,
        };
        mir.blocks[then_b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "then"),
        ));
        mir.blocks[then_b].terminator = Terminator::Goto(merge);
        mir.blocks[else_b].terminator = Terminator::Goto(merge);
        mir.blocks[merge].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[merge].push_instruction(Instruction::StorageDead(0));
        mir.blocks[merge].terminator = Terminator::Return { value: None };

        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: merge,
                statement: 0,
            },
            0,
            InitState::MaybeInit,
            DropStyle::Conditional,
        );

        elaborate_drops(&mut mir, &sa, bool_ty);
        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-5: a MaybeInit drop must be retained (conservatively)"
        );
    }

    /// FIX-5b — both branches initialize the local → merge is `Init` → the drop
    /// is `Static` and retained unconditionally.
    #[test]
    fn fix5b_both_branches_init_is_static() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix5b".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        let entry = mir.add_block();
        let then_b = mir.add_block();
        let else_b = mir.add_block();
        let merge = mir.add_block();
        mir.entry = entry;
        mir.blocks[entry].push_instruction(Instruction::StorageLive(0));
        mir.blocks[entry].terminator = Terminator::SwitchInt {
            discr: Operand::Constant(bool_ty, Constant::Bool(true)),
            targets: vec![(1, then_b)],
            otherwise: else_b,
        };
        mir.blocks[then_b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "then"),
        ));
        mir.blocks[then_b].terminator = Terminator::Goto(merge);
        mir.blocks[else_b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "else"),
        ));
        mir.blocks[else_b].terminator = Terminator::Goto(merge);
        mir.blocks[merge].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[merge].push_instruction(Instruction::StorageDead(0));
        mir.blocks[merge].terminator = Terminator::Return { value: None };

        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: merge,
                statement: 0,
            },
            0,
            InitState::Init,
            DropStyle::Static,
        );

        elaborate_drops(&mut mir, &sa, bool_ty);
        assert_eq!(
            count_drops(&mir),
            1,
            "FIX-5b: both paths Init → Static drop kept"
        );
    }

    /// FIX-5c — one branch moves the value out, the other does not → the merge
    /// state is `MaybeInit` → the drop is `Conditional` (conservative), never
    /// pruned as `Dead`.
    #[test]
    fn fix5c_one_branch_moved_is_conditional() {
        let sa = SemanticArena::new();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("fix5c".to_string());
        mir.add_local(str_ty, Mutability::Immutable, Some("s".to_string()));
        mir.add_local(str_ty, Mutability::Immutable, Some("t".to_string()));
        let entry = mir.add_block();
        let then_b = mir.add_block();
        let else_b = mir.add_block();
        let merge = mir.add_block();
        mir.entry = entry;
        mir.blocks[entry].push_instruction(Instruction::StorageLive(0));
        mir.blocks[entry].push_instruction(Instruction::Assign(
            Place::local_only(0),
            str_const(&sa, "s"),
        ));
        mir.blocks[entry].push_instruction(Instruction::StorageLive(1));
        mir.blocks[entry].push_instruction(Instruction::Assign(
            Place::local_only(1),
            str_const(&sa, "t"),
        ));
        mir.blocks[entry].terminator = Terminator::SwitchInt {
            discr: Operand::Constant(bool_ty, Constant::Bool(true)),
            targets: vec![(1, then_b)],
            otherwise: else_b,
        };
        // then: move s into t → s becomes Uninit on this path
        mir.blocks[then_b].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(0))),
        ));
        mir.blocks[then_b].terminator = Terminator::Goto(merge);
        mir.blocks[else_b].terminator = Terminator::Goto(merge);
        mir.blocks[merge].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[merge].push_instruction(Instruction::Drop(
            Place::local_only(1),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[merge].terminator = Terminator::Return { value: None };

        assert_point(
            &mir,
            &sa,
            bool_ty,
            Location {
                block: merge,
                statement: 0,
            },
            0,
            InitState::MaybeInit,
            DropStyle::Conditional,
        );

        elaborate_drops(&mut mir, &sa, bool_ty);
        // Both locals' drops are retained: local0 conditional, local1 static.
        assert_eq!(
            count_drops(&mir),
            2,
            "FIX-5c: the maybe-moved value's drop must be retained, never pruned"
        );
    }

    /// A field moved inside a loop has a definitely-initialized state on the
    /// zero-iteration exit and an uninitialized state after an iteration. The
    /// join must therefore be MaybeInit. Until field drop flags have a real
    /// guarded emitter, reject at that exact drop instead of leaking or
    /// unconditionally destroying the field.
    #[test]
    fn loop_partial_field_drop_is_maybeinit_and_fails_closed() {
        let mut sa = SemanticArena::new();
        sa.register_struct_legacy(
            "Triple",
            vec![
                ("a".to_string(), ShahinType::Str),
                ("b".to_string(), ShahinType::Str),
                ("c".to_string(), ShahinType::Str),
            ],
        );
        let triple_ty = sa.lookup_type_id_by_name("Triple").unwrap();
        let str_ty = sa.string_type();
        let bool_ty = sa.boolean_type();

        let mut mir = MirFunction::new();
        mir.name = Some("loop_partial_field".to_string());
        mir.add_local(triple_ty, Mutability::Mutable, Some("triple".to_string()));
        mir.add_local(str_ty, Mutability::Mutable, Some("taken".to_string()));
        let entry = mir.add_block();
        let header = mir.add_block();
        let body = mir.add_block();
        let exit = mir.add_block();
        mir.entry = entry;

        mir.blocks[entry].push_instruction(Instruction::StorageLive(0));
        mir.blocks[entry].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::StructConstruct {
                result_ty: triple_ty,
                struct_type: "Triple".to_string(),
                fields: vec![
                    (
                        "a".to_string(),
                        Operand::Constant(str_ty, Constant::String("a".to_string())),
                    ),
                    (
                        "b".to_string(),
                        Operand::Constant(str_ty, Constant::String("b".to_string())),
                    ),
                    (
                        "c".to_string(),
                        Operand::Constant(str_ty, Constant::String("c".to_string())),
                    ),
                ],
            },
        ));
        mir.blocks[entry].terminator = Terminator::Goto(header);
        mir.blocks[header].terminator = Terminator::SwitchInt {
            discr: Operand::Constant(bool_ty, Constant::Bool(true)),
            targets: vec![(1, body)],
            otherwise: exit,
        };
        mir.blocks[body].push_instruction(Instruction::Assign(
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
        mir.blocks[body].push_instruction(Instruction::Drop(
            Place::local_only(1),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[body].terminator = Terminator::Goto(header);
        mir.blocks[exit].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[exit].terminator = Terminator::Return { value: None };

        let drop_location = Location {
            block: exit,
            statement: 0,
        };
        let mut analysis = DropElaboration::new(mir.locals.len(), &sa, bool_ty);
        analysis.build_move_data(&mir);
        analysis.collect_init_states(&mir);
        analysis.compute_point_states(&mir);
        let exit_state = analysis.point_states.get(&drop_location).unwrap();
        assert_eq!(exit_state.fields.get(&(0, 0)), Some(&InitState::MaybeInit));
        assert_eq!(analysis.drop_style_at(0, drop_location), DropStyle::Open);

        let errors = elaborate_drops(&mut mir, &sa, bool_ty);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("MaybeInit field 0")),
            "ambiguous loop-exit ownership must stop compilation: {errors:?}"
        );
        let exit_drops: Vec<_> = mir.blocks[exit]
            .instructions
            .iter()
            .filter_map(|instruction| match instruction {
                Instruction::Drop(place, _) if place.local() == 0 => {
                    Some(place.projection().to_vec())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            exit_drops.len(),
            2,
            "only the definitely initialized residual fields are scheduled"
        );
        assert!(exit_drops.iter().all(|projection| {
            matches!(
                projection.as_slice(),
                [Projection::Field(1)] | [Projection::Field(2)]
            )
        }));
    }

    /// Projected moves carried through a constructor must update the source
    /// field state at that instruction, so an open drop destroys only residual
    /// fields. Running drop elaboration twice must preserve that result.
    #[test]
    fn struct_construct_projected_move_drops_only_residual_field_idempotently() {
        let mut sa = SemanticArena::new();
        let fields = vec![
            ("a".to_string(), ShahinType::Str),
            ("b".to_string(), ShahinType::Str),
        ];
        sa.register_struct_legacy("Pair", fields);
        let struct_ty = sa.lookup_type_id_by_name("Pair").unwrap();

        let mut mir = MirFunction::new();
        mir.name = Some("open_disposition".to_string());
        mir.add_local(struct_ty, Mutability::Mutable, Some("s".to_string()));
        mir.add_local(TypeId(0), Mutability::Mutable, Some("out".to_string()));
        let b = mir.add_block();
        mir.entry = b;
        mir.blocks[b].push_instruction(Instruction::StorageLive(0));
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(0),
            Rvalue::StructConstruct {
                result_ty: struct_ty,
                struct_type: "Pair".into(),
                fields: vec![
                    ("a".into(), Operand::Constant(TypeId(0), Constant::Int(1))),
                    ("b".into(), Operand::Constant(TypeId(0), Constant::Int(2))),
                ],
            },
        ));
        // Transfer field a into another object through StructConstruct.
        mir.blocks[b].push_instruction(Instruction::Assign(
            Place::local_only(1),
            Rvalue::StructConstruct {
                result_ty: struct_ty,
                struct_type: "Pair".into(),
                fields: vec![
                    (
                        "a".into(),
                        Operand::Move(
                            TypeId(7),
                            Place::Local {
                                local: 0,
                                projection: vec![Projection::Field(0)],
                            },
                        ),
                    ),
                    (
                        "b".into(),
                        Operand::Constant(TypeId(7), Constant::String("b".into())),
                    ),
                ],
            },
        ));
        mir.blocks[b].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[b].terminator = Terminator::Return { value: None };

        let mut de = DropElaboration::new(mir.locals.len(), &sa, TypeId(0));
        de.build_move_data(&mir);
        de.collect_init_states(&mir);
        de.compute_point_states(&mir);

        assert!(de.elaborate_function(&mut mir).is_empty());
        let residual = mir.blocks[b]
            .instructions
            .iter()
            .filter_map(|instr| {
                if let Instruction::Drop(place, _) = instr {
                    Some(place.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            residual,
            vec![Place::Local {
                local: 0,
                projection: vec![Projection::Field(1)]
            }]
        );

        let once = mir.clone();
        assert!(elaborate_drops(&mut mir, &sa, TypeId(0)).is_empty());
        let residual_twice = mir.blocks[b]
            .instructions
            .iter()
            .filter_map(|instr| {
                if let Instruction::Drop(place, _) = instr {
                    Some(place.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(residual_twice, residual);
        assert_eq!(
            mir.blocks[b].instructions.len(),
            once.blocks[b].instructions.len()
        );
    }

    // ========================================================================
    // AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2: pre-optimizer drop-pipeline
    // record re-anchoring (acceptance D2-9 / D2-10 / D2-11).
    // ========================================================================

    /// The `read_fld_reinit_whole` shape at whole-local granularity: a move, an
    /// overwrite that produces a `Dead` drop, then a second move. Two move
    /// records are anchored (lowering-time coordinates) to the two serving
    /// `Assign(.., move(0))` instructions at OLD indices 1 and 4.
    fn reinit_shape_mir() -> (MirFunction, BlockId) {
        let mut mir = MirFunction::new();
        for _ in 0..6 {
            mir.add_local(TypeId(0), Mutability::Immutable, None);
        }
        let b = mir.add_block();
        let move_rv =
            |src: LocalId| Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(src)));
        let init_rv = Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1)));
        // 0: Assign(1, const)        unrelated init
        mir.blocks[b].push_instruction(Instruction::Assign(Place::local_only(1), init_rv.clone()));
        // 1: Assign(2, move(0))      <- record A serves this
        mir.blocks[b].push_instruction(Instruction::Assign(Place::local_only(2), move_rv(0)));
        // 2: Drop(0)                 <- Dead (0 was moved at [1]); removed by elaboration
        mir.blocks[b].push_instruction(Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        // 3: Assign(0, const)        reinitialize
        mir.blocks[b].push_instruction(Instruction::Assign(Place::local_only(0), init_rv.clone()));
        // 4: Assign(3, move(0))      <- record B serves this
        mir.blocks[b].push_instruction(Instruction::Assign(Place::local_only(3), move_rv(0)));
        // 5: Drop(2)                 Static, kept
        mir.blocks[b].push_instruction(Instruction::Drop(
            Place::local_only(2),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        // 6: Drop(3)                 Static, kept
        mir.blocks[b].push_instruction(Instruction::Drop(
            Place::local_only(3),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.blocks[b].terminator = Terminator::Return { value: None };

        mir.add_move_record(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b,
                statement: 1,
            },
            terminal: false,
            fact: None,
        });
        mir.add_move_record(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b,
                statement: 4,
            },
            terminal: false,
            fact: None,
        });
        (mir, b)
    }

    /// D2-9: at the exact reinit/overwrite shape, `elaborate_drops` removes the
    /// `Dead` whole-local drop and the surviving move records must follow their
    /// serving instructions exactly. Record B must move OLD 4 -> NEW 3 (not stay
    /// at the stale 4), so the emit/serve imbalance that caused the false-Move
    /// is gone.
    #[test]
    fn test_elaborate_drops_reanchors_move_record_at_reinit_shape() {
        let sa = SemanticArena::new();
        let (mut mir, b) = reinit_shape_mir();
        let terminator_boundary = mir.blocks[b].instructions.len();
        mir.add_move_record(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b,
                statement: terminator_boundary,
            },
            terminal: false,
            fact: None,
        });

        // Lowering-time anchors are correct before the pipeline runs.
        assert_eq!(mir.move_records[0].location.statement, 1);
        assert_eq!(mir.move_records[1].location.statement, 4);

        elaborate_drops(&mut mir, &sa, TypeId(0));

        {
            let block = &mir.blocks[b];
            assert!(
                !block
                    .instructions
                    .iter()
                    .any(|i| matches!(i, Instruction::Drop(p, _) if p.local() == 0)),
                "the Dead whole-local Drop(0) must be removed"
            );
            assert_eq!(
                block.instructions.len(),
                6,
                "exactly one instruction removed"
            );
        }

        assert_eq!(
            mir.move_records[0].location.statement, 1,
            "record A survives at its index"
        );
        assert_eq!(
            mir.move_records[1].location.statement, 3,
            "record B must follow its serving instruction (stale +1 corrected)"
        );
        assert_eq!(
            mir.move_records[2].location.statement,
            mir.blocks[b].instructions.len(),
            "terminator-boundary records must follow drop removal/expansion"
        );

        // Strong form: each record points at the instruction that actually
        // serves it (an `Assign` consuming `move(record.place)`).
        let block = &mir.blocks[b];
        for rec in &mir.move_records[..2] {
            assert_ne!(rec.location.statement, ORPHAN_SENTINEL);
            match &block.instructions[rec.location.statement] {
                Instruction::Assign(_, Rvalue::Use(_, Operand::Move(_, src))) => {
                    assert_eq!(
                        src, &rec.place,
                        "the record must name the place its serving move consumes"
                    );
                }
                other => panic!(
                    "record at stmt {} does not serve a move: {:?}",
                    rec.location.statement, other
                ),
            }
        }
    }

    /// D2-10: `elaborate_drops` runs twice on the shipping path
    /// (`ast_to_mir.rs:595` then `borrow_check.rs:906`). Running it a second
    /// time on an already-elaborated, record-bearing function must not shift the
    /// records again (the second map is identity for stable output).
    #[test]
    fn test_elaborate_drops_twice_does_not_double_shift_records() {
        let sa = SemanticArena::new();
        let (mut mir, b) = reinit_shape_mir();

        elaborate_drops(&mut mir, &sa, TypeId(0));
        let first: Vec<usize> = mir
            .move_records
            .iter()
            .map(|r| r.location.statement)
            .collect();
        let first_len = mir.blocks[b].instructions.len();

        elaborate_drops(&mut mir, &sa, TypeId(0));
        let second: Vec<usize> = mir
            .move_records
            .iter()
            .map(|r| r.location.statement)
            .collect();
        let second_len = mir.blocks[b].instructions.len();

        assert_eq!(first, second, "records must not drift on the second pass");
        assert_eq!(
            first_len, second_len,
            "instruction layout must be stable across passes"
        );
        assert_eq!(second, vec![1, 3], "and must equal the single-pass result");
    }

    /// D2-11 (fail-closed): when the pipeline removes the very instruction a
    /// record points at, that record becomes an explicit orphan. It is never
    /// silently rebound to a neighbouring instruction and no substitute record
    /// is invented (so the gate still sees it and cannot silently Accept).
    #[test]
    fn test_elaborate_drops_orphans_record_whose_serving_site_is_removed() {
        let sa = SemanticArena::new();
        let (mut mir, b) = reinit_shape_mir();
        // Repoint record B at the Dead Drop(0) at OLD index 2 -- an instruction
        // this pipeline run removes.
        mir.move_records[1].location = Location {
            block: b,
            statement: 2,
        };

        elaborate_drops(&mut mir, &sa, TypeId(0));

        assert_eq!(
            mir.move_records[1].location.statement, ORPHAN_SENTINEL,
            "a record whose serving instruction was removed must be orphaned"
        );
        assert_ne!(
            mir.move_records[1].location.statement, 1,
            "never silently rebound to a neighbouring instruction"
        );
        assert_eq!(
            mir.move_records.len(),
            2,
            "no substitute record is invented for an orphan"
        );
        // Non-vacuity: the orphan is still present (the gate therefore still
        // observes a move record with no serving move and cannot Accept).
        assert!(mir
            .move_records
            .iter()
            .any(|r| r.location.statement == ORPHAN_SENTINEL));
    }
}
