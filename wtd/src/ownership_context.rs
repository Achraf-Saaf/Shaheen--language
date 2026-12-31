//! Adapter layer between `SemanticArena` / `OwnershipPass` and `ownership::OwnershipSystem`.
//!
//! # Why an adapter?
//! - Isolates `semantic_arena.rs` from changes to `ownership.rs`
//! - Translates `VariableId` → `LocalId` (with shadowing support)
//! - Translates `TypeId` → `TypeProperties` (Copy / Move / Drop)
//! - Registers variables, tracks borrows, manages scopes
//! - Can be tested independently from the full semantic pipeline

use crate::ast::Span;
use crate::intern::{NodeId, SpanId, SymbolId};
use crate::ownership::{
    AccessKind, BorrowKind, Lifetime, LocalId, Location, OwnershipSnapshot, OwnershipSystem, Place,
};
use crate::type_properties::TypeProperties;
use crate::variable_id::{VariableId, VariableTable};

fn dummy_span() -> Span {
    Span::new(0, 0)
}

/// Stable identity of an ownership finding.
///
/// SH-UNIFICATION-01 phase 4 / #117: identity is assigned by the engine that
/// *produces* the finding. Consumers (CLI, LSP, library) render `code()` and
/// `display_message()` verbatim and must never re-derive either by parsing
/// text — that is what made the editor a second authority with its own wording.
///
/// `classify` reads the ownership engine's own bounded message set (the
/// `Debug` reprs of `OwnershipError` plus a few fixed Arabic phrases this
/// crate emits); it never reads user source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OwnershipDiagKind {
    UseAfterMove,
    UseAfterPartialMove,
    UseAfterPartialMoveWhole,
    BorrowConflict,
    DanglingReference,
    UnknownName,
    Other,
}

impl OwnershipDiagKind {
    /// Surface-independent code: CLI, LSP and the library all print this.
    ///
    /// #30: use-after-move carries the canonical `E30003`
    /// (`error_codes::OWN_USE_AFTER_MOVE`) on every surface. The remaining
    /// kinds keep their declared boundary codes unchanged.
    pub fn code(self) -> &'static str {
        match self {
            Self::UseAfterMove => "E30003",
            Self::UseAfterPartialMove => "E-USE-AFTER-PARTIAL-MOVE",
            Self::UseAfterPartialMoveWhole => "E30001",
            Self::BorrowConflict => "E-BORROW-CONFLICT",
            Self::DanglingReference => "E-DANGLING-REFERENCE",
            Self::UnknownName => "E-UNKNOWN-NAME",
            Self::Other => "E-OWNERSHIP",
        }
    }

    /// Stable, surface-independent diagnostic key (D-2 identity = `code` +
    /// `message_key`). ASCII kebab-case; frozen once landed.
    pub fn message_key(self) -> &'static str {
        match self {
            Self::UseAfterMove => "use-after-move",
            Self::UseAfterPartialMove => "use-after-partial-move",
            Self::UseAfterPartialMoveWhole => "use-after-partial-move-whole",
            Self::BorrowConflict => "borrow-conflict",
            Self::DanglingReference => "dangling-reference",
            Self::UnknownName => "unknown-name",
            Self::Other => "ownership-other",
        }
    }

    /// Classify this engine's own message. Order matters: partial moves are
    /// checked before plain moves, and the borrow family before the rest.
    pub fn classify(message: &str) -> Self {
        const BORROW_CONFLICTS: &[&str] = &[
            "BorrowConflict",
            "MutBorrowWhileSharedBorrow",
            "SharedBorrowWhileMutBorrow",
            "MutateWhileBorrowed",
            "UseWhileBorrowed",
            "MoveWhileBorrowed",
            "DropWhileBorrowed",
            "CannotMutateWhileBorrowed",
            "UseOfMovedValue",
        ];
        if message.contains("UseAfterPartialMove") || message.contains("بعد نقل جزء منه")
        {
            Self::UseAfterPartialMove
        } else if message.contains("بعد نقل حقل منه")
        {
            Self::UseAfterPartialMoveWhole
        } else if message.contains("UseAfterMove")
            || message.contains("استخدام متغير منقول")
            || message.contains("بعد نقله")
            || message.contains("نقل داخل جسم حلقة")
            || message.contains("منقول ولا يمكن استخدامه")
        {
            Self::UseAfterMove
        } else if BORROW_CONFLICTS.iter().any(|v| message.contains(v)) || message.contains("اقتراض")
        {
            Self::BorrowConflict
        } else if message.contains("DanglingReference")
            || message.contains("Dangling Reference")
            || message.contains("ReturnReferenceToLocal")
            || message.contains("UseOfDanglingReference")
            || message.contains("مرجع متدلي")
            || message.contains("مرجع معلّق")
            || message.contains("مرجع معلق")
            || message.contains("مرجع لمتغير محلي")
            || message.contains("مؤشر معلق")
        {
            Self::DanglingReference
        } else if message.contains("UseOfUndeclaredVariable")
            || message.contains("غير معرّف في هذا النطاق")
        {
            Self::UnknownName
        } else {
            Self::Other
        }
    }
}

