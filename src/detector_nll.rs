//! OGA-NLL R1 — Gate-owned storage-lifetime detector.
//!
//! Frozen contract: `docs/compiler/decisions/OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_PLAN_R0.md`
//!
//! # Authority model (contract §2)
//! A NEW [`DataflowAnalysis`] type defined HERE (a separate module, never an
//! edit to the frozen `dataflow.rs` engine). It consumes the shipping MIR:
//!   ```text
//!   Shipping MIR
//!       │
//!       ▼
//!   NllAnalysis (this module, union lattice fixpoint via DataflowSolver)
//!       │  live-storage set (StorageLive adds / StorageDead removes)
//!       │  borrow-alive pairs (var → target root local)
//!       │  StorageDead end-points
//!       ▼
//!   NllAnalysisResult (violations + coverage)  →  gate-owned OGA-NLL verdict
//!   ```
//! The legacy NLL stack (`nll.rs`, `region_inference.rs`, `polonius.rs`,
//! `borrow_check.rs`) is an oracle/advisory path ONLY. It is NEVER consulted
//! here (I4) and this module never references `ownership_gate` (I1).
//!
//! # Defect class (contract §1)
//! The SINGLE R1 defect: a borrow whose reference variable is READ (or created)
//! at a program point where the storage of its target root local is PROVABLY
//! dead — crossed the target's `StorageDead` end-point. This is storage-
//! lifetime evidence, NOT region inference (I3): `BorrowData.region` (stub `0`)
//! is OUT of R1 and never read here.
//!
//! AO-NLL-PARAM-STORAGE-01 narrows the E5 gap to what the MIR actually declares:
//! a target's storage lifetime may come from marker instructions OR from the
//! function signature (locals `0..param_count` are parameters, live for the whole
//! body). Only a target with NEITHER is an evidence gap.//!
//! # Soundness (contract §5 / E-series)
//! `live` is a may-set under a union (join) lattice: `L ∈ live` means "storage
//! may be live on some path", so `L ∉ live` at a program point means storage is
//! dead on EVERY path — a crossing report is PROVABLE counter-evidence, never a
//! fabricated Accept or violation. A local that carries NO storage marker
//! anywhere in the function has no declared storage lifetime (coverage rule
//! E5): its target is `uncovered` and the detector makes NO storage claim about
//! it — the gate reports the evidence gap (Unavailable) instead of a verdict.

use crate::mir::{
    ControlFlowGraph, DataflowAnalysis, DataflowSolver, InlineAsmOperand, Instruction, LocalId,
    Location, MirFunction, Operand, Rvalue, Terminator,
};

/// One definite storage-lifetime violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NllViolation {
    /// The reference variable that holds the borrow.
    pub var: LocalId,
    /// The borrowed target's root local whose storage lifetime ended.
    pub target: LocalId,
    /// The program point of the crossing/read.
    pub location: Location,
    /// `true` when the violation is a borrow created AFTER the target's
    /// `StorageDead` end-point; `false` when a read of the reference happened
    /// after the end-point.
    pub at_borrow_site: bool,
}

/// The full OGA-NLL gate surface over one function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NllAnalysisResult {
    /// Distinct (var → target-root) borrow variables seen as emitted
    /// `Assign(dest, Rvalue::Borrow(.., target))` in reachable blocks.
    pub borrow_variables_seen: usize,
    /// Borrow variables whose target root has a declared storage lifetime —
    /// a `StorageLive`/`StorageDead` end-point, or the function signature for a
    /// parameter local (AO-NLL-PARAM-STORAGE-01) — and are therefore checkable.
    pub covered_borrow_variables: usize,
    /// Borrow variables whose target root has NO declared storage lifetime
    /// (evidence gap — the gate must report Unavailable, never a fabricated
    /// verdict). Parameters are not in this set: their storage is declared.
    pub uncovered_borrow_variables: usize,
    /// `true` when the function has `BorrowData` records with no matching
    /// emitted borrow assignment (records cannot be bound to a reference
    /// variable — an evidence gap, never a verdict).
    pub emit_gap: bool,
    /// Distinct locals appearing in `StorageLive`/`StorageDead` markers.
    pub marked_locals: usize,
    /// Definite storage-lifetime violations (deterministic order).
    pub violations: Vec<NllViolation>,
}

