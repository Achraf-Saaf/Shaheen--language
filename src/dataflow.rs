//! # P1-B Generic Dataflow Infrastructure (R2.1 / R2.2 / R2.3)
//!
//! AMEND-D — this module is **generic analysis infrastructure**, NOT an
//! authority. There is NO verdict type, NO rejection channel, and NO reference
//! to `ownership_gate` in this file. The engine (`mir::DataflowAnalysis` +
//! `mir::DataflowSolver`) produces abstract states and a fixpoint only; it
//! never decides an OGA verdict.
//!
//! AMEND-A / AMEND-B — `PlaceState` and `BorrowState` are tracked per
//! **canonical Place (root local + projection path)**. Partial-move / partial
//! borrow information is preserved per projection:
//!
//! ```text
//! s         = Init
//! s.field_a = Moved
//! s.field_b = Init
//! ```
//!
//! AMEND-C — `Dropped` / `Expired` are representable states and are propagated
//! only from explicit MIR events (a `Drop` instruction). This file NEVER
//! infers, enforces, or rejects borrow legality based on lifetime/conflict
//! analysis; no NLL semantics live here.

use crate::mir::{
    BorrowKind, ControlFlowGraph, DataflowAnalysis, DataflowSolver, InlineAsmOperand, Instruction,
    LocalId, MirFunction, Operand, Place, Projection, Rvalue, Terminator,
};
use std::collections::HashMap;

// ============================================================================
// R2.2 — PlaceState (projection-aware)
// ============================================================================

/// Abstract state of a (canonical) Place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceState {
    Uninit,
    Init,
    Moved,
    PartiallyMoved,
    Dropped,
}

impl Default for PlaceState {
    fn default() -> Self {
        PlaceState::Uninit
    }
}

/// Join of two leaf place-state values (merge-point semantics).
///
/// Equal values join to themselves; differing values join to `PartiallyMoved`
/// (conservative "may be either, partially moved"). This is a finite-height
/// (≤ 2) commutative, associative, idempotent join-semilattice, which is what
/// guarantees worklist/fixpoint termination under lattice ordering (R2.1).
fn join_place(a: PlaceState, b: PlaceState) -> PlaceState {
    if a == b {
        a
    } else {
        PlaceState::PartiallyMoved
    }
}

/// Projection-aware place-state tree.
///
/// `state` is the value of this node AND the inherited default for any child
/// projection that has not been materialized. Children hold explicit overrides.
/// Querying the empty projection returns the derived **aggregate** of the node
/// (default joined with every materialized child), so a partial move surfaces
/// as `PartiallyMoved` on the root while per-projection facts stay intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceNode {
    pub state: PlaceState,
    pub children: HashMap<Projection, PlaceNode>,
}

impl PlaceNode {
    pub fn new(state: PlaceState) -> Self {
        Self {
            state,
            children: HashMap::new(),
        }
    }

    /// State of `proj` relative to this node.
    pub fn get(&self, proj: &[Projection]) -> PlaceState {
        if proj.is_empty() {
            return self.aggregate();
        }
        if let Some(child) = self.children.get(&proj[0]) {
            child.get(&proj[1..])
        } else {
            // No override: the child inherits this node's default.
            self.state
        }
    }

    /// Aggregate state of this node's own place: the inherited default joined
    /// with every materialized child's aggregate.
    fn aggregate(&self) -> PlaceState {
        if self.children.is_empty() {
            return self.state;
        }
        let mut acc = self.state;
        for child in self.children.values() {
            acc = join_place(acc, child.aggregate());
        }
        acc
    }

    /// Set the state of `proj` (materializing child overrides as needed).
    pub fn set(&mut self, proj: &[Projection], state: PlaceState) {
        if proj.is_empty() {
            // Whole-place overwrite: the entire subtree takes `state` and any
            // partial-move detail is cleared (a fresh whole write/move).
            self.state = state;
            self.children.clear();
            return;
        }
        let child = self
            .children
            .entry(proj[0].clone())
            .or_insert_with(|| PlaceNode::new(self.state));
        child.set(&proj[1..], state);
    }

    /// Deep, projection-aware join of two trees (AMEND-A: per-projection
    /// partial-move information must survive a merge).
    pub fn join(&mut self, other: &Self) {
        let self_default = self.state;
        let other_default = other.state;
        self.state = join_place(self_default, other_default);

        let mut keys: Vec<Projection> = Vec::new();
        for key in self.children.keys() {
            keys.push(key.clone());
        }
        for key in other.children.keys() {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }

        for key in keys {
            let left = self.children.get(&key).cloned();
            let right = other.children.get(&key).cloned();
            let mut merged = match (left, right) {
                (Some(l), Some(r)) => {
                    let mut m = l;
                    m.join(&r);
                    m
                }
                (Some(l), None) => {
                    // Other side has no explicit child here → it inherits the
                    // other side's default at this point.
                    let mut m = l;
                    let mut implicit = PlaceNode::new(other_default);
                    m.join(&implicit);
                    m
                }
                (None, Some(r)) => {
                    let mut m = r;
                    let mut implicit = PlaceNode::new(self_default);
                    m.join(&implicit);
                    m
                }
                (None, None) => continue,
            };
            self.children.insert(key, merged);
        }
    }
}

/// Canonical Place → `PlaceNode`, rooted at the root local.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceStateMap {
    roots: HashMap<LocalId, PlaceNode>,
}

impl PlaceStateMap {
    pub fn new() -> Self {
        Self {
            roots: HashMap::new(),
        }
    }

    pub fn get(&self, place: &Place) -> PlaceState {
        match place {
            Place::Local { local, projection } => self
                .roots
                .get(local)
                .map(|node| node.get(projection))
                .unwrap_or(PlaceState::Uninit),
        }
    }

    pub fn set(&mut self, place: &Place, state: PlaceState) {
        match place {
            Place::Local { local, projection } => {
                let root = self
                    .roots
                    .entry(*local)
                    .or_insert_with(|| PlaceNode::new(PlaceState::Uninit));
                root.set(projection, state);
            }
        }
    }