/// Errors produced by the ownership analysis.
#[derive(Debug, Clone)]
pub struct OwnershipDiagnostic {
    /// The producer's raw text. Kept for harnesses that pin engine internals;
    /// user-facing surfaces render `display_message()` instead.
    pub message: String,
    pub node: Option<NodeId>,
    /// Stable identity, assigned once at construction.
    pub kind: OwnershipDiagKind,
}

impl OwnershipDiagnostic {
    /// Stable, surface-independent code (see [`OwnershipDiagKind::code`]).
    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    /// The single user-facing text for this finding, identical on every
    /// surface. A recognised kind is re-worded without leaking the engine's
    /// `Debug` repr; anything unrecognised is already user-facing Arabic and
    /// is passed through unchanged (never replaced by a generic guess).
    pub fn display_message(
        &self,
        sym_strs: &std::collections::HashMap<SymbolId, String>,
    ) -> String {
        if self.kind == OwnershipDiagKind::Other {
            return self.message.clone();
        }
        let Some(var) = extract_ownership_variable(&self.message, sym_strs) else {
            // Keep the engine's own wording rather than inventing a name.
            return self.message.clone();
        };
        match self.kind {
            OwnershipDiagKind::UseAfterMove => {
                format!("لا يمكن استخدام المتغير «{var}» بعد نقله (استخدام بعد النقل).")
            }
            OwnershipDiagKind::UseAfterPartialMove => {
                format!("استخدام المتغير «{var}» بعد نقل جزء منه (نقل جزئي).")
            }
            OwnershipDiagKind::UseAfterPartialMoveWhole => {
                format!("استخدام المتغير «{var}» بعد نقل جزء منه (نقل جزئي).")
            }
            OwnershipDiagKind::BorrowConflict => format!(
                "تعارض في الاقتراض على المتغير «{var}»: لا يمكن اقتراضه أو تعديله في نفس الوقت."
            ),
            OwnershipDiagKind::DanglingReference => {
                format!("مرجع معلّق يتعلق بالمتغير «{var}»: يشير إلى قيمة لم تعد موجودة.")
            }
            OwnershipDiagKind::UnknownName => {
                format!("المتغير «{var}» غير معرّف في هذا النطاق.")
            }
            OwnershipDiagKind::Other => self.message.clone(),
        }
    }
}

/// Pull the variable name out of an engine message: either a raw name
/// (`variable: "س"`) or a pool id (`variable: SymbolId(3)` / `SymbolId(3)`)
/// resolved through `sym_strs`.
fn extract_ownership_variable(
    message: &str,
    sym_strs: &std::collections::HashMap<SymbolId, String>,
) -> Option<String> {
    let marker = "variable: ";
    if let Some(rel) = message.find(marker) {
        let rest = &message[rel + marker.len()..];
        if let Some(inner) = rest.strip_prefix('"') {
            if let Some(end) = inner.find('"') {
                return Some(inner[..end].to_string());
            }
        }
    }
    // Engine messages may wrap the variable in double quotes, e.g.
    // "لا يمكن استخدام \"ع\" كاملاً بعد نقل حقل منه".
    if let Some(start) = message.find('"') {
        let rest = &message[start + 1..];
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].to_string());
        }
    }
    extract_symbol_name(message).and_then(|n| sym_strs.get(&SymbolId(n)).cloned())
}