/// The fixpoint state: live-storage set + borrow-alive (var → target) pairs.
/// Both components are sorted unique Vecs so `PartialEq` is the lattice
/// equality and the join is a monotone union (finite lattice; termination).
/// It must be `pub` because it is the public `DataflowAnalysis::State`; its
/// fields stay private so no caller can fabricate a state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NllState {
    /// Locals whose storage MAY be live (sorted unique).
    live: Vec<LocalId>,
    /// (reference var, borrowed target root) pairs — borrow-alive set.
    borrow_pairs: Vec<(LocalId, LocalId)>,
}

impl Default for NllState {
    fn default() -> Self {
        NllState {
            live: Vec::new(),
            borrow_pairs: Vec::new(),
        }
    }
}

fn set_insert(v: &mut Vec<LocalId>, x: LocalId) {
    match v.binary_search(&x) {
        Ok(_) => {}
        Err(pos) => v.insert(pos, x),
    }
}

fn set_remove(v: &mut Vec<LocalId>, x: LocalId) {
    if let Ok(pos) = v.binary_search(&x) {
        v.remove(pos);
    }
}

fn kill_var(pairs: &mut Vec<(LocalId, LocalId)>, var: LocalId) {
    pairs.retain(|(v, _)| *v != var);
}

fn pair_insert(pairs: &mut Vec<(LocalId, LocalId)>, p: (LocalId, LocalId)) {
    match pairs.binary_search(&p) {
        Ok(_) => {}
        Err(pos) => pairs.insert(pos, p),
    }
}

/// Sorted-set union (the lattice join's core).
fn union_sorted(a: &[LocalId], b: &[LocalId]) -> Vec<LocalId> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] < b[j] {
            out.push(a[i]);
            i += 1;
        } else if b[j] < a[i] {
            out.push(b[j]);
            j += 1;
        } else {
            out.push(a[i]);
            i += 1;
            j += 1;
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

/// Every reference-variable root local read by an `Rvalue` (as read points).
fn rvalue_read_locals(rv: &Rvalue) -> Vec<LocalId> {
    let mut out = Vec::new();
    match rv {
        Rvalue::Borrow(..) => {} // the borrow-creation crossing is handled at the site
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
            if let Some(l) = operand_local(op) {
                out.push(l);
            }
        }
        Rvalue::BinaryOp(_, _, l, r) => {
            if let Some(l) = operand_local(l) {
                out.push(l);
            }
            if let Some(l) = operand_local(r) {
                out.push(l);
            }
        }
        Rvalue::FieldAccess { object, .. } => {
            if let Some(l) = operand_local(object) {
                out.push(l);
            }
        }
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields {
                if let Some(l) = operand_local(op) {
                    out.push(l);
                }
            }
        }
        Rvalue::Dereference(_, place) => out.push(place.local()),
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            out.push(receiver.local());
            out.push(vtable.local());
            for op in args {
                if let Some(l) = operand_local(op) {
                    out.push(l);
                }
            }
        }
    }
    out
}

fn operand_local(op: &Operand) -> Option<LocalId> {
    match op {
        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.local()),
        Operand::Constant(..) => None,
    }
}

/// The stepping hook. `marked` is the function's storage-marker surface: a
/// violation is only admitted when the crossing target has a declared storage
/// lifetime (E5) — otherwise the local's lifetime is unknown and NO storage
/// claim is made.
fn apply_instruction(
    state: &mut NllState,
    instr: &Instruction,
    marked: &[LocalId],
    sink: &mut Vec<NllViolation>,
    at: Location,
) {
    match instr {
        Instruction::StorageLive(l) => set_insert(&mut state.live, *l),
        Instruction::StorageDead(l) => set_remove(&mut state.live, *l),
        Instruction::Assign(dest, rvalue) => {
            if let Rvalue::Borrow(_, _, target) = rvalue {
                if is_marked(marked, target.local()) && !state.live.contains(&target.local()) {
                    sink.push(NllViolation {
                        var: dest.local(),
                        target: target.local(),
                        location: at,
                        at_borrow_site: true,
                    });
                }
            }
            for l in rvalue_read_locals(rvalue) {
                check_read(state, marked, l, at, false, sink);
            }
            // The write itself: dest no longer holds its previous value (a
            // borrow variable is killed/re-bound), then a fresh borrow pair
            // (if any) is registered.
            kill_var(&mut state.borrow_pairs, dest.local());
            if let Rvalue::Borrow(_, _, target) = rvalue {
                pair_insert(&mut state.borrow_pairs, (dest.local(), target.local()));
            }
        }
        Instruction::Drop(_, _) => {
            // DROP is OUT of R1 (contract §9): Drop / DropAndContinue convey no
            // DROP-storage semantics here and grant no DROP anywhere.
        }
    }
}

