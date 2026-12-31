// ═══════════════════════════════════════════════════════════════════════
// C3.0 — Optimizer Contract: Invariants, Transformation Rules, Baseline
//
// The optimizer is a SEMANTIC CONSUMER, not a semantic authority.
// It must produce semantically equivalent MIR from valid MIR.
// It must never introduce ownership violations, borrow unsoundness,
// or change observable side effects.
// ═══════════════════════════════════════════════════════════════════════

/// Side-effect classification for MIR rvalues.
///
/// Every rvalue must be classified so DCE and other passes can decide
/// whether it is safe to eliminate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideEffect {
    /// Pure computation — no observable effect. Safe to DCE/fold.
    Pure,
    /// May read mutable state or produce I/O.
    Read,
    /// Produces observable I/O (print, file write, etc).
    Write,
    /// Triggers a user-defined Drop impl.
    Drop,
    /// Involves memory borrow (shared or mutable).
    Borrow,
    /// Consumes ownership of a place (a `Move`). Affects drop scheduling and
    /// must never be treated as removable. (C1-6 / C2)
    Move,
}

/// Classify the side effect of an rvalue.
///
/// This is the single source of truth for optimizer safety decisions.
pub fn classify_rvalue_side_effect(rvalue: &crate::mir::Rvalue) -> SideEffect {
    use crate::mir::{Operand, Rvalue};
    match rvalue {
        // A `Move` is an ownership transfer — never pure. Classifying it as
        // pure lets `dead_code_elimination` delete the move, which orphans its
        // carrier record (OGA-MOVE false-Move) and silently changes drop
        // semantics. This contradicts this very contract's rules ("never change
        // move/copy/drop rules"; "never remove side-effecting instructions
        // whose results are unused"). `Copy` remains pure. (C1-6 / C2)
        Rvalue::Use(_, Operand::Move(..)) => SideEffect::Move,
        Rvalue::Use(..) | Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) | Rvalue::Cast(..) => {
            SideEffect::Pure
        }
        Rvalue::FieldAccess { .. } => SideEffect::Pure,
        Rvalue::StructConstruct { fields, .. } => {
            if fields.iter().any(|(_, op)| matches!(op, Operand::Move(..))) {
                SideEffect::Move
            } else {
                SideEffect::Pure
            }
        }
        Rvalue::Dereference(..) => SideEffect::Read,
        Rvalue::Borrow(..) => SideEffect::Borrow,
        Rvalue::VirtualCall { .. } => SideEffect::Write,
    }
}

/// Classify the side effect of a terminator.
pub fn classify_terminator_side_effect(terminator: &crate::mir::Terminator) -> SideEffect {
    use crate::mir::Terminator;
    match terminator {
        Terminator::Goto(..)
        | Terminator::SwitchInt { .. }
        | Terminator::Break { .. }
        | Terminator::Continue { .. } => SideEffect::Pure,
        Terminator::Call { .. } | Terminator::TailCall { .. } | Terminator::Throw { .. } => {
            SideEffect::Write
        }
        Terminator::Return { .. } => SideEffect::Pure,
        Terminator::DropAndContinue(..) => SideEffect::Drop,
        Terminator::Unreachable => SideEffect::Pure,
        Terminator::Yield { .. } | Terminator::CoroutineDrop { .. } => SideEffect::Write,
        Terminator::InlineAsm { is_volatile, .. } => {
            if *is_volatile {
                SideEffect::Write
            } else {
                SideEffect::Read
            }
        }
    }
}

/// What the optimizer is ALLOWED to do:
///
/// 1. Replace a `BinaryOp` / `UnaryOp` on constants with the folded constant.
/// 2. Eliminate dead assignments (result never read, no side effects).
/// 3. Eliminate unreachable blocks.
/// 4. Propagate constants/copies to reduce redundant loads.
/// 5. Simplify identity operations (x+0 → x, x*1 → x).
/// 6. Fold constant SwitchInt to an unconditional Goto.
///
/// What the optimizer is NEVER allowed to do:
///
/// 1. Change ownership semantics (move/copy/drop rules).
/// 2. Change borrow validity (shared/mutable borrow lifetimes).
/// 3. Change evaluation ordering of side-effecting expressions.
/// 4. Introduce new side effects.
/// 5. Remove side-effecting instructions whose results are unused.
/// 6. Reorder Drop/StorageDead relative to borrows.
/// 7. Change trait resolution or dynamic dispatch targets.
/// 8. Alter the return value of any observable function.

/// Baseline snapshot — number of tests that MUST NOT regress.
/// Updated each time the baseline is frozen.
pub const BASELINE_LIB_TESTS: usize = 1649;
pub const BASELINE_FOUNDATION_AUDIT: usize = 41;
pub const BASELINE_PRE_EXISTING_FAILURES: &[&str] = &[];

/// Pre-existing failure count — any optimization pass must not increase this.
pub const PRE_EXISTING_FAILURE_COUNT: usize = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c30_pure_rvalues_are_foldable() {
        use crate::mir::TypeId;
        assert_eq!(
            classify_rvalue_side_effect(&crate::mir::Rvalue::BinaryOp(
                TypeId(0),
                crate::mir::BinaryOp::Add,
                crate::mir::Operand::Constant(TypeId(0), crate::mir::Constant::Int(1)),
                crate::mir::Operand::Constant(TypeId(0), crate::mir::Constant::Int(2)),
            )),
            SideEffect::Pure
        );
    }

    #[test]
    fn c30_borrow_is_not_pure() {
        use crate::mir::{Place, TypeId};
        let place = Place::Local {
            local: 0,
            projection: vec![],
        };
        assert_ne!(
            classify_rvalue_side_effect(&crate::mir::Rvalue::Borrow(
                TypeId(0),
                crate::mir::BorrowKind::Shared,
                place,
            )),
            SideEffect::Pure
        );
    }

    #[test]
    fn c30_baseline_frozen() {
        assert!(BASELINE_LIB_TESTS > 0);
        assert_eq!(PRE_EXISTING_FAILURE_COUNT, 0);
    }
}