/// Pull a symbol id out of an engine `Debug` repr like
/// `UseAfterMove { variable: SymbolId(3), ... }`.
fn extract_symbol_name(message: &str) -> Option<usize> {
    let marker = "SymbolId(";
    let mut start = 0;
    while let Some(rel) = message[start..].find(marker) {
        let idx = start + rel;
        let rest = &message[idx + marker.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return digits.parse::<usize>().ok();
        }
        start = idx + marker.len();
    }
    None
}

/// Adapter wrapping `OwnershipSystem` with arena-aware identifier mapping.
pub struct OwnershipContext {
    /// The core ownership engine (from ownership.rs).
    system: OwnershipSystem,
    /// Maps VariableId ↔ VariableInfo.
    variables: VariableTable,
    /// Next available LocalId.
    next_local_id: usize,
    /// Accumulated diagnostics.
    diagnostics: Vec<OwnershipDiagnostic>,
    /// Whether analysis has been valid so far.
    pub valid: bool,
    /// R3-B.4: the borrow_id created by the most recent successful
    /// `borrow_shared` / `borrow_mutable` / `register_borrow` call. Used to
    /// associate a borrow with its reference-variable holder (NLL last-use).
    last_borrow: Option<usize>,
    /// Monotonic counter for NLL ordering — stamps every location that passes
    /// through the context so that `nll_end_for` can distinguish operations
    /// even when source spans are all `(0, 0)` (NullResolver).
    visit_seq: usize,
    /// AO-TEMPORARY-BORROW-REGION-01: every borrow id this context created, in
    /// creation order. A caller takes a mark (`borrow_mark`) before visiting an
    /// expression and asks for the ids created since it, so a temporary borrow
    /// handed straight to a call can be ended exactly there — the same way the
    /// ownership-signature axis already ends a bare-place argument borrow.
    borrow_log: Vec<usize>,
}

impl OwnershipContext {
    pub fn new() -> Self {
        let system = OwnershipSystem::new();
        OwnershipContext {
            system,
            variables: VariableTable::new(),
            next_local_id: 0,
            diagnostics: Vec::new(),
            valid: true,
            last_borrow: None,
            visit_seq: 1,
            borrow_log: Vec::new(),
        }
    }

    /// Stamp a location with the next sequence number when it's a dummy (0,0).
    /// This ensures NLL can distinguish temporally ordered operations even
    /// when source spans are all identical.
    fn stamp(&mut self, location: Location) -> Location {
        if location.line == 0 && location.column == 0 && location.seq == 0 {
            let s = self.visit_seq;
            self.visit_seq += 1;
            Location::new_with_seq(0, 0, s)
        } else {
            location
        }
    }

    // ── Scope management ───────────────────────────────────────────

    pub fn enter_scope(&mut self) {
        self.system.enter_scope();
    }

    pub fn exit_scope(&mut self) {
        let _dropped = self.system.exit_scope();
    }

    // ── Variable declaration ───────────────────────────────────────

    /// Declare a new variable, returning its `VariableId`.
    /// A2.3: Takes TypeProperties directly (no internal TypePropertyMap).
    pub fn declare_variable(
        &mut self,
        symbol: SymbolId,
        node: NodeId,
        type_id: usize,
        scope_id: usize,
        span: SpanId,
        is_mutable: bool,
        name_str: &str,
        props: TypeProperties,
    ) -> VariableId {
        let local_id = self.next_local_id;
        self.next_local_id += 1;

        self.system
            .declare_variable(local_id, name_str, is_mutable, dummy_span());
        if props.is_copy {
            self.system.mark_no_drop(local_id);
        }

        self.variables.declare(
            symbol, name_str, node, type_id, scope_id, span, is_mutable, local_id,
        )
    }