fn is_marked(marked: &[LocalId], target: LocalId) -> bool {
    marked.binary_search(&target).is_ok()
}

/// A read of `var` crosses the target's end-point when BOTH the target has a
/// declared storage lifetime (marked) and it is not live (definitely dead on
/// every path). Sound: no claim from the static absence of markers.
fn check_read(
    state: &NllState,
    marked: &[LocalId],
    var: LocalId,
    at: Location,
    at_borrow_site: bool,
    sink: &mut Vec<NllViolation>,
) {
    for (v, target) in &state.borrow_pairs {
        if *v == var && is_marked(marked, *target) && !state.live.contains(target) {
            sink.push(NllViolation {
                var,
                target: *target,
                location: at,
                at_borrow_site,
            });
        }
    }
}

/// Reference-variable reads performed by a block terminator.
pub fn terminator_read_locals(term: &Terminator) -> Vec<LocalId> {
    let mut out = Vec::new();
    match term {
        Terminator::Call { func, args, .. } => {
            if let Some(l) = operand_local(func) {
                out.push(l);
            }
            for op in args {
                if let Some(l) = operand_local(op) {
                    out.push(l);
                }
            }
        }
        Terminator::Return { value: Some(op) } => {
            if let Some(l) = operand_local(op) {
                out.push(l);
            }
        }
        Terminator::Throw { value, .. } => {
            if let Some(l) = operand_local(value) {
                out.push(l);
            }
        }
        Terminator::TailCall { func, args, .. } => {
            if let Some(l) = operand_local(func) {
                out.push(l);
            }
            for op in args {
                if let Some(l) = operand_local(op) {
                    out.push(l);
                }
            }
        }
        Terminator::SwitchInt { discr, .. } => {
            if let Some(l) = operand_local(discr) {
                out.push(l);
            }
        }
        Terminator::Yield { value, .. } => {
            if let Some(l) = operand_local(value) {
                out.push(l);
            }
        }
        Terminator::InlineAsm { operands, .. } => {
            for op in operands {
                match op {
                    InlineAsmOperand::In { value, .. } => {
                        if let Some(l) = operand_local(value) {
                            out.push(l);
                        }
                    }
                    InlineAsmOperand::InOut { in_value, .. } => {
                        if let Some(l) = operand_local(in_value) {
                            out.push(l);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Goto / Break / Continue / Unreachable / DropAndContinue /
        // CoroutineDrop: no reference reads (DropAndContinue is DROP = OUT).
        _ => {}
    }
    out
}

fn apply_terminator(
    state: &mut NllState,
    term: &Terminator,
    marked: &[LocalId],
    sink: &mut Vec<NllViolation>,
    at: Location,
) {
    for l in terminator_read_locals(term) {
        check_read(state, marked, l, at, false, sink);
    }
}

/// Blocks reachable from `func.entry`.
fn reachable_blocks(func: &MirFunction, cfg: &ControlFlowGraph) -> Vec<bool> {
    let mut reachable = vec![false; func.blocks.len()];
    if func.blocks.is_empty() {
        return reachable;
    }
    let mut stack = vec![func.entry];
    while let Some(b) = stack.pop() {
        if b >= reachable.len() || reachable[b] {
            continue;
        }
        reachable[b] = true;
        for &succ in cfg.successors(b) {
            if !reachable.get(succ).copied().unwrap_or(true) {
                stack.push(succ);
            }
        }
    }
    reachable
}

/// The gate-owned OGA-NLL analysis: consume the shipping MIR, drive the
/// finite union lattice to a fixpoint with the generic engine (reuse of the
/// P1-B engine CONCEPT only; no edit to `dataflow.rs`), then extract the
/// definite violations + coverage evidence.
pub fn analyze_nll(func: &MirFunction) -> NllAnalysisResult {
    let mut result = NllAnalysisResult::default();

    // 1. Storage-marker surface: every local with a StorageLive/StorageDead
    //    end-point in the whole function + emitted borrowed-assign count for
    //    the record↔emit gap check.
    let mut marked: Vec<LocalId> = Vec::new();
    let mut emitted_borrow_assigns = 0usize;
    for block in &func.blocks {
        for instr in &block.instructions {
            match instr {
                Instruction::StorageLive(l) | Instruction::StorageDead(l) => {
                    set_insert(&mut marked, *l)
                }
                Instruction::Assign(_, Rvalue::Borrow(..)) => emitted_borrow_assigns += 1,
                _ => {}
            }
        }
    }
    marked.sort_unstable();
    marked.dedup();
    result.marked_locals = marked.len();
    result.emit_gap = func.borrows.len() > emitted_borrow_assigns;

    // 2. Fixpoint over the generic engine (contract §2, §7).
    let cfg = func.build_cfg();
    let solver = DataflowSolver::new(NllAnalysis {
        marked: marked.clone(),
        parameter_locals: (0..func.param_count.min(func.locals.len())).collect(),
    });
    let in_states = solver.solve(func, &cfg);

    // 3. Evidence pass: seed each reachable block with its fixpoint IN and
    //    replay the SAME stepping while recording definite violations
    //    (deterministic: blocks in ascending id order, instructions in order).
    let reachable = reachable_blocks(func, &cfg);
    for block_id in 0..in_states.len() {
        if !reachable[block_id] {
            continue;
        }
        let mut st = in_states[block_id].clone();
        let instr_count = func.blocks[block_id].instructions.len();
        for (stmt, instr) in func.blocks[block_id].instructions.iter().enumerate() {
            apply_instruction(
                &mut st,
                instr,
                &marked,
                &mut result.violations,
                Location {
                    block: block_id,
                    statement: stmt,
                },
            );
        }
        apply_terminator(
            &mut st,
            &func.blocks[block_id].terminator,
            &marked,
            &mut result.violations,
            Location {
                block: block_id,
                statement: instr_count,
            },
        );
    }

    // 4. Coverage: pair universe from reachable emitted borrow assigns.
    //
    // AO-NLL-PARAM-STORAGE-01: a target's storage lifetime is DECLARED by two
    // sources in the shipping MIR, not only by a marker instruction:
    //   (a) `StorageLive`/`StorageDead` end-points — the ordinary case;
    //   (b) the function signature — locals `0..param_count` are parameters, and
    //       parameter storage is live for the whole body (there is no end-point
    //       inside the body that could precede the call).
    // The fixpoint already seeds (b) (`NllAnalysis::parameter_locals` /
    // `init_for_block`), so treating a parameter target as an evidence gap made
    // the detector contradict its own model of the same MIR. The practical
    // effect was a blanket `Unavailable` for the single most common borrow shape
    // in real code — borrowing a parameter inside its own function
    // (`هل_انتهت_الحالة(&س)` in `compiler/lexer_state.sha`), which is exactly
    // what kept that program undecidable after its false missing-drops were
    // repaired.
    //
    // This is coverage, not a verdict: a crossing is still only reported when a
    // real `StorageDead` end-point exists (`check_read` requires `is_marked`),
    // and a parameter that is explicitly killed is in `marked` by that very
    // instruction. No storage claim is invented from absence of evidence.
    let mut universe: Vec<(LocalId, LocalId)> = Vec::new();
    for block_id in 0..func.blocks.len() {
        if !reachable[block_id] {
            continue;
        }
        for instr in &func.blocks[block_id].instructions {
            if let Instruction::Assign(dest, Rvalue::Borrow(_, _, target)) = instr {
                pair_insert(&mut universe, (dest.local(), target.local()));
            }
        }
    }
    let params: Vec<LocalId> = (0..func.param_count.min(func.locals.len())).collect();
    let declared =
        |target: LocalId| is_marked(&marked, target) || params.binary_search(&target).is_ok();
    for (_, target) in universe {
        if declared(target) {
            result.covered_borrow_variables += 1;
        } else {
            result.uncovered_borrow_variables += 1;
        }
    }
    result.borrow_variables_seen =
        result.covered_borrow_variables + result.uncovered_borrow_variables;

    result
}

/// The lattice analysis wrapper (contract §2: a NEW DataflowAnalysis type in a
/// NEW module). Its transfer reuses the EXACT same stepping as the evidence
/// pass (`apply_instruction` / `apply_terminator`) with the sink ignored, so
/// the fixpoint semantics and the violation extraction can never diverge (E8).
#[derive(Clone)]
pub struct NllAnalysis {
    /// Per-function storage-marker surface (sorted).
    marked: Vec<LocalId>,
    /// Function parameters have storage from entry even when MIR omits an
    /// explicit `StorageLive` marker for them.
    parameter_locals: Vec<LocalId>,
}

impl DataflowAnalysis for NllAnalysis {
    type State = NllState;

    fn init(&self) -> Self::State {
        NllState::default()
    }

    fn init_for_block(&self, block: usize, entry: usize) -> Self::State {
        let mut state = NllState::default();
        if block == entry {
            for &local in &self.parameter_locals {
                set_insert(&mut state.live, local);
            }
        }
        state
    }

    fn transfer(&self, state: &mut Self::State, instr: &Instruction) {
        apply_instruction(
            state,
            instr,
            &self.marked,
            &mut Vec::new(),
            Location {
                block: usize::MAX,
                statement: usize::MAX,
            },
        );
    }

    fn transfer_terminator(&self, state: &mut Self::State, term: &Terminator) {
        apply_terminator(
            state,
            term,
            &self.marked,
            &mut Vec::new(),
            Location {
                block: usize::MAX,
                statement: usize::MAX,
            },
        );
    }

    fn join(&self, state1: &Self::State, state2: &Self::State) -> Self::State {
        let mut pairs = state1.borrow_pairs.clone();
        for &x in &state2.borrow_pairs {
            pair_insert(&mut pairs, x);
        }
        NllState {
            live: union_sorted(&state1.live, &state2.live),
            borrow_pairs: pairs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{BorrowKind, Constant, Place, Terminator};

    fn ty0() -> crate::semantic_arena::TypeId {
        crate::semantic_arena::TypeId(0)
    }

    /// One-block function with the given instructions and a Return terminator.
    fn one_block(instructions: Vec<Instruction>) -> MirFunction {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        mir.block_mut(b0).instructions = instructions;
        mir.block_mut(b0).terminator = Terminator::Return {
            value: Some(Operand::Constant(ty0(), Constant::Int(0))),
        };
        mir.entry = b0;
        mir
    }

    fn borrow_assign(var: LocalId, target: LocalId) -> Instruction {
        Instruction::Assign(
            Place::Local {
                local: var,
                projection: vec![],
            },
            Rvalue::Borrow(
                ty0(),
                BorrowKind::Shared,
                Place::Local {
                    local: target,
                    projection: vec![],
                },
            ),
        )
    }

    #[test]
    fn function_parameters_are_live_at_entry_but_dead_after_storage_dead() {
        let mut mir = one_block(vec![]);
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("parameter".into()),
        );
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("borrow".into()),
        );
        mir.add_local(ty0(), crate::mir::Mutability::Immutable, Some("use".into()));
        mir.param_count = 1;
        mir.blocks[0].instructions = vec![
            borrow_assign(1, 0),
            Instruction::StorageDead(0),
            Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(ty0(), Operand::Copy(ty0(), Place::local_only(1))),
            ),
        ];

        let result = analyze_nll(&mir);
        assert_eq!(result.violations.len(), 1);
        assert!(!result.violations[0].at_borrow_site);
        assert_eq!(result.violations[0].location.statement, 2);
    }

    fn use_borrow(var: LocalId) -> Instruction {
        Instruction::Assign(
            Place::Local {
                local: var + 10,
                projection: vec![],
            },
            Rvalue::Use(
                ty0(),
                Operand::Copy(
                    ty0(),
                    Place::Local {
                        local: var,
                        projection: vec![],
                    },
                ),
            ),
        )
    }

    #[test]
    fn e1_use_after_storage_dead_is_definite_violation() {
        // E1: `StorageLive(s); StorageLive(r); r = &s; StorageDead(s); use r`
        // — the read of r crosses s's StorageDead end-point ⇒ provable
        // violation (may-set: s is not live).
        let mir = one_block(vec![
            Instruction::StorageLive(1),
            Instruction::StorageLive(2),
            borrow_assign(2, 1),
            Instruction::StorageDead(1),
            use_borrow(2),
        ]);
        let res = analyze_nll(&mir);
        assert_eq!(
            res.marked_locals, 2,
            "s and r both carry storage markers (E5)"
        );
        assert_eq!(
            res.covered_borrow_variables, 1,
            "the borrow target s is covered"
        );
        assert_eq!(res.uncovered_borrow_variables, 0, "no evidence gap");
        assert_eq!(res.violations.len(), 1, "exactly one crossing");
        let v = &res.violations[0];
        assert_eq!(v.var, 2);
        assert_eq!(v.target, 1);
        assert!(
            !v.at_borrow_site,
            "this is a read-after-dead, not a creation-after-dead"
        );
        assert_eq!(v.location.block, 0);
        assert_eq!(
            v.location.statement, 4,
            "the crossing is at the use instruction (stmt 4)"
        );
    }

    #[test]
    fn e2_borrow_within_storage_lifetime_is_satisfied() {
        // E2: `StorageLive(s); StorageLive(r); r = &s; use r; StorageDead(s)`
        // — every read happens before the end-point ⇒ zero violations.
        let mir = one_block(vec![
            Instruction::StorageLive(1),
            Instruction::StorageLive(2),
            borrow_assign(2, 1),
            use_borrow(2),
            Instruction::StorageDead(1),
        ]);
        let res = analyze_nll(&mir);
        assert!(
            res.violations.is_empty(),
            "no definite violation when all uses precede the end-point"
        );
        assert_eq!(res.uncovered_borrow_variables, 0);
        assert_eq!(res.borrow_variables_seen, 1);
    }

    #[test]
    fn e3_borrow_created_after_storage_dead_is_definite_violation() {
        // E3: `StorageLive(s); StorageDead(s); r = &s; use r` — the borrow is
        // CREATED after its target's end-point (crossing at the borrow site),
        // and the subsequent read crosses it too.
        let mir = one_block(vec![
            Instruction::StorageLive(1),
            Instruction::StorageDead(1),
            borrow_assign(2, 1),
            use_borrow(2),
        ]);
        let res = analyze_nll(&mir);
        assert_eq!(
            res.violations.len(),
            2,
            "a creation crossing AND the subsequent use are both provable"
        );
        assert!(
            res.violations[0].at_borrow_site,
            "the creation crossing is flagged at the borrow site"
        );
        assert!(
            !res.violations[1].at_borrow_site,
            "the later read is a use crossing"
        );
    }

    #[test]
    fn e5_unmarked_target_is_evidence_gap_not_verdict() {
        // E5: a borrow target with NO storage markers anywhere = evidence gap.
        // No storage claim is possible: `violations` stays empty, and the
        // coverage counters surface `uncovered=1` so the gate reports the
        // gap (Unavailable) — never a fabrication.
        let mir = one_block(vec![borrow_assign(2, 1), use_borrow(2)]);
        let res = analyze_nll(&mir);
        assert_eq!(res.marked_locals, 0, "no storage markers exist");
        assert_eq!(
            res.uncovered_borrow_variables, 1,
            "the target has no end-point → un-checkable"
        );
        assert_eq!(res.covered_borrow_variables, 0);
        assert!(
            res.violations.is_empty(),
            "no violation may be claimed against an uncovered target"
        );
    }

    /// AO-NLL-PARAM-STORAGE-01: the borrowed local is a PARAMETER with no
    /// marker instruction. Its storage lifetime is declared by the function
    /// signature, so it is covered evidence — not an E5 gap. This is the shape
    /// that made every `ف(س: &هيكل …)` function `Unavailable`
    /// (`compiler/lexer_state.sha`).
    #[test]
    fn a_parameter_target_has_declared_storage_without_markers() {
        let mut mir = one_block(vec![borrow_assign(1, 0), use_borrow(1)]);
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("parameter".into()),
        );
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("borrow".into()),
        );
        mir.param_count = 1;

        let res = analyze_nll(&mir);
        assert_eq!(res.marked_locals, 0, "no marker instruction exists");
        assert_eq!(
            res.covered_borrow_variables, 1,
            "the parameter's storage is declared by the signature"
        );
        assert_eq!(res.uncovered_borrow_variables, 0);
        assert!(
            res.violations.is_empty(),
            "a parameter cannot be read-dead: no end-point exists inside the body"
        );
    }

    /// …and the same parameter with an explicit `StorageDead` is still checked
    /// by the marker rule: coverage never silences a provable crossing.
    #[test]
    fn a_killed_parameter_target_still_reports_the_crossing() {
        let mut mir = one_block(vec![]);
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("parameter".into()),
        );
        mir.add_local(
            ty0(),
            crate::mir::Mutability::Immutable,
            Some("borrow".into()),
        );
        mir.param_count = 1;
        mir.blocks[0].instructions = vec![
            borrow_assign(1, 0),
            Instruction::StorageDead(0),
            use_borrow(1),
        ];

        let res = analyze_nll(&mir);
        assert_eq!(res.covered_borrow_variables, 1);
        assert_eq!(
            res.violations.len(),
            1,
            "the read crosses the parameter's own StorageDead"
        );
    }

    #[test]
    fn e8_fixpoint_is_stable_and_deterministic() {
        // E8: the same function analyzed twice yields byte-identical results
        // (monotone finite lattice + stable fixpoint), including a loop so the
        // worklist actually cycles before converging.
        let mut mir = MirFunction::new();
        let b0 = mir.add_block(); // loop header
        let b1 = mir.add_block(); // loop body
        let b2 = mir.add_block(); // exit
        mir.entry = b0;

        mir.block_mut(b0).instructions = vec![
            Instruction::StorageLive(1),
            Instruction::StorageLive(2),
            borrow_assign(2, 1),
        ];
        mir.block_mut(b0).terminator = Terminator::SwitchInt {
            discr: Operand::Constant(ty0(), Constant::Int(0)),
            targets: vec![(0, b1)],
            otherwise: b2,
        };
        mir.block_mut(b1).instructions = vec![use_borrow(2)];
        mir.block_mut(b1).terminator = Terminator::Goto(b0);
        mir.block_mut(b2).instructions = vec![Instruction::StorageDead(1)];
        mir.block_mut(b2).terminator = Terminator::Return {
            value: Some(Operand::Constant(ty0(), Constant::Int(0))),
        };

        let a = analyze_nll(&mir);
        let b = analyze_nll(&mir);
        assert_eq!(
            a, b,
            "E8: a second run must reproduce the exact same evidence"
        );
        assert!(
            a.violations.is_empty(),
            "no definite violation inside a live loop"
        );
        assert_eq!(
            a.covered_borrow_variables, 1,
            "s is marked (StorageLive) and never dies — borrow fully covered"
        );
        assert_eq!(a.uncovered_borrow_variables, 0);
    }

    #[test]
    fn borrow_rebinding_kills_previous_target() {
        // `r = &s; r = &t; StorageDead(s); use r` — after rebinding, r borrows
        // t; the read of r is a read of the CURRENT borrow only (s's death is
        // irrelevant). The kill-on-write must prevent a false s-based
        // violation, yet the later real storage of t is still respected.
        let mir = one_block(vec![
            Instruction::StorageLive(1), // s
            Instruction::StorageLive(2), // t
            Instruction::StorageLive(3), // r
            borrow_assign(3, 1),         // r = &s
            borrow_assign(3, 2),         // r = &t  (kills the s-borrow on r)
            Instruction::StorageDead(1), // s dies — irrelevant to r now
            use_borrow(3),               // read of r while t is still live
            Instruction::StorageDead(2),
        ]);
        let res = analyze_nll(&mir);
        assert_eq!(
            res.violations.len(),
            0,
            "the rebinding killed the old pair — no crossing"
        );
        assert_eq!(res.covered_borrow_variables, 2, "both targets are marked");
    }

    #[test]
    fn crossing_reported_in_call_args_and_return() {
        // `r = &s; StorageDead(s); use r as a call argument` (terminator read)
        // must be reported at the terminator location as well.
        let mut mir = one_block(vec![
            Instruction::StorageLive(1),
            Instruction::StorageLive(2),
            borrow_assign(2, 1),
            Instruction::StorageDead(1),
        ]);
        mir.block_mut(0).terminator = Terminator::Call {
            func: Operand::Constant(ty0(), Constant::Int(0)),
            args: vec![Operand::Copy(
                ty0(),
                Place::Local {
                    local: 2,
                    projection: vec![],
                },
            )],
            destination: None,
            target: 0,
            unwind: 0,
            return_type: None,
        };
        let res = analyze_nll(&mir);
        assert_eq!(
            res.violations.len(),
            1,
            "a terminator read of r after s died is a crossing"
        );
        assert_eq!(
            res.violations[0].location.statement, 4,
            "terminator location = instruction count"
        );
    }
}