    /// Lattice join over the union of known root locals. A root present on one
    /// side only is carried over unchanged (absence = bottom/identity).
    pub fn join(&mut self, other: &Self) {
        let mut keys: Vec<LocalId> = self
            .roots
            .keys()
            .chain(other.roots.keys())
            .copied()
            .collect();
        keys.sort_unstable();
        keys.dedup();

        for local in keys {
            let left = self.roots.get(&local).cloned();
            let right = other.roots.get(&local).cloned();
            let mut merged = match (left, right) {
                (Some(l), Some(r)) => {
                    let mut m = l;
                    m.join(&r);
                    m
                }
                (Some(l), None) => l,
                (None, Some(r)) => r,
                (None, None) => continue,
            };
            self.roots.insert(local, merged);
        }
    }
}

// ============================================================================
// R2.3 — BorrowState (projection-aware)
// ============================================================================

/// Abstract borrow state of a canonical Place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorrowState {
    NotBorrowed,
    Shared,
    Mutable,
    /// AMEND-C: representation/propagation only. This value never implies an
    /// NLL "this borrow expired here" decision.
    Expired,
}

impl Default for BorrowState {
    fn default() -> Self {
        BorrowState::NotBorrowed
    }
}

/// Join of two leaf borrow-state values.
///
/// `NotBorrowed` and `Expired` act as the identity ("no active borrow" on that
/// path); a `Shared`/`Mutable` mix resolves conservatively to `Mutable`. This
/// is a finite-height join-semilattice (termination, R2.1). Note: joining to
/// the more restrictive kind is a REPRESENTATIONAL choice, not a legality
/// verdict (AMEND-C / AMEND-D).
fn join_borrow(a: BorrowState, b: BorrowState) -> BorrowState {
    if a == b {
        return a;
    }
    match (a, b) {
        (BorrowState::NotBorrowed, x) | (x, BorrowState::NotBorrowed) => x,
        (BorrowState::Expired, x) | (x, BorrowState::Expired) => x,
        _ => BorrowState::Mutable,
    }
}

/// Projection-aware borrow-state tree. Per AMEND-B, the canonical identity is
/// the Place (local + projection path): `s.field_a -> Shared` and
/// `s.field_b -> Mutable` are tracked independently and never collapse into a
/// single state of `s`. The root's `state` answers only the root place itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorrowNode {
    pub state: BorrowState,
    pub children: HashMap<Projection, BorrowNode>,
}

impl BorrowNode {
    pub fn new(state: BorrowState) -> Self {
        Self {
            state,
            children: HashMap::new(),
        }
    }

    pub fn get(&self, proj: &[Projection]) -> BorrowState {
        if proj.is_empty() {
            return self.state;
        }
        if let Some(child) = self.children.get(&proj[0]) {
            child.get(&proj[1..])
        } else {
            self.state
        }
    }

    pub fn set(&mut self, proj: &[Projection], state: BorrowState) {
        if proj.is_empty() {
            self.state = state;
            self.children.clear();
            return;
        }
        let child = self
            .children
            .entry(proj[0].clone())
            .or_insert_with(|| BorrowNode::new(self.state));
        child.set(&proj[1..], state);
    }

    /// Deep, projection-aware join (AMEND-B). Fields joined independently; a
    /// global per-root collapse never happens.
    pub fn join(&mut self, other: &Self) {
        let self_default = self.state;
        let other_default = other.state;
        self.state = join_borrow(self_default, other_default);

        let mut keys: Vec<Projection> = Vec::new();
        for key in self.children.keys() {
            keys.push(key.clone());
        }
        for key in other.children.keys() {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }

        for key in keys {
            let left = self.children.get(&key).cloned();
            let right = other.children.get(&key).cloned();
            let mut merged = match (left, right) {
                (Some(l), Some(r)) => {
                    let mut m = l;
                    m.join(&r);
                    m
                }
                (Some(l), None) => {
                    let mut m = l;
                    let mut implicit = BorrowNode::new(other_default);
                    m.join(&implicit);
                    m
                }
                (None, Some(r)) => {
                    let mut m = r;
                    let mut implicit = BorrowNode::new(self_default);
                    m.join(&implicit);
                    m
                }
                (None, None) => continue,
            };
            self.children.insert(key, merged);
        }
    }
}

/// Canonical Place → `BorrowNode`, rooted at the root local.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BorrowStateMap {
    roots: HashMap<LocalId, BorrowNode>,
}

impl BorrowStateMap {
    pub fn new() -> Self {
        Self {
            roots: HashMap::new(),
        }
    }

    pub fn get(&self, place: &Place) -> BorrowState {
        match place {
            Place::Local { local, projection } => self
                .roots
                .get(local)
                .map(|node| node.get(projection))
                .unwrap_or(BorrowState::NotBorrowed),
        }
    }

    pub fn set(&mut self, place: &Place, state: BorrowState) {
        match place {
            Place::Local { local, projection } => {
                let root = self
                    .roots
                    .entry(*local)
                    .or_insert_with(|| BorrowNode::new(BorrowState::NotBorrowed));
                root.set(projection, state);
            }
        }
    }

    pub fn join(&mut self, other: &Self) {
        let mut keys: Vec<LocalId> = self
            .roots
            .keys()
            .chain(other.roots.keys())
            .copied()
            .collect();
        keys.sort_unstable();
        keys.dedup();

        for local in keys {
            let left = self.roots.get(&local).cloned();
            let right = other.roots.get(&local).cloned();
            let mut merged = match (left, right) {
                (Some(l), Some(r)) => {
                    let mut m = l;
                    m.join(&r);
                    m
                }
                (Some(l), None) => l,
                (None, Some(r)) => r,
                (None, None) => continue,
            };
            self.roots.insert(local, merged);
        }
    }
}

// ============================================================================
// OwnershipState + OwnershipAnalysis (an *example* concrete analysis driving
// the generic engine in mir.rs — infrastructure only, see AMEND-D).
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipState {
    pub places: PlaceStateMap,
    pub borrows: BorrowStateMap,
}

impl Default for OwnershipState {
    fn default() -> Self {
        Self {
            places: PlaceStateMap::new(),
            borrows: BorrowStateMap::new(),
        }
    }
}

pub struct OwnershipAnalysis;

impl OwnershipAnalysis {
    /// Mark a `Move` operand's place as moved; `Copy`/`Constant` leave state.
    fn apply_operand(&self, state: &mut OwnershipState, op: &Operand) {
        if let Operand::Move(_, place) = op {
            state.places.set(place, PlaceState::Moved);
        }
    }