    // ── Variable use ───────────────────────────────────────────────

    /// Check if a variable can be used (not moved).
    /// Returns true if OK, false if error was emitted.
    pub fn check_use_variable(
        &mut self,
        var_id: VariableId,
        node: NodeId,
        location: Location,
    ) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self
            .system
            .can_use_variable(info.local_id, location.to_span())
        {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن استخدام المتغير: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Move a variable's value to another location.
    pub fn move_variable(
        &mut self,
        from: VariableId,
        to: LocalId,
        node: NodeId,
        location: Location,
    ) -> bool {
        let stamped = self.stamp(location);
        let info = match self.variables.get(from) {
            Some(i) => i,
            None => return true,
        };
        match self.system.move_variable(info.local_id, to, stamped) {
            Ok(_) => true,
            Err(e) => {
                self.error(format!("لا يمكن نقل الملكية: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Update the last use of a variable (for NLL).
    pub fn update_last_use(&mut self, var_id: VariableId, location: Location) {
        let stamped = self.stamp(location);
        if let Some(info) = self.variables.get(var_id) {
            self.system.update_last_use(info.local_id, stamped);
        }
    }

    // ── Borrowing ──────────────────────────────────────────────────

    /// Create a shared borrow (`&T`).
    pub fn borrow_shared(&mut self, var_id: VariableId, node: NodeId, location: Location) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(
            info.local_id,
            &info.name,
            BorrowKind::Shared,
            location.to_span(),
        ) {
            Ok(id) => {
                self.note_borrow(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة: {:?}", e), Some(node));
                false
            }
        }
    }

    /// Create a mutable borrow (`&mut T`).
    pub fn borrow_mutable(&mut self, var_id: VariableId, node: NodeId, location: Location) -> bool {
        let info = match self.variables.get(var_id) {
            Some(i) => i,
            None => return true,
        };
        match self.system.borrow(
            info.local_id,
            &info.name,
            BorrowKind::Mutable,
            location.to_span(),
        ) {
            Ok(id) => {
                self.note_borrow(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة المتغيرة: {:?}", e), Some(node));
                false
            }
        }
    }

    /// R3-B.4: associate the most recently created borrow with its holder
    /// variable (`متغير ب = &أ` / `ب = &أ`). This is how NLL learns that the
    /// borrow of `أ` ends at `max(last_use(أ), last_use(ب))`.
    pub fn bind_last_borrow_to_holder(&mut self, holder: VariableId) {
        let holder_local = match self.variables.get(holder).map(|i| i.local_id) {
            Some(l) => l,
            None => return,
        };
        if let Some(bid) = self.last_borrow {
            self.system.set_borrow_holder(bid, holder_local);
        }
    }

    /// R3-B.4: whether the reference variable `var_id` still holds at least one
    /// LIVE borrow at `location`.
    ///
    /// AO-ARENA-FIELD-STORE-REF-01 (#124): the deref use-site check no longer
    /// consults this. At a use of the holder the end is by definition at least
    /// this location, so the only answer a FORWARD walk can produce here is an
    /// artifact of "last use so far" (`استخدام مرجع 'م' بعد انتهاء استعارته` on a
    /// legal second `(*م)` use). The predicate stays for the region questions
    /// that are asked from a completed view — the gate axes and the MIR NLL
    /// analyzer, which see the whole function before fixing an end.
    pub fn holder_borrows_live(&self, var_id: VariableId, location: Location) -> bool {
        match self.variables.get(var_id).map(|i| i.local_id) {
            Some(local) => self.system.holder_borrows_live(local, location),
            None => true,
        }
    }

    /// Check if a variable can be mutated (assigned to).
    pub fn can_mutate_variable(&mut self, var_id: VariableId, node: NodeId, location: Location) {
        if let Some(info) = self.variables.get(var_id) {
            if let Err(e) = self
                .system
                .can_mutate_variable(info.local_id, location.to_span())
            {
                self.error(format!("لا يمكن تعديل المتغير: {:?}", e), Some(node));
            }
        }
    }

    /// Whether a variable has been moved.
    pub fn is_moved(&self, var_id: VariableId) -> bool {
        self.variables
            .get(var_id)
            .map(|i| self.system.is_moved(i.local_id))
            .unwrap_or(false)
    }

    /// Whether a variable has been dropped (its scope exited).
    pub fn is_dropped(&self, var_id: VariableId) -> bool {
        self.variables
            .get(var_id)
            .map(|i| self.system.is_dropped(i.local_id))
            .unwrap_or(false)
    }

    /// Re-initialize a moved variable (assignment to a moved var is allowed).
    pub fn reinitialize(&mut self, var_id: VariableId) {
        if let Some(info) = self.variables.get(var_id) {
            self.system.mark_reinitialized(info.local_id);
        }
    }

    /// End all active borrows of a variable (NLL: borrow ends at last use).
    pub fn end_borrows_at_last_use(&mut self, var_id: VariableId, location: Location) {
        if let Some(info) = self.variables.get(var_id) {
            self.system.end_borrows_at_last_use(info.local_id, location);
        }
    }

    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: end exactly one borrow (the id returned
    /// by the most recent successful `borrow_shared` / `borrow_mutable` /
    /// `register_borrow`). A call-argument borrow lasts only for the call, and
    /// must not end an unrelated borrow a holder still owns of the same local.
    pub fn end_borrow(&mut self, borrow_id: usize, location: Location) {
        let stamped = self.stamp(location);
        self.system.end_borrow(borrow_id, stamped);
    }

    /// The id of the most recent successful borrow, if any.
    pub fn last_borrow_id(&self) -> Option<usize> {
        self.last_borrow
    }

    /// AO-TEMPORARY-BORROW-REGION-01: record a created borrow for holder binding
    /// and for the creation-order log.
    fn note_borrow(&mut self, id: usize) {
        self.last_borrow = Some(id);
        self.borrow_log.push(id);
    }

    /// AO-TEMPORARY-BORROW-REGION-01: a mark to take before visiting an
    /// expression, so the borrows that expression created can be asked for
    /// afterwards.
    pub fn borrow_mark(&self) -> usize {
        self.borrow_log.len()
    }

    /// AO-TEMPORARY-BORROW-REGION-01: ids of the borrows created since `mark`.
    pub fn borrows_since(&self, mark: usize) -> Vec<usize> {
        self.borrow_log
            .get(mark..)
            .map(|s| s.to_vec())
            .unwrap_or_default()
    }

    /// AO-TEMPORARY-BORROW-REGION-01: whether `borrow_id` is still live and has
    /// no reference-variable holder, i.e. it is a temporary.
    pub fn borrow_is_unholdered(&self, borrow_id: usize) -> bool {
        self.system.borrow_is_unholdered(borrow_id)
    }

    // ── Place-based borrowing (R3-B.2) ─────────────────────────────

    /// Register a borrow on a real `Place` (variable, field, index, deref).
    /// R3-B.2: this is the only path that creates a borrow for a non-identifier
    /// target. Returns `true` if OK, `false` if an error was emitted.
    pub fn register_borrow(
        &mut self,
        place: Place,
        kind: BorrowKind,
        node: NodeId,
        location: Location,
    ) -> bool {
        let lifetime = Lifetime::new("'a", location.to_span());
        let result = match kind {
            BorrowKind::Shared => self
                .system
                .borrow_shared(place, lifetime, location.to_span()),
            BorrowKind::Mutable => self
                .system
                .borrow_mutable(place, lifetime, location.to_span()),
        };
        match result {
            Ok(id) => {
                self.note_borrow(id);
                true
            }
            Err(e) => {
                self.error(format!("لا يمكن الاستعارة: {:?}", e), Some(node));
                false
            }
        }
    }

    // ── Place-based access (R3-B.3) ───────────────────────────────

    /// Validate an access to a real `Place` (read/write/move/drop).
    /// R3-B.3: pure validation — does NOT change borrow state. Returns `true`
    /// if OK, `false` if an error was emitted.
    pub fn check_access(
        &mut self,
        place: &Place,
        kind: AccessKind,
        node: NodeId,
        location: Location,
    ) -> bool {
        let stamped = self.stamp(location);
        match self.system.check_access(place, kind, stamped) {
            Ok(_) => true,
            Err(e) => {
                let verb = match kind {
                    AccessKind::Read => "قراءة",
                    AccessKind::Write => "تعديل",
                    AccessKind::Move => "نقل",
                    AccessKind::Drop => "إسقاط",
                };
                self.error(format!("لا يمكن {} المكان: {:?}", verb, e), Some(node));
                false
            }
        }
    }

    /// Kill borrows that certainly conflict with a written/moved place.
    /// R3-B.3: state transition only — call AFTER `check_access` passed.
    pub fn kill_borrows_on_access(&mut self, place: &Place, location: Location) {
        self.system.kill_borrows_on_access(place, location);
    }

    // ── Branch analysis (R7: path-sensitive moves) ────────────────

    /// Capture the current ownership state (owners, moves, borrows).
    /// Used to analyze each branch of a conditional from the same pre-state.
    pub fn take_snapshot(&self) -> OwnershipSnapshot {
        self.system.take_snapshot()
    }

    /// Restore the system to a previously captured state.
    pub fn restore_snapshot(&mut self, snap: &OwnershipSnapshot) {
        self.system.restore_snapshot(snap);
    }

    /// Merge the end states of two mutually-exclusive branches.
    /// Union for moves/drops (a variable moved along either path is treated as
    /// moved afterwards), intersection for borrows (a borrow must outlive both
    /// paths to survive).
    pub fn merge_branch_states(
        &mut self,
        then_snap: &OwnershipSnapshot,
        else_snap: &OwnershipSnapshot,
    ) {
        self.system.merge_branch_states(then_snap, else_snap);
    }

    // ── Diagnostics ────────────────────────────────────────────────

    pub fn error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        let kind = OwnershipDiagKind::classify(&msg);
        // One use site can pass both the read check and the move check (e.g.
        // the source identifier of `متغير م = س`). They describe the same
        // finding at the same node; keep one diagnostic for that node/kind.
        if self
            .diagnostics
            .iter()
            .any(|d| d.kind == kind && d.node == node)
        {
            return;
        }
        self.diagnostics.push(OwnershipDiagnostic {
            message: msg,
            node,
            kind,
        });
    }

    pub fn diagnostics(&self) -> &[OwnershipDiagnostic] {
        &self.diagnostics
    }

    // ── Final validation ───────────────────────────────────────────

    pub fn validate(&self) -> Vec<OwnershipDiagnostic> {
        // Run the ownership system's own validation
        let _lifetime_errors = self.system.validate_all_lifetimes();
        let _constraint_errors = self.system.validate_lifetime_constraints();
        // For now, return accumulated diagnostics
        self.diagnostics.clone()
    }

    // ── Accessors ──────────────────────────────────────────────────

    pub fn variables(&self) -> &VariableTable {
        &self.variables
    }

    pub fn get_local_id(&self, var_id: VariableId) -> Option<LocalId> {
        self.variables.get(var_id).map(|i| i.local_id)
    }

    pub fn lookup_variable(&self, node: NodeId) -> Option<VariableId> {
        self.variables.lookup_by_node(node)
    }

    /// B.4.1: the last-use `Location` recorded for a variable (NLL), or `None`
    /// if the variable was never used. Returns the dummy (0, 0) location when
    /// no real spans are configured.
    pub fn last_use_of(&self, var_id: VariableId) -> Option<Location> {
        self.variables
            .get(var_id)
            .and_then(|i| self.system.get_last_use(i.local_id).copied())
    }
}

impl Default for OwnershipContext {
    fn default() -> Self {
        Self::new()
    }
}