    fn apply_operands(&self, state: &mut OwnershipState, ops: &[Operand]) {
        for op in ops {
            self.apply_operand(state, op);
        }
    }

    fn apply_rvalue(&self, state: &mut OwnershipState, rv: &Rvalue) {
        match rv {
            Rvalue::Use(_, op) => self.apply_operand(state, op),
            Rvalue::Borrow(_, kind, place) => {
                let bs = match kind {
                    BorrowKind::Shared => BorrowState::Shared,
                    BorrowKind::Mutable => BorrowState::Mutable,
                };
                state.borrows.set(place, bs);
            }
            Rvalue::BinaryOp(_, _, a, b) => {
                self.apply_operand(state, a);
                self.apply_operand(state, b);
            }
            Rvalue::UnaryOp(_, _, a) => self.apply_operand(state, a),
            Rvalue::Cast(_, a, _) => self.apply_operand(state, a),
            Rvalue::FieldAccess { object, .. } => self.apply_operand(state, object),
            Rvalue::StructConstruct { fields, .. } => {
                for (_, op) in fields {
                    self.apply_operand(state, op);
                }
            }
            Rvalue::Dereference(..) => {}
            Rvalue::VirtualCall { args, .. } => self.apply_operands(state, args),
        }
    }
}

impl DataflowAnalysis for OwnershipAnalysis {
    type State = OwnershipState;

    fn init(&self) -> Self::State {
        OwnershipState::default()
    }

    fn transfer(&self, state: &mut Self::State, instr: &Instruction) {
        match instr {
            Instruction::Assign(dest, rvalue) => {
                state.places.set(dest, PlaceState::Init);
                self.apply_rvalue(state, rvalue);
            }
            Instruction::Drop(place, _) => {
                // AMEND-C: purely representational propagation of an explicit
                // MIR drop event. No NLL lifetime/legality decision is made.
                state.places.set(place, PlaceState::Dropped);
                state.borrows.set(place, BorrowState::Expired);
            }
            // StorageLive / StorageDead: intentionally no-op. Acting on them
            // would be lifetime (NLL-flavoured) reasoning — out of P1-B scope.
            _ => {}
        }
    }

    fn transfer_terminator(&self, state: &mut Self::State, term: &Terminator) {
        match term {
            Terminator::Call { func, args, .. } => {
                self.apply_operand(state, func);
                self.apply_operands(state, args);
            }
            Terminator::Return { value: Some(op) } => self.apply_operand(state, op),
            Terminator::Throw { value, .. } => self.apply_operand(state, value),
            Terminator::TailCall { func, args, .. } => {
                self.apply_operand(state, func);
                self.apply_operands(state, args);
            }
            Terminator::SwitchInt { discr, .. } => self.apply_operand(state, discr),
            Terminator::Yield { value, .. } => self.apply_operand(state, value),
            Terminator::InlineAsm { operands, .. } => {
                for op in operands {
                    match op {
                        InlineAsmOperand::In { value, .. } => self.apply_operand(state, value),
                        InlineAsmOperand::InOut { in_value, .. } => {
                            self.apply_operand(state, in_value);
                        }
                        InlineAsmOperand::Out { place: Some(p), .. } => {
                            state.places.set(p, PlaceState::Init);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn join(&self, state1: &Self::State, state2: &Self::State) -> Self::State {
        let mut result = state1.clone();
        result.places.join(&state2.places);
        result.borrows.join(&state2.borrows);
        result
    }
}

// ============================================================================
// P1-C — GateStateSnapshot (read-only projection for the OwnershipGate)
// ============================================================================
//
// AMEND-D / P1-C contract §1.1: this is the ONLY type the OwnershipGate is
// allowed to receive from the dataflow module. It is a plain VALUE — a flat
// projection of the analysis states over the canonical Places that the
// shipping MIR names. There is no solver handle, no node handle and no way to
// feed state back into the engine; the dataflow module still never references
// `ownership_gate` (I1) and the Gate consumes this value strictly as derived
// evidence, never for the verdict (I6).

/// 1:1 mirror of [`PlaceState`] (contract P1-C §1.1): the projection of a
/// canonical Place's abstract place-state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    Uninit,
    Init,
    Moved,
    PartiallyMoved,
    Dropped,
}

impl From<PlaceState> for PlaceKind {
    fn from(state: PlaceState) -> Self {
        match state {
            PlaceState::Uninit => PlaceKind::Uninit,
            PlaceState::Init => PlaceKind::Init,
            PlaceState::Moved => PlaceKind::Moved,
            PlaceState::PartiallyMoved => PlaceKind::PartiallyMoved,
            PlaceState::Dropped => PlaceKind::Dropped,
        }
    }
}

/// 1:1 mirror of [`BorrowState`] (contract P1-C §1.1). `Expired` remains a
/// REPRESENTATION-only phase (AMEND-C): carrying it in the snapshot implies no
/// NLL legality decision anywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorrowPhase {
    NotBorrowed,
    Shared,
    Mutable,
    Expired,
}

impl From<BorrowState> for BorrowPhase {
    fn from(state: BorrowState) -> Self {
        match state {
            BorrowState::NotBorrowed => BorrowPhase::NotBorrowed,
            BorrowState::Shared => BorrowPhase::Shared,
            BorrowState::Mutable => BorrowPhase::Mutable,
            BorrowState::Expired => BorrowPhase::Expired,
        }
    }
}

/// One canonical Place → PlaceKind row. `kind` is a lossless mirror of the
/// analysis state (contract P1-C §1.1): full move, partial move, reinit and
/// drop all map 1:1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceFact {
    pub place: Place,
    pub kind: PlaceKind,
}

/// One canonical Place → borrow row. `borrow_kind` is `Some` exactly when the
/// phase is an ACTIVE borrow (`Shared`/`Mutable`), derived from the same state
/// as `phase` (single source of truth, so the pair is consistent by
/// construction). `None` for `NotBorrowed`/`Expired`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorrowFactRow {
    pub place: Place,
    pub borrow_kind: Option<BorrowKind>,
    pub phase: BorrowPhase,
}

/// P1-C read-only snapshot: the flat projection the OwnershipGate may consume
/// as derived evidence. NEVER an authority; see the section header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateStateSnapshot {
    pub places: Vec<PlaceFact>,
    pub borrows: Vec<BorrowFactRow>,
}

/// Collect every canonical Place that the shipping MIR names: instruction
/// destinations, operand/borrow/drop places, terminator operands and the
/// execution records (`borrows` / `move_records`). This is exactly the
/// evidence universe the Gate already reasons about (one-MIR identity, I2).
fn collect_mir_places(func: &MirFunction) -> Vec<Place> {
    fn operand_places(op: &Operand) -> Vec<Place> {
        match op {
            Operand::Move(_, p) | Operand::Copy(_, p) => vec![p.clone()],
            Operand::Constant(..) => Vec::new(),
        }
    }

    fn rvalue_places(rv: &Rvalue) -> Vec<Place> {
        match rv {
            Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                operand_places(op)
            }
            Rvalue::Borrow(_, _, p) => vec![p.clone()],
            Rvalue::BinaryOp(_, _, a, b) => {
                let mut ps = operand_places(a);
                ps.extend(operand_places(b));
                ps
            }
            Rvalue::FieldAccess { object, .. } => operand_places(object),
            Rvalue::StructConstruct { fields, .. } => fields
                .iter()
                .flat_map(|(_, op)| operand_places(op))
                .collect(),
            Rvalue::Dereference(..) => Vec::new(),
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                let mut ps = vec![receiver.clone(), vtable.clone()];
                for a in args {
                    ps.extend(operand_places(a));
                }
                ps
            }
        }
    }

    let mut places: Vec<Place> = Vec::new();
    let mut push = |p: Place| {
        if !places.contains(&p) {
            places.push(p);
        }
    };

    for block in &func.blocks {
        for instr in &block.instructions {
            match instr {
                Instruction::Assign(dest, rv) => {
                    push(dest.clone());
                    for p in rvalue_places(rv) {
                        push(p);
                    }
                }
                Instruction::Drop(p, _) => push(p.clone()),
                _ => {}
            }
        }
        match &block.terminator {
            Terminator::Call {
                func,
                args,
                destination: Some((place, _)),
                ..
            } => {
                push(place.clone());
                for p in operand_places(func) {
                    push(p);
                }
                for op in args {
                    for p in operand_places(op) {
                        push(p);
                    }
                }
            }
            Terminator::Call { func, args, .. } => {
                for p in operand_places(func) {
                    push(p);
                }
                for op in args {
                    for p in operand_places(op) {
                        push(p);
                    }
                }
            }
            Terminator::Return { value: Some(op) } => {
                for p in operand_places(op) {
                    push(p);
                }
            }
            Terminator::Throw { value, .. } => {
                for p in operand_places(value) {
                    push(p);
                }
            }
            Terminator::DropAndContinue(p, _) => push(p.clone()),
            Terminator::TailCall { func, args, .. } => {
                for p in operand_places(func) {
                    push(p);
                }
                for op in args {
                    for p in operand_places(op) {
                        push(p);
                    }
                }
            }
            Terminator::SwitchInt { discr, .. } => {
                for p in operand_places(discr) {
                    push(p);
                }
            }
            Terminator::Yield { value, .. } => {
                for p in operand_places(value) {
                    push(p);
                }
            }
            Terminator::InlineAsm { operands, .. } => {
                for op in operands {
                    match op {
                        InlineAsmOperand::In { value, .. } => {
                            for p in operand_places(value) {
                                push(p);
                            }
                        }
                        InlineAsmOperand::InOut {
                            in_value,
                            out_place,
                            ..
                        } => {
                            for p in operand_places(in_value) {
                                push(p);
                            }
                            if let Some(p) = out_place {
                                push(p.clone());
                            }
                        }
                        InlineAsmOperand::Out { place: Some(p), .. } => push(p.clone()),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    for bd in &func.borrows {
        push(bd.place.clone());
    }
    for mr in &func.move_records {
        push(mr.place.clone());
    }
    places
}

impl GateStateSnapshot {
    /// Build the snapshot from the VERY MIR slice the OwnershipGate validates
    /// (one-MIR identity, I2). For each function the fixpoint states of every
    /// basic block are joined under the lattice into a single function-level
    /// "may" summary, then the canonical Places of the shipping MIR (see
    /// [`collect_mir_places`]) are projected to [`PlaceKind`] / [`BorrowPhase`]
    /// rows.
    ///
    /// This function is the ONLY constructor the Gate may call (contract P1-C
    /// §1.1, D1). It exposes no engine handle and changes no engine state
    /// (I3/I4). It terminates because the underlying fixpoint terminates under
    /// the finite-height lattice (I7, R2.1).
    pub fn from_mir(mir_functions: &[MirFunction]) -> GateStateSnapshot {
        let mut snapshot = GateStateSnapshot::default();
        let analysis = OwnershipAnalysis;
        for func in mir_functions {
            let cfg: ControlFlowGraph = func.build_cfg();
            let states = DataflowSolver::new(OwnershipAnalysis).solve(func, &cfg);

            // Function-level "may" summary: lattice JOIN over every block's IN
            // fixpoint AND its OUT (transfer applied to that fixpoint). Joining
            // INs alone would miss the effects of exit/single blocks that have
            // no successor to receive their state.
            let mut summary = analysis.init();
            for st in &states {
                summary = analysis.join(&summary, st);
            }
            for (idx, st) in states.iter().enumerate() {
                let mut out = st.clone();
                for instr in &func.blocks[idx].instructions {
                    analysis.transfer(&mut out, instr);
                }
                analysis.transfer_terminator(&mut out, &func.blocks[idx].terminator);
                summary = analysis.join(&summary, &out);
            }

            for place in collect_mir_places(func) {
                let phase = BorrowPhase::from(summary.borrows.get(&place));
                let borrow_kind = match phase {
                    BorrowPhase::Shared => Some(BorrowKind::Shared),
                    BorrowPhase::Mutable => Some(BorrowKind::Mutable),
                    BorrowPhase::NotBorrowed | BorrowPhase::Expired => None,
                };
                snapshot.places.push(PlaceFact {
                    kind: PlaceKind::from(summary.places.get(&place)),
                    place: place.clone(),
                });
                snapshot.borrows.push(BorrowFactRow {
                    place,
                    borrow_kind,
                    phase,
                });
            }
        }
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{Constant, ControlFlowGraph, DataflowSolver, MirFunction, Terminator};
    use crate::semantic_arena::TypeId;

    fn ty0() -> TypeId {
        TypeId(0)
    }

    // ----------------------------------------------------------------------
    // R2.2 — projection-aware PlaceState
    // ----------------------------------------------------------------------

    #[test]
    fn test_partial_move_preserved_simultaneously() {
        let mut map = PlaceStateMap::new();
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        let field_a = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };
        let field_b = Place::Local {
            local: 1,
            projection: vec![Projection::Field(1)],
        };

        map.set(&root, PlaceState::Init);
        assert_eq!(map.get(&root), PlaceState::Init);
        assert_eq!(map.get(&field_a), PlaceState::Init);
        assert_eq!(map.get(&field_b), PlaceState::Init);

        map.set(&field_a, PlaceState::Moved);

        // The full contract invariant: all three live simultaneously.
        assert_eq!(map.get(&root), PlaceState::PartiallyMoved);
        assert_eq!(map.get(&field_a), PlaceState::Moved);
        assert_eq!(map.get(&field_b), PlaceState::Init);
    }

    #[test]
    fn test_whole_place_move_is_whole() {
        let mut map = PlaceStateMap::new();
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        let field_a = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };

        map.set(&root, PlaceState::Moved);
        assert_eq!(map.get(&root), PlaceState::Moved);
        // A whole move moves the entire subtree (no residual Init fields).
        assert_eq!(map.get(&field_a), PlaceState::Moved);
    }

    #[test]
    fn test_projection_set_adds_to_inherited() {
        let mut map = PlaceStateMap::new();
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        let field_a = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };

        map.set(&root, PlaceState::Init);
        map.set(&field_a, PlaceState::Moved);
        assert_eq!(map.get(&root), PlaceState::PartiallyMoved);
        assert_eq!(map.get(&field_a), PlaceState::Moved);

        // Whole-place overwrite resets everything (fresh write).
        map.set(&root, PlaceState::Init);
        assert_eq!(map.get(&root), PlaceState::Init);
        assert_eq!(map.get(&field_a), PlaceState::Init);
    }

    #[test]
    fn test_projection_join_keeps_per_field_state() {
        let mut left = PlaceStateMap::new();
        let mut right = PlaceStateMap::new();
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        let field_a = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };
        let field_b = Place::Local {
            local: 1,
            projection: vec![Projection::Field(1)],
        };

        left.set(&root, PlaceState::Init);
        left.set(&field_a, PlaceState::Moved); // left: {root PM, a Moved, b Init}

        right.set(&root, PlaceState::Init);
        right.set(&field_b, PlaceState::Moved); // right: {root PM, a Init, b Moved}

        left.join(&right);

        // Deep per-projection merge: a & b each joined independently.
        assert_eq!(left.get(&field_a), PlaceState::PartiallyMoved);
        assert_eq!(left.get(&field_b), PlaceState::PartiallyMoved);
        assert_eq!(left.get(&root), PlaceState::PartiallyMoved);
    }

    // ----------------------------------------------------------------------
    // R2.3 — projection-aware BorrowState (representation/propagation only)
    // ----------------------------------------------------------------------

    #[test]
    fn test_borrow_transitions_no_gate_channel() {
        // Independent transition tests. The analysis result is a BORROW-STATE
        // MAP only — there is no rejection/verdict type to even receive, so no
        // Gate rejection can be produced here (AMEND-D).
        let field_a = Place::Local {
            local: 2,
            projection: vec![Projection::Field(0)],
        };

        let mut shared = BorrowStateMap::new();
        shared.set(&field_a, BorrowState::NotBorrowed);
        shared.set(&field_a, BorrowState::Shared);
        assert_eq!(shared.get(&field_a), BorrowState::Shared);

        let mut mutable = BorrowStateMap::new();
        mutable.set(&field_a, BorrowState::NotBorrowed);
        mutable.set(&field_a, BorrowState::Mutable);
        assert_eq!(mutable.get(&field_a), BorrowState::Mutable);

        let mut exp_shared = BorrowStateMap::new();
        exp_shared.set(&field_a, BorrowState::Shared);
        exp_shared.set(&field_a, BorrowState::Expired);
        assert_eq!(exp_shared.get(&field_a), BorrowState::Expired);

        let mut exp_mutable = BorrowStateMap::new();
        exp_mutable.set(&field_a, BorrowState::Mutable);
        exp_mutable.set(&field_a, BorrowState::Expired);
        assert_eq!(exp_mutable.get(&field_a), BorrowState::Expired);
    }

    #[test]
    fn test_borrow_state_per_projection_not_collapsed() {
        let mut map = BorrowStateMap::new();
        let root = Place::Local {
            local: 2,
            projection: vec![],
        };
        let field_a = Place::Local {
            local: 2,
            projection: vec![Projection::Field(0)],
        };
        let field_b = Place::Local {
            local: 2,
            projection: vec![Projection::Field(1)],
        };

        assert_eq!(map.get(&root), BorrowState::NotBorrowed);

        map.set(&field_a, BorrowState::Shared);
        assert_eq!(map.get(&field_a), BorrowState::Shared);
        assert_eq!(map.get(&field_b), BorrowState::NotBorrowed);

        map.set(&field_a, BorrowState::Shared);
        map.set(&field_b, BorrowState::Mutable);
        // AMEND-B: no collapse to a single state of `s`.
        assert_eq!(map.get(&field_a), BorrowState::Shared);
        assert_eq!(map.get(&field_b), BorrowState::Mutable);
        assert_eq!(map.get(&root), BorrowState::NotBorrowed);
    }

    #[test]
    fn test_mir_borrow_then_drop_propagation_only() {
        // Drive the example analysis through the generic engine. This proves
        // transfer + terminator wiring, and that storage of states is the ONLY
        // output (no verdict anywhere).
        let mut st = OwnershipState::default();
        let s = Place::Local {
            local: 1,
            projection: vec![],
        };
        let r = Place::Local {
            local: 2,
            projection: vec![],
        };
        let analysis = OwnershipAnalysis;

        analysis.transfer(
            &mut st,
            &Instruction::Assign(
                s.clone(),
                Rvalue::Borrow(ty0(), BorrowKind::Shared, r.clone()),
            ),
        );
        assert_eq!(st.borrows.get(&r), BorrowState::Shared);

        analysis.transfer(
            &mut st,
            &Instruction::Drop(r.clone(), crate::mir::DROP_ID_UNASSIGNED),
        );
        assert_eq!(st.borrows.get(&r), BorrowState::Expired);
        assert_eq!(st.places.get(&r), PlaceState::Dropped);
    }

    // ----------------------------------------------------------------------
    // R2.1 — generic CFG forward dataflow on a diamond
    // ----------------------------------------------------------------------

    fn build_diamond() -> (MirFunction, ControlFlowGraph) {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block(); // A
        let b1 = mir.add_block(); // B
        let b2 = mir.add_block(); // C
        let b3 = mir.add_block(); // D

        let mut cfg = ControlFlowGraph::new(4);
        cfg.add_edge(b0, b1);
        cfg.add_edge(b0, b2);
        cfg.add_edge(b1, b3);
        cfg.add_edge(b2, b3);

        // A: root = 0 (init)
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            root.clone(),
            Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(0))),
        ));
        mir.block_mut(b0).terminator = Terminator::Goto(b1);

        // B: move root
        let dest = Place::Local {
            local: 2,
            projection: vec![],
        };
        mir.block_mut(b1).push_instruction(Instruction::Assign(
            dest.clone(),
            Rvalue::Use(ty0(), Operand::Move(ty0(), root.clone())),
        ));
        mir.block_mut(b1).terminator = Terminator::Goto(b3);

        // C: reads root (copy), no move
        mir.block_mut(b2).push_instruction(Instruction::Assign(
            Place::Local {
                local: 3,
                projection: vec![],
            },
            Rvalue::Use(ty0(), Operand::Copy(ty0(), root.clone())),
        ));
        mir.block_mut(b2).terminator = Terminator::Goto(b3);

        mir.block_mut(b3).terminator = Terminator::Return { value: None };

        (mir, cfg)
    }

    #[test]
    fn test_cfg_diamond_join_fixpoint() {
        let (mir, cfg) = build_diamond();
        let solver = DataflowSolver::new(OwnershipAnalysis);
        let states = solver.solve(&mir, &cfg);

        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        // B moves root, C keeps it Init → D joins to PartiallyMoved.
        // states[n] is the IN state of block n (the join fixpoint value).
        assert_eq!(states[1].places.get(&root), PlaceState::Init);
        assert_eq!(states[3].places.get(&root), PlaceState::PartiallyMoved);
    }

    #[test]
    fn test_cfg_diamond_fixpoint_is_stable() {
        // Re-running the solver from scratch must produce the SAME fixpoint:
        // deterministic join → stable fixed point under lattice ordering.
        let (mir, cfg) = build_diamond();
        let solver = DataflowSolver::new(OwnershipAnalysis);
        let states1 = solver.solve(&mir, &cfg);
        let states2 = solver.solve(&mir, &cfg);
        assert_eq!(states1, states2);
    }

    #[test]
    fn test_worklist_terminates_on_loop() {
        // A back-edge CFG (loop) must still reach a fixed point: proves the
        // finite-height lattice + monotone join guarantee termination (R2.1).
        let mut mir = MirFunction::new();
        let head = mir.add_block(); // loop header
        let body = mir.add_block();
        let exit = mir.add_block();

        let mut cfg = ControlFlowGraph::new(3);
        cfg.add_edge(head, head); // self-loop
        cfg.add_edge(head, body);
        cfg.add_edge(body, head); // back-edge
        cfg.add_edge(body, exit);

        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        // head still init, body moves root → back-edge must re-converge.
        mir.block_mut(head).push_instruction(Instruction::Assign(
            root.clone(),
            Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(0))),
        ));
        mir.block_mut(head).terminator = Terminator::Goto(body);

        let dest = Place::Local {
            local: 2,
            projection: vec![],
        };
        mir.block_mut(body).push_instruction(Instruction::Assign(
            dest.clone(),
            Rvalue::Use(ty0(), Operand::Move(ty0(), root.clone())),
        ));
        mir.block_mut(body).terminator = Terminator::Goto(head);

        mir.block_mut(exit).terminator = Terminator::Return { value: None };

        let solver = DataflowSolver::new(OwnershipAnalysis);
        let states = solver.solve(&mir, &cfg);
        let states_again = solver.solve(&mir, &cfg);
        assert_eq!(states, states_again);
    }

    // ----------------------------------------------------------------------
    // P1-C — GateStateSnapshot (evidence E1–E5, E8; see contract §7)
    // ----------------------------------------------------------------------

    fn snapshot_kind(snap: &GateStateSnapshot, place: &Place) -> Option<PlaceKind> {
        snap.places
            .iter()
            .find(|f| f.place == *place)
            .map(|f| f.kind)
    }

    fn snapshot_phase(snap: &GateStateSnapshot, place: &Place) -> Option<BorrowPhase> {
        snap.borrows
            .iter()
            .find(|f| f.place == *place)
            .map(|f| f.phase)
    }

    /// `whole == true`: move the WHOLE place; `false`: move only `s.field_a`
    /// then explicitly re-initialize `s.field_b` (names both projections).
    fn build_move_mir(whole: bool) -> MirFunction {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let s = Place::Local {
            local: 1,
            projection: vec![],
        };
        let dest = Place::Local {
            local: 2,
            projection: vec![],
        };
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            s.clone(),
            Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(0))),
        ));
        if whole {
            mir.block_mut(b0).push_instruction(Instruction::Assign(
                dest.clone(),
                Rvalue::Use(ty0(), Operand::Move(ty0(), s.clone())),
            ));
            // Name both projections so the snapshot carries their rows (copies
            // do not change state): a whole move must leave NO Init rows.
            let fa = Place::Local {
                local: 1,
                projection: vec![Projection::Field(0)],
            };
            let fb = Place::Local {
                local: 1,
                projection: vec![Projection::Field(1)],
            };
            mir.block_mut(b0).push_instruction(Instruction::Assign(
                Place::Local {
                    local: 3,
                    projection: vec![],
                },
                Rvalue::Use(ty0(), Operand::Copy(ty0(), fa.clone())),
            ));
            mir.block_mut(b0).push_instruction(Instruction::Assign(
                Place::Local {
                    local: 4,
                    projection: vec![],
                },
                Rvalue::Use(ty0(), Operand::Copy(ty0(), fb.clone())),
            ));
        } else {
            let fa = Place::Local {
                local: 1,
                projection: vec![Projection::Field(0)],
            };
            mir.block_mut(b0).push_instruction(Instruction::Assign(
                dest.clone(),
                Rvalue::Use(ty0(), Operand::Move(ty0(), fa.clone())),
            ));
            let fb = Place::Local {
                local: 1,
                projection: vec![Projection::Field(1)],
            };
            mir.block_mut(b0).push_instruction(Instruction::Assign(
                fb.clone(),
                Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(1))),
            ));
        }
        mir.block_mut(b0).terminator = Terminator::Return { value: None };
        mir
    }

    // E1 + E8: the diamond's may-summary is PartiallyMoved on the moved root,
    // and the snapshot build is deterministic (stable across two runs).
    #[test]
    fn e1_e8_snapshot_diamond_over_partial_move_and_is_stable() {
        let (mir, _cfg) = build_diamond();
        let snap1 = GateStateSnapshot::from_mir(&[mir.clone()]);
        let snap2 = GateStateSnapshot::from_mir(&[mir]);

        assert!(!snap1.places.is_empty(), "E1: snapshot must project places");
        let root = Place::Local {
            local: 1,
            projection: vec![],
        };
        assert_eq!(
            snapshot_kind(&snap1, &root),
            Some(PlaceKind::PartiallyMoved)
        );
        // E8: same MIR → identical snapshot (deterministic collection + fixpoint).
        assert_eq!(snap1, snap2);
    }

    // E2: partial move stays per-projection; a whole-place move irreversibly
    // moves the whole subtree (no residual Init fields).
    #[test]
    fn e2_snapshot_partial_vs_full_move_projection() {
        let s = Place::Local {
            local: 1,
            projection: vec![],
        };
        let fa = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };
        let fb = Place::Local {
            local: 1,
            projection: vec![Projection::Field(1)],
        };

        let partial = GateStateSnapshot::from_mir(&[build_move_mir(false)]);
        assert_eq!(snapshot_kind(&partial, &s), Some(PlaceKind::PartiallyMoved));
        assert_eq!(snapshot_kind(&partial, &fa), Some(PlaceKind::Moved));
        assert_eq!(snapshot_kind(&partial, &fb), Some(PlaceKind::Init));

        let whole = GateStateSnapshot::from_mir(&[build_move_mir(true)]);
        assert_eq!(snapshot_kind(&whole, &s), Some(PlaceKind::Moved));
        assert_eq!(snapshot_kind(&whole, &fa), Some(PlaceKind::Moved));
        assert_eq!(snapshot_kind(&whole, &fb), Some(PlaceKind::Moved));
    }

    // E3: a whole-place re-initialization after a partial move resets the
    // entire subtree in the snapshot (lossless reinit, no stale Moved).
    #[test]
    fn e3_snapshot_reinit_resets_subtree() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let s = Place::Local {
            local: 1,
            projection: vec![],
        };
        let dest = Place::Local {
            local: 2,
            projection: vec![],
        };
        let fa = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };

        mir.block_mut(b0).push_instruction(Instruction::Assign(
            s.clone(),
            Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(0))),
        ));
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            dest.clone(),
            Rvalue::Use(ty0(), Operand::Move(ty0(), fa.clone())),
        ));
        // Whole-place overwrite: the entire subtree is re-initialized.
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            s.clone(),
            Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(9))),
        ));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(snapshot_kind(&snap, &s), Some(PlaceKind::Init));
        assert_eq!(snapshot_kind(&snap, &fa), Some(PlaceKind::Init));
    }

    // E4: borrows stay per-projection in the snapshot (AMEND-B non-collapse).
    #[test]
    fn e4_snapshot_borrow_per_projection() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let r = Place::Local {
            local: 2,
            projection: vec![],
        };
        let r2 = Place::Local {
            local: 3,
            projection: vec![],
        };
        let fa = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };
        let fb = Place::Local {
            local: 1,
            projection: vec![Projection::Field(1)],
        };

        // Name the root `s` with a non-borrowing copy so its row exists.
        let s = Place::Local {
            local: 1,
            projection: vec![],
        };
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            Place::Local {
                local: 4,
                projection: vec![],
            },
            Rvalue::Use(ty0(), Operand::Copy(ty0(), s.clone())),
        ));
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            r.clone(),
            Rvalue::Borrow(ty0(), BorrowKind::Shared, fa.clone()),
        ));
        mir.block_mut(b0).push_instruction(Instruction::Assign(
            r2.clone(),
            Rvalue::Borrow(ty0(), BorrowKind::Mutable, fb.clone()),
        ));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        // s.field_a -> Shared, s.field_b -> Mutable, root stays NotBorrowed.
        assert_eq!(snapshot_phase(&snap, &fa), Some(BorrowPhase::Shared));
        assert_eq!(snapshot_phase(&snap, &fb), Some(BorrowPhase::Mutable));
        assert_eq!(snapshot_phase(&snap, &s), Some(BorrowPhase::NotBorrowed));
        let row_a = snap.borrows.iter().find(|r| r.place == fa).unwrap();
        assert_eq!(row_a.borrow_kind, Some(BorrowKind::Shared));
        let row_b = snap.borrows.iter().find(|r| r.place == fb).unwrap();
        assert_eq!(row_b.borrow_kind, Some(BorrowKind::Mutable));
    }

    // E5: an explicit Drop surfaces as Dropped place + Expired phase in the
    // SNAPSHOT ONLY — pure representation, no rejection channel here (AMEND-C).
    #[test]
    fn e5_snapshot_drop_expired_representation_only() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let r = Place::Local {
            local: 2,
            projection: vec![],
        };
        let fa = Place::Local {
            local: 1,
            projection: vec![Projection::Field(0)],
        };

        mir.block_mut(b0).push_instruction(Instruction::Assign(
            r.clone(),
            Rvalue::Borrow(ty0(), BorrowKind::Shared, fa.clone()),
        ));
        mir.block_mut(b0).push_instruction(Instruction::Drop(
            fa.clone(),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(snapshot_kind(&snap, &fa), Some(PlaceKind::Dropped));
        assert_eq!(snapshot_phase(&snap, &fa), Some(BorrowPhase::Expired));
        let row = snap.borrows.iter().find(|r| r.place == fa).unwrap();
        assert_eq!(row.borrow_kind, None, "Expired is not an active borrow");
        assert_eq!(row.phase, BorrowPhase::Expired);
    }

    // ----------------------------------------------------------------------
    // WP-D — partial move / re-initialisation / use-after-move state matrix
    // (AO-OWNERSHIP-PROGRAM-01 section 3.D). Every cell is a lattice-level
    // assertion; the verdict-level counterpart is OGA-UAM in the gate.
    // ----------------------------------------------------------------------

    fn wpd_place(local: usize, fields: &[usize]) -> Place {
        Place::Local {
            local,
            projection: fields
                .iter()
                .map(|f| Projection::Field(*f as u32))
                .collect(),
        }
    }

    fn wpd_assign(dest: Place, rv: Rvalue) -> Instruction {
        Instruction::Assign(dest, rv)
    }

    fn wpd_const(v: i64) -> Rvalue {
        Rvalue::Use(ty0(), Operand::Constant(ty0(), Constant::Int(v)))
    }

    fn wpd_move(src: Place) -> Rvalue {
        Rvalue::Use(ty0(), Operand::Move(ty0(), src))
    }

    fn wpd_copy(src: Place) -> Rvalue {
        Rvalue::Use(ty0(), Operand::Copy(ty0(), src))
    }

    /// D3 — re-initialising the *moved field itself* restores that projection to
    /// Init and clears the root's `PartiallyMoved` (lossless field re-init).
    #[test]
    fn wpd_d3_reinit_moved_field_restores_projection_and_root() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let s = wpd_place(1, &[]);
        let fa = wpd_place(1, &[0]);
        mir.block_mut(b0)
            .push_instruction(wpd_assign(s.clone(), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(fa.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(fa.clone(), wpd_const(7)));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(
            snapshot_kind(&snap, &fa),
            Some(PlaceKind::Init),
            "the re-initialised field is Init"
        );
        assert_eq!(
            snapshot_kind(&snap, &s),
            Some(PlaceKind::Init),
            "no field remains moved -> root is Init"
        );
    }

    /// D4 — moving *every* field leaves per-field `Moved` and no `Init` field.
    /// The root is the (conservative) join of its fields, i.e. `PartiallyMoved`;
    /// the lattice cannot distinguish "all fields moved" from "some fields
    /// moved", which is safe for the gate (both are non-usable as a whole).
    #[test]
    fn wpd_d4_move_all_fields_leaves_no_init_field() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let fa = wpd_place(1, &[0]);
        let fb = wpd_place(1, &[1]);
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(1, &[]), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(fa.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(3, &[]), wpd_move(fb.clone())));
        // Name both projections so the snapshot carries their rows (reads do not
        // change state).
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(4, &[]), wpd_copy(fa.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(5, &[]), wpd_copy(fb.clone())));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(snapshot_kind(&snap, &fa), Some(PlaceKind::Moved));
        assert_eq!(snapshot_kind(&snap, &fb), Some(PlaceKind::Moved));
        assert_eq!(
            snapshot_kind(&snap, &wpd_place(1, &[])),
            Some(PlaceKind::PartiallyMoved),
            "the root is the conservative join of its moved fields"
        );
    }

    /// D5 — a whole-place move followed by a whole-place re-init is fully
    /// reversible: the root returns to Init.
    #[test]
    fn wpd_d5_whole_move_then_whole_reinit_is_lossless() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let s = wpd_place(1, &[]);
        mir.block_mut(b0)
            .push_instruction(wpd_assign(s.clone(), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(s.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(s.clone(), wpd_const(9)));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(snapshot_kind(&snap, &s), Some(PlaceKind::Init));
    }

    /// D6 — a second move of the same place is idempotent at the lattice level:
    /// the place stays `Moved`. (The *legality* of the double move is the Gate's
    /// concern, not the lattice's.)
    #[test]
    fn wpd_d6_double_move_stays_moved() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let fa = wpd_place(1, &[0]);
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(1, &[]), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(fa.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(3, &[]), wpd_move(fa.clone())));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(snapshot_kind(&snap, &fa), Some(PlaceKind::Moved));
    }

    /// D7 — a *read* through `Copy` after a move must never revive the place.
    /// This is the lattice-level counterpart of OGA-UAM: the state stays Moved.
    #[test]
    fn wpd_d7_copy_read_after_move_does_not_revive() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let fa = wpd_place(1, &[0]);
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(1, &[]), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(fa.clone())));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(3, &[]), wpd_copy(fa.clone())));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(
            snapshot_kind(&snap, &fa),
            Some(PlaceKind::Moved),
            "a Copy read must not revive a moved place"
        );
        assert_eq!(
            snapshot_kind(&snap, &wpd_place(1, &[])),
            Some(PlaceKind::PartiallyMoved)
        );
    }

    /// D9 — dropping one field of a partially-moved struct marks *that* field
    /// Dropped, leaves the moved field Moved, and keeps the root PartiallyMoved.
    #[test]
    fn wpd_d9_drop_field_of_partially_moved_struct() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(1, &[]), wpd_const(0)));
        mir.block_mut(b0)
            .push_instruction(wpd_assign(wpd_place(2, &[]), wpd_move(wpd_place(1, &[0]))));
        mir.block_mut(b0).push_instruction(Instruction::Drop(
            wpd_place(1, &[1]),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        mir.block_mut(b0).terminator = Terminator::Return { value: None };

        let snap = GateStateSnapshot::from_mir(&[mir]);
        assert_eq!(
            snapshot_kind(&snap, &wpd_place(1, &[0])),
            Some(PlaceKind::Moved)
        );
        assert_eq!(
            snapshot_kind(&snap, &wpd_place(1, &[1])),
            Some(PlaceKind::Dropped)
        );
        assert_eq!(
            snapshot_kind(&snap, &wpd_place(1, &[])),
            Some(PlaceKind::PartiallyMoved)
        );
    }
}
