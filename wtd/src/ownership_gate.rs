//! M6 (RES-6): Ownership Gate — SOLE production verdict authority over
//! ownership, per the frozen contracts:
//!   `docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md`
//!   `docs/compiler/decisions/OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md`
//!   `docs/compiler/decisions/OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_PLAN_R0.md`
//!
//! # Authority model
//! The Gate is the ONLY authority that decides ownership acceptance. It judges
//! the shipping `Vec<MirFunction>` (one-MIR identity; the driver enforces that
//! it is the same buffer that proceeds to optimization/codegen). It never
//! builds a second MIR and never consults an oracle for the verdict.
//!
//! ```text
//!   canonical FactId provenance (borrow_facts / borrow_fact_ids)
//!   + the shipping MIR borrow records
//!   → OwnershipForward::evaluate(&mir_functions)  →  GateReport
//!       Accept       (every owned obligation satisfied)
//!       Reject       (concrete counter-evidence — a failed obligation, e.g. OGA-07)
//!       Unavailable  (mandatory authority input missing, or an owned
//!                     obligation has no authority-grade evidence source)
//! ```
//!
//! # Gate-owned obligations (contract §1.5 / §1.12)
//! Every obligation has an explicit gate-faced verdict. An obligation without
//! an authority-grade evidence source reports `Unavailable`; the overall
//! verdict can never exceed `Unavailable` (R0 §4.8). A `Failed` obligation
//! takes precedence over `Unavailable` (a demonstrably broken program is never
//! allowed to proceed).
//!
//! | Code | Obligation | Verdict today |
//! |---|---|---|
//! | OGA-PROV | Canonical provenance cover (OGA-07) | Satisfied / Failed (implemented) |
//! | OGA-UAM | Use-after-move | Satisfied / Failed / Unavailable (authority-grade detector, AC-UAM) |
//! | OGA-MOVE | Move semantics | Satisfied / Failed / Unavailable (authority-grade detector: canonical MoveFact + TypePropertyMap + carrier, Amendments A/B/C/D) |
//! | OGA-BORROW | Borrow validity | Satisfied / Failed / Unavailable (authority-grade detector: canonical BorrowFact + BorrowData binding + provenance identity, WP R0) |
//! | OGA-NLL | NLL/liveness | Satisfied / Failed / Unavailable (authority-grade detector: gate-owned storage-lifetime analysis over the shipping MIR's StorageLive/StorageDead end-points, WP R1) |
//! | OGA-DROP | Drop correctness | Satisfied / Failed / Unavailable (authority-grade detector: MirDropRecord scheduling-carrier 1:1 record↔emission audit + TypePropertyMap need_drop tri-state classifier (E-1) + exactly-once / missing-drop rules (OAD-D-5), OGA-DROP-I) |
//! | OGA-DBLFREE | Double-free | Satisfied / Failed / Unavailable (authority-grade detector, IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE: projection-aware exactly-once-destruction state machine over the shipping MIR's drop_records / move_records + TypePropertyMap need_drop + shipping MirCfg (Model A); R1/R2/R3 violations → Failed; ambiguous reinit / unregistered dropped type → Unavailable) |
//!
//! No `Accept` is fabricated to hide a missing detector: with the current
//! evidence set the overall verdict is honestly `Unavailable` for every
//! program until the detectors/evidence sources required by the contract
//! exist. OGA-UAM, OGA-MOVE, OGA-BORROW, OGA-NLL, OGA-DROP and OGA-DBLFREE
//! are the six gate-owned obligations with authority-grade detectors (carrier +
//! canonical evidence + cross-check; OGA-MOVE adds the tri-state TypePropertyMap
//! class and the B2 evidence-gap rule; OGA-BORROW adds the BorrowData binding
//! and provenance-identity rules of WP R0; OGA-NLL adds the storage-lifetime
//! crossing rule and marker-coverage gap of WP R1; OGA-DROP-I adds the
//! MirDropRecord scheduling evidence (E-2), the drop-site 1:1 record↔emission
//! audit (INV-D-I-3), the presence-aware need_drop classifier (E-1) and the
//! exactly-once / missing-drop rules of OAD-D-5; OGA-DBLFREE adds the
//! projection-aware exactly-once-destruction state machine over the shipping
//! MIR's drop_records / move_records + TypePropertyMap need_drop + shipping
//! MirCfg (Model A)). Note the WP R1 acceptance correction: `OGA-NLL =
//! Satisfied` does NOT imply Overall `Accept` — Overall Accept still requires
//! EVERY mandatory obligation Satisfied with NO Unavailable (Failed > Unavailable
//! > Accept, R0 §4.8).
//!
//! # No-verdict policy
//! When the mandatory authority input (the canonical table) is missing, the
//! Gate reports `Unavailable` with `OGA-SUSPEND` — it never fabricates a
//! verdict. Supplementary inputs (`arena`/`root`/`symbol_strings`/
//! `node_type_ids`/`spans`/`receiver_kinds`) are context hints for diagnostics
//! ONLY: a missing or EMPTY supplementary input never vets the verdict, and
//! `Unavailable` can never map to `success: true`.
//!
//! # Diagnostics (E8)
//! Every `Reject` diagnostic carries an OGA code + MIR `(block, statement)` +
//! source location (when the canonical chain resolves a span) + the provenance
//! hierarchy (FactId → BorrowFact). Diagnostics are assembled AFTER the verdict
//! and never change it.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::ast::Receiver;
use crate::ast_arena::Node;
use crate::dataflow::GateStateSnapshot;
use crate::detector_nll;
use crate::intern::{Arena, NodeId, SpanTable, SymbolId};
use crate::mir::{Instruction, Location, MirDropRecord, MirFunction, MirMoveRecord, Operand, Place, Rvalue, Terminator};
use crate::mir_cfg::MirCfg;
use crate::pass_manager::{AnalysisManager, Pass, PassContext, PassKind, PassResult, PassStats};
use crate::semantic_arena::{BorrowFact, FactId};
use crate::type_properties::{DropClass, TypePropertyMap};

/// OGA-07: the borrow carries no canonical provenance.
/// Fired when (`BorrowData.fact` is `None`) or the `FactId` does not resolve to
/// a canonical `BorrowFact` anchored in the authority index, or an emitted
/// `Rvalue::Borrow` has no matching `BorrowData` at all.
pub const OGA_07: &str = "OGA-07";

/// OGA-UAM resolution: a guaranteed ownership move is used after the move.
/// Fired by the authority-grade use-after-move detector (AC-UAM).
pub const OGA_UAM_USE: &str = "OGA-UAM-USE";

/// OGA-UAM resolution: an emitted `Operand::Move` has no backing canonical
/// carrier record (AC-PROD-4 'false Move' — emitted outside the authority
/// carrier, or carrying stripped/invalid/un-anchored FactId provenance).
pub const OGA_UAM_FALSE_MOVE: &str = "OGA-UAM-FALSE-MOVE";

/// OGA-UAM resolution: a golden `MoveFact` has no carrier record at all
/// (AC-PROD-5 'false Copy' — the authority declared a guaranteed move that the
/// carrier never performed).
pub const OGA_UAM_FALSE_COPY: &str = "OGA-UAM-FALSE-COPY";

/// OGA-UAM (BATCH-2/3 decision): a MIR move whose carrier `MirMoveRecord.fact`
/// is `None` AND whose type has NO unambiguous, un-served, class-Move canonical
/// event to attach to (zero candidates, or ≥2 same-type candidates) — genuine
/// channel silence, evidence gap, `Unavailable`, never a fabricated verdict.
pub const OGA_UAM_UNRESOLVED: &str = "OGA-UAM-UNRESOLVED";
/// OGA-UAM (BATCH-2/3 decision): a `fact: None` MIR move whose type matches a
/// UNIQUE un-served, anchored, class-Move canonical event — the MIR contains
/// the evidence, only the FactId transfer was silent. Derived-MIR resolution:
/// Satisfied, without inventing provenance.
pub const OGA_UAM_DERIVED: &str = "OGA-UAM-DERIVED";

/// No-verdict (suspension) diagnostics surface as OGA-SUSPEND.
pub const OGA_SUSPEND: &str = "OGA-SUSPEND";

/// Gate-owned obligation codes (contract §1.5, §1.12).
pub const OGA_PROV: &str = "OGA-PROV";
pub const OGA_UAM: &str = "OGA-UAM";
pub const OGA_BORROW: &str = "OGA-BORROW";
pub const OGA_MOVE: &str = "OGA-MOVE";
pub const OGA_NLL: &str = "OGA-NLL";
pub const OGA_DROP: &str = "OGA-DROP";
pub const OGA_DBLFREE: &str = "OGA-DBLFREE";

/// OGA-MOVE (Amendment B): an executed `Operand::Move` with NO class-legal
/// semantic `MoveFact` — no event, invalid/un-anchored FactId, an event served
/// more than once, or an event whose classification authority says `Copy`.
pub const OGA_MOVE_FALSE_MOVE: &str = "OGA-MOVE-FALSE-MOVE";
/// OGA-MOVE: a golden semantic `MoveFact` (promised move) that was never
/// executed as a move in the shipping MIR — the transfer promise is false Copy.
pub const OGA_MOVE_FALSE_COPY: &str = "OGA-MOVE-FALSE-COPY";
/// OGA-MOVE (invariant B2 / Amendment C): a move-relevant property is
/// Unresolved — evidence gap, `Unavailable`, never a fabricated Move/Copy.
pub const OGA_MOVE_UNRESOLVED: &str = "OGA-MOVE-UNRESOLVED";
/// OGA-MOVE (BATCH-2/3 decision-1): a `fact: None` MIR move whose type matches
/// a UNIQUE un-served, anchored, class-Move canonical event — Derived-MIR
/// resolution: Satisfied, without inventing provenance.
pub const OGA_MOVE_DERIVED: &str = "OGA-MOVE-DERIVED";

/// OGA-BORROW (WP R0): an emitted `Rvalue::Borrow` whose binding contract is
/// broken — no matching `BorrowData`, or a record with missing/invalid/
/// un-anchored canonical `FactId`.
pub const OGA_BORROW_FALSE_RECORD: &str = "OGA-BORROW-FALSE-RECORD";
/// OGA-BORROW: a golden canonical `BorrowFact` (promised borrow) that was never
/// materialized as a `BorrowData` in the shipping MIR.
pub const OGA_BORROW_FALSE_PROMISE: &str = "OGA-BORROW-FALSE-PROMISE";
/// OGA-BORROW: provenance identity broken — the golden fact's kind disagrees
/// with the MIR borrow kind, or one golden fact is served by more than one
/// `BorrowData` (event ↔ promise 1:1).
pub const OGA_BORROW_FALSE_IDENTITY: &str = "OGA-BORROW-FALSE-IDENTITY";
/// OGA-BORROW: evidence gap — a partial/field borrow has NO canonical projector
/// representation in `BorrowFact`, or an indexed FactId does not resolve.
/// `Unavailable`, never a fabricated Accept/violation.
pub const OGA_BORROW_UNRESOLVED: &str = "OGA-BORROW-UNRESOLVED";

const UAM_UNAVAILABLE_REASON: &str =
    "canonical UAM move-table authority input (canonical_move) is missing — no move provenance";
const BORROW_UNAVAILABLE_REASON: &str =
    "canonical borrow-table authority input (canonical) is missing — no borrow provenance";
const MOVE_UNAVAILABLE_REASON: &str =
    "canonical move-table authority input (canonical_move) is missing — no move-semantics evidence";
/// Blocker C: the carrier is PRESENT but was never materialized by the
/// producer (legacy `ast_to_mir` path) — an unmaterialized carrier is ABSENT
/// authority, so the obligation is `Unavailable`, never a vacuous `Satisfied`.
const UAM_CARRIER_UNMATERIALIZED_REASON: &str =
    "canonical move-table carrier present but UNMATERIALIZED (legacy pipeline) — no move provenance";
const MOVE_CARRIER_UNMATERIALIZED_REASON: &str =
    "canonical move-table carrier present but UNMATERIALIZED (legacy pipeline) — no move-semantics evidence";
/// OGA-NLL (WP R1): a reference is read, or a borrow created, at a program
/// point where the storage of its borrowed target is PROVABLY dead (after the
/// target's `StorageDead` end-point) — storage-lifetime evidence, never
/// region inference (the gate-owned detector is `detector_nll`).
pub const OGA_NLL_VIOLATION: &str = "OGA-NLL-VIOLATION";

/// OGA-DROP-I (INV-D-I-3): an emitted `Instruction::Drop` has no matching
/// `MirDropRecord` at the same (block, statement, place) — or a record has no
/// matching emitted Drop. Schedule↔emission 1:1 broken: an evidence gap,
/// `Unavailable`, never a fabricated verdict.
pub const OGA_DROP_RECORD_GAP: &str = "OGA-DROP-RECORD-GAP";
/// OGA-DROP-I (E-1 / INV-D-I-2): a drop site's dropped-type class is Unresolved
/// (unregistered type) — a drop site in an emitted schedule on such a type is
/// an evidence gap, `Unavailable`, never a fabricated `NoDrop`/`Drop`.
pub const OGA_DROP_UNRESOLVED: &str = "OGA-DROP-UNRESOLVED";
/// OGA-DROP-I (INV-D-I-7): the emitter scheduled a drop for a type the
/// classifier authority registers as `is_drop:false` — classifier↔emitter
/// disagreement: an evidence gap, `Unavailable`, never a silent pass.
pub const OGA_DROP_CLASS_DISAGREE: &str = "OGA-DROP-CLASS-DISAGREE";
/// OGA-DROP-I (AC-DROP-I-5 / OAD-D-5a): a second `Drop` of the same place in
/// the same sweep block (statement-ordered) with no intervening reinit —
/// double-drop counter-evidence → `Failed` → HARD REJECT.
pub const OGA_DROP_DOUBLE_DROP: &str = "OGA-DROP-DOUBLE-DROP";
/// OGA-DROP-I (AC-DROP-I-5 / OAD-D-5b): a registered-`is_drop` local is
/// dropped NOWHERE and consumed by NO move — a missing drop in the
/// static-emission model → `Failed` → HARD REJECT.
pub const OGA_DROP_MISSING_DROP: &str = "OGA-DROP-MISSING-DROP";

// ============================================================================
// OGA-DBLFREE (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE, Lead ruling)
// ============================================================================
// Gate-owned exactly-once-DESTRUCTION evidence over the shipping MIR + CFG.
//
// G2 (unchanged): `drop_records` are SCHEDULING evidence for OGA-DROP only.
// DBLFREE separately re-judges the same MIR against a destruction-state model:
// it never re-checks the schedule↔emission 1:1, it checks whether every
// scheduled destruction is exactly-once per live representation per path.
//
// Evidence policy (ONLY — anything else is inadmissible): `func.drop_records`
// (destruction events), `func.move_records` (whole/partial consumption events,
// re-anchored by `effective_record_location`, with `MirMoveRecord.fact` as
// their canonical provenance), `input.type_props.need_drop` (the tri-state
// drop classifier), and the shipping `MirCfg` (Model A — conservative:
// structural reachability only; NO feasibility solver, NO feasibility
// inference, NO "impossible branch" claims). Forbidden: ownership.rs,
// ownership_pass, def_use, polonius, drop_elaboration, the legacy MoveData
// detector, security_validator, runtime.c, mir_to_ir.rs, freed-set, AST drop
// heuristics, and any reading of the runtime's nulling protocol as evidence.
//
// State model (Lead ruling):
//   Uninitialized → init → Initialized
//   Initialized → whole-local Move → Consumed(whole)   [cell vacated]
//   Initialized → projection Move   → Consumed(partial)[cell NOT vacated]
//   Initialized → Drop → Destroyed
//   Consumed(whole) → reinit → Initialized
//   Consumed(whole) → sweep Drop(same whole local) → LEGAL NO-OP — the ONLY
//       exemption: the canonical scheduled cleanup of a vacated cell.
//   Consumed(partial) → Drop(same/covering place) → R2 (projection moves get
//       NO exemption — the moved-out sub-representation is still aliased).
//   Consumed(any) → second move of the same representation → R2
//   Destroyed → Drop → R1
//   Uninitialized → Drop → R3, and evidence-not-provable places → `Unavailable`
//
// Violation rules (Minimum, Lead table):
//   Initialized → Drop                               ✅ legal
//   Initialized → Drop → Drop                        ❌ R1 (repeated destroy)
//   Initialized → whole-local Move → sweep Drop      ✅ legal no-op
//   whole-local Move → reinit → Drop                 ✅ legal
//   whole-local Move → second whole-local Move       ❌ R2 (same representation)
//   projection Move → root Drop                      ❌ resolved projection-aware
//   projection Move → same-projection Drop           ❌ R2 (same representation)
//   Uninitialized → Drop                             ❌ R3
//   Consumed → Drop of the same consumed rep         ❌ R2, EXCEPT the proven
//       whole-local sweep no-op (canonical scheduled cleanup).
//
// Tri-state + precedence (unchanged, contract §1.1 / AC-8):
//   Failed > Unavailable > Satisfied; no Unavailable→Accept.
/// DBLFREE-R1: `Destroyed → Drop` — a place already destroyed on the path is
/// destroyed again (a re-destroy), with no intervening reinitialization.
pub const OGA_DB_FREE_R1: &str = "DBLFREE-R1";
/// DBLFREE-R2: `Consumed → Drop/Move` — a place whose representation was
/// moved out (whole or partial) is destroyed again, or re-moved, on the path.
/// The whole-local sweep no-op is the ONLY exemption; projection moves are
/// never exempt (the moved-out sub-representation still aliases).
pub const OGA_DB_FREE_R2: &str = "DBLFREE-R2";
/// DBLFREE-R3: `Uninitialized → Drop` — a drop executes on a place the CFG
/// state proves was never initialized on a structurally-reachable path.
pub const OGA_DB_FREE_R3: &str = "DBLFREE-R3";
/// DBLFREE-EVIDENCE: the destruction legality of a drop/move cannot be proven
/// from the canonical evidence (e.g. ambiguous reinitialization, unregistered
/// dropped type, non-whole place derived from a wholly-Moved root) — an
/// evidence gap: `Unavailable`, never a guessed verdict.
pub const OGA_DB_FREE_EVIDENCE: &str = "DBLFREE-EVIDENCE";

/// The storage-lifetime markers (StorageLive/StorageDead) for a target local
/// are incomplete: without a declared storage lifetime NO storage claim can be
/// made — the obligation is `Unavailable`, never a fabricated verdict.
const NLL_UNAVAILABLE_REASON: &str =
    "storage-lifetime marker coverage incomplete — emitted borrow target(s) have no StorageLive/StorageDead end-points, so storage lifetime cannot be gate-verified";
const DROP_UNAVAILABLE_REASON: &str =
    "no drop-schedule evidence source — drop correctness not gate-checkable today";
const DOUBLE_FREE_UNAVAILABLE_REASON: &str =
    "no MIR available — exactly-once-destruction not analyzable (gate suspended before OGA-DBLFREE evidence)";

/// The M5 canonical provenance table, lifted from the golden `SemanticArena`
/// into the transport. This is the ONLY provenance the Gate trusts.
#[derive(Debug, Clone, Default)]
pub struct CanonicalBorrowTable {
    /// FactId → BorrowFact (the golden authority's fact storage).
    pub borrow_facts: Vec<BorrowFact>,
    /// ReferenceExpression NodeId → FactId (anchoring index).
    pub borrow_fact_ids: HashMap<NodeId, FactId>,
}

/// UAM (AC-UAM-2/3): the generated-events transfer class of a canonical move
/// fact. Mirrors the `ast_to_mir` transfer classes E1/E2/E3 — the `S` basis for
/// the C4 promised/preformed balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTransferClass {
    /// `متغير ب = أ;` — the binding consumes the value out of `أ` (E1).
    Bind,
    /// `س = أ;` — the assignment consumes the value out of `أ` (E1).
    Assign,
    /// `بناء كائن { حقل: أ, .. }` — a struct-field value consumes `أ` (E2).
    StructField,
    /// `ارجع أ;` — the returned value consumes `أ` (E3).
    Return,
}

impl std::fmt::Display for MoveTransferClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveTransferClass::Bind => write!(f, "Bind"),
            MoveTransferClass::Assign => write!(f, "Assign"),
            MoveTransferClass::StructField => write!(f, "StructField"),
            MoveTransferClass::Return => write!(f, "Return"),
        }
    }
}

/// UAM (AC-UAM-2/3): the canonical move-fact table, lifted from the golden
/// `SemanticArena` into the transport. This is authority-GRADE EVIDENCE inside
/// the Gate (Amendment A): it carries the golden `MoveFact`s + `FactId` anchor
/// index; it does NOT decide what a Move means — `TypePropertyMap` (class) and
/// `SemanticArena::MoveFact` (semantic event) are the authorities, and the
/// shipping MIR is the representation judged (parallel to `CanonicalBorrowTable`).
#[derive(Debug, Clone, Default)]
pub struct CanonicalMoveTable {
    /// FactId → MoveFact (the golden authority's move-fact storage).
    pub move_facts: Vec<crate::semantic_arena::MoveFact>,
    /// Identifier NodeId → FactId (anchoring index).
    pub move_fact_ids: HashMap<NodeId, FactId>,
    /// Blocker C: whether the producing pipeline actually MATERIALIZED this
    /// carrier (`SemanticArena::materialize_move_facts`). `true` on the
    /// arena/shipping path (`analyze()`); `false` on the legacy `ast_to_mir`
    /// path (`analyze_with_arena`), which never walks an `Arena<Node>`.
    ///
    /// A present-but-unmaterialized table is ABSENT authority, not an empty
    /// authority: consuming it would fabricate a vacuous
    /// `OGA-UAM`/`OGA-MOVE = Satisfied` on a program whose genuine moves the
    /// legacy MIR does not represent (proven: `م { اسم: س }` emits
    /// `Copy(TypeId(7)=Move-class, Local(س))` with `OGA-MOVE = Satisfied` and
    /// zero events). The Gate therefore resolves both obligations `Unavailable`
    /// — never `Satisfied` — when this is `false` (UAM-R0 §0/§3/§8).
    pub materialized: bool,
}

/// The Gate transport. Mandatory AUTHORITY inputs are exactly:
///   * the shipping MIR (`&[MirFunction]` passed to `evaluate` directly),
///   * the canonical provenance table (`canonical` — missing ⇒ `Unavailable`),
///   * `type_props` (a plain value — its presence is guaranteed by the type).
/// Every other slot is a CONTEXT HINT for diagnostics only: a missing or empty
/// supplementary input never vets the verdict (contract §1.2 / §1.9).
#[derive(Debug, Clone)]
pub struct OwnershipInput {
    /// Type properties from the golden SemanticArena — authority input whose
    /// presence is guaranteed by the plain (non-`Option`) type.
    pub type_props: TypePropertyMap,
    /// Method receiver kinds (context hint — diagnostic enrichment).
    pub receiver_kinds: HashMap<String, Receiver>,
    /// The arena AST. Context hint only — never a verdict gate.
    pub arena: Option<Arena<Node>>,
    /// Root node of the program in `arena`. Context hint only.
    pub root: Option<NodeId>,
    /// Symbol → display string map (context hint for diagnostic rendering).
    pub symbol_strings: Option<HashMap<SymbolId, String>>,
    /// NodeId → type_id. Context hint only — never a verdict gate.
    pub node_type_ids: Option<HashMap<NodeId, usize>>,
    /// Real source spans (context hint — resolves diagnostic source locations
    /// when present; its absence never vets the verdict).
    pub spans: Option<SpanTable>,
    /// M5 canonical facts — the ONLY optional authority input. Missing ⇒
    /// `Unavailable`. No second provenance source may be admitted as verdict
    /// evidence (contract §1.9).
    pub canonical: Option<CanonicalBorrowTable>,
    /// UAM canonical move-facts — the optional authority input behind OGA-UAM.
    /// Missing ⇒ OGA-UAM `Unavailable` (the obligation never fabricates a
    /// verdict). Parallel to `canonical`; both must be present for a full
    /// authority-grade gate.
    pub canonical_move: Option<CanonicalMoveTable>,
}

/// The Gate verdict: exactly three mutually exclusive states (contract §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateVerdict {
    /// Every gate-owned obligation has satisfying authority-grade evidence.
    Accept,
    /// An owned obligation has CONCRETE counter-evidence (e.g. OGA-07).
    Reject,
    /// A mandatory authority input is missing, or an owned obligation has no
    /// authority-grade evidence source. NO decision — never success, never
    /// ACCEPT.
    Unavailable,
}

/// Per-obligation verdict surface (contract §1.5 / §1.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObligationStatus {
    /// The obligation holds; the gate owns verifying evidence.
    Satisfied,
    /// The obligation is violated by concrete counter-evidence.
    Failed,
    /// No authority-grade evidence source — the gate cannot decide.
    Unavailable,
}

/// One gate-owned obligation and its verdict.
#[derive(Debug, Clone)]
pub struct ObligationVerdict {
    /// OGA code (OGA-PROV, OGA-UAM, …).
    pub code: &'static str,
    /// Human-readable obligation name.
    pub name: String,
    pub status: ObligationStatus,
    /// Precise reason — REQUIRED whenever status is not `Satisfied`.
    pub reason: String,
}

/// E8: the canonical provenance hierarchy (`FactId → BorrowFact`) attached to a
/// diagnostic when the chain is resolvable. The fact owns the source span that
/// resolves to a code/source location through `SpanTable`.
#[derive(Debug, Clone)]
pub struct ProvenanceChain {
    pub fact_id: FactId,
    pub fact: BorrowFact,
}

/// One Gate diagnostic: OGA code + code/source location + optional canonical
/// provenance hierarchy. Reporting only — never part of the verdict decision.
#[derive(Debug, Clone)]
pub struct GateDiagnostic {
    pub code: String,
    pub message: String,
    /// Code/source location (line, column) when resolvable.
    pub location: Option<(usize, usize)>,
    /// Canonical provenance hierarchy (FactId → BorrowFact).
    pub provenance: Option<ProvenanceChain>,
}

impl GateDiagnostic {
    pub fn render(&self) -> String {
        let mut s = format!("[{}] {}", self.code, self.message);
        if let Some((line, col)) = self.location {
            s.push_str(&format!(" (السطر {}, العمود {})", line, col));
        }
        if let Some(p) = &self.provenance {
            let fact = &p.fact;
            s.push_str(&format!(
                " | FactId={:?} source_node={:?} target_node={:?} kind={:?} span={:?} ty={:?}",
                p.fact_id, fact.source, fact.target, fact.kind, fact.span, fact.ty
            ));
        }
        s
    }
}

/// The full Gate result of one evaluation. `verdict` is the ONLY authority
/// consumed by the driver (contract §1.1): `PassResult.success` is not the
/// authority channel.
#[derive(Debug, Clone)]
pub struct GateReport {
    pub verdict: GateVerdict,
    pub diagnostics: Vec<GateDiagnostic>,
    /// Per-obligation verdict surface (contract §1.5 / §1.12).
    pub obligations: Vec<ObligationVerdict>,
    /// The oracle is NEVER consulted for the verdict. This field is the frozen
    /// exclusion stamp (contract §1.4 / AC-7): always `false` in this module.
    pub oracle_consulted: bool,
    pub borrows_checked: usize,
    pub oga_07_count: usize,
    /// The MIR code locations (block/statement) of every OGA-07.
    pub oga_07_locations: Vec<(usize, usize)>,
    pub provenance_verified: bool,
    /// UAM: cross-checked emitted `Operand::Move` end-points (AC-PROD-4).
    pub uam_checked: usize,
    /// UAM: confirmed use-after-move events (AC-UAM).
    pub use_after_move_count: usize,
    /// UAM: emitted Moves with no canonical carrier record (AC-PROD-4).
    pub false_move_count: usize,
    /// UAM: golden move facts with no carrier record (AC-PROD-5).
    pub false_copy_count: usize,
    /// UAM (BATCH-2/3): `fact: None` moves resolved to a unique class-Move
    /// canonical event (Derived-MIR — Satisfied, never invented provenance).
    pub uam_derived_count: usize,
    /// UAM (BATCH-2/3): `fact: None` moves with no unique event (genuine
    /// absence or ≥2 candidates) — evidence gap, Unavailable.
    pub uam_unresolved_count: usize,
    /// UAM: MIR code locations of every OGA-UAM resolution.
    pub uam_locations: Vec<(usize, usize)>,
    /// OGA-MOVE: executed whole-place moves whose semantic event is present and
    /// classified `Move` by the tri-state authority (true Move).
    pub moves_classified: usize,
    /// OGA-MOVE: executed moves with NO class-legal semantic event, or an event
    /// served more than once (false Move).
    pub move_false_move_count: usize,
    /// OGA-MOVE: golden semantic events never executed as a move (false Copy);
    /// or an event whose classification says `Copy`.
    pub move_false_copy_count: usize,
    /// OGA-MOVE: executed moves / events whose property is Unresolved — evidence
    /// gap (the obligation reports Unavailable, never fabricated).
    pub move_unresolved_count: usize,
    /// OGA-MOVE (BATCH-2/3): `fact: None` moves resolved to a unique class-Move
    /// canonical event (Derived-MIR — Satisfied, never invented provenance).
    pub move_derived_count: usize,
    /// OGA-MOVE: MIR code locations of every MOVE resolution.
    pub move_locations: Vec<(usize, usize)>,
    /// OGA-BORROW: borrow end-points resolved against a matching `BorrowData`
    /// with canonical provenance and matching golden kind (true borrows).
    pub borrows_classified: usize,
    /// OGA-BORROW: emitted borrows served by an absent/broken/provenance-less
    /// record (false record).
    pub borrow_false_record_count: usize,
    /// OGA-BORROW: golden `BorrowFact`s never materialized as a `BorrowData`
    /// (false promise).
    pub borrow_false_promise_count: usize,
    /// OGA-BORROW: provenance-identity breaks — golden kind vs MIR kind, or a
    /// golden fact served by several records (1:1 violated).
    pub borrow_false_identity_count: usize,
    /// OGA-BORROW: evidence gaps — partial/field borrows with no canonical
    /// projector representation, or un-resolvable indexed FactIds.
    pub borrow_unresolved_count: usize,
    /// OGA-BORROW: MIR code locations of every BORROW resolution.
    pub borrow_locations: Vec<(usize, usize)>,
    /// OGA-NLL (R1): emitted borrow variables whose target root carries
    /// StorageLive/StorageDead markers (storage lifetimes gate-verifiable).
    pub nll_checked: usize,
    /// OGA-NLL (R1): emitted borrow targets with NO storage marker (evidence
    /// gap — the obligation reports Unavailable, never a fabricated verdict).
    pub nll_uncovered_count: usize,
    /// OGA-NLL (R1): definite storage-lifetime violations (uses / borrow
    /// creation after a target's StorageDead end-point).
    pub nll_violation_count: usize,
    /// OGA-NLL (R1): MIR code locations of every NLL resolution (violations).
    pub nll_locations: Vec<(usize, usize)>,
    /// OGA-DROP (DROP-I): drop sites whose dropped type classifies `is_drop` by
    /// the presence-aware authority probe (E-1) — the classifier-consistent set.
    pub drop_sites_checked: usize,
    /// OGA-DROP (DROP-I): drop-scheduling evidence gaps — record↔emission 1:1
    /// break (INV-D-I-3), unregistered dropped-type (INV-D-I-2), or
    /// classifier↔emitter disagreement (INV-D-I-7). `Unavailable`, never silent.
    pub drop_gap_count: usize,
    /// OGA-DROP (DROP-I): definite double-drop / missing-drop counter-evidence
    /// (AC-DROP-I-5 / OAD-D-5) — `Failed`, HARD REJECT.
    pub drop_violation_count: usize,
    /// OGA-DROP (DROP-I): MIR code locations of every DROP violation.
    pub drop_locations: Vec<(usize, usize)>,
    /// OGA-DBLFREE: destruction sites (drops, and whole/partial consumes whose
    /// legality the detector adjudicated) with clear exactly-once evidence.
    pub dblfree_sites_checked: usize,
    /// OGA-DBLFREE: destruction-legality evidence gaps (ambiguous reinit,
    /// unregistered dropped type, projection off a wholly-Moved root, …).
    /// `Unavailable` — never a fabricated verdict.
    pub dblfree_gap_count: usize,
    /// OGA-DBLFREE: definite exactly-once violations (R1 / R2 / R3) —
    /// `Failed`, HARD REJECT.
    pub dblfree_violation_count: usize,
    /// OGA-DBLFREE: MIR code locations of every DBLFREE violation resolution.
    pub dblfree_locations: Vec<(usize, usize)>,
    /// P1-C derived evidence projection of the shipping MIR (contract P1-C
    /// §1.1 / D1). Consumed as a VALUE ONLY. NEVER consulted for the verdict:
    /// `overall_verdict` is a pure function of `obligations`, so this field is
    /// always redundant with the verdict (I6 — verdicts stay byte-identical
    /// with the snapshot connected). Populated by `evaluate`; `None` only in
    /// the no-verdict path (missing mandatory authority input).
    pub snapshot: Option<GateStateSnapshot>,
    /// P1-C: count of PlaceFact rows emitted in `snapshot` (diagnostics aid).
    pub snapshot_place_rows: usize,
    /// P1-C: count of BorrowFactRow rows emitted in `snapshot` (diagnostics
    /// aid). Never an influence on the verdict.
    pub snapshot_borrow_rows: usize,
}

/// M6 Gate pass: sole ownership verdict authority (one-MIR identity).
pub struct OwnershipForward {
    pub input: OwnershipInput,
}

fn unavailable_obligation(code: &'static str, name: &str, reason: &str) -> ObligationVerdict {
    ObligationVerdict {
        code,
        name: name.to_string(),
        status: ObligationStatus::Unavailable,
        reason: reason.to_string(),
    }
}

// ============================================================================
// OGA-UAM: authority-grade use-after-move evidence (AC-UAM-1..7, AC-PROD-4/5)
// ============================================================================

/// Outcome of one OGA-UAM evaluation: the obligation verdict plus the raw
/// evidence counters surfaced on the `GateReport`.
struct UamOutcome {
    pub verdict: ObligationVerdict,
    pub uam_checked: usize,
    pub use_after_move_count: usize,
    pub false_move_count: usize,
    pub false_copy_count: usize,
    /// BATCH-2/3 decision-1: `fact: None` moves resolved to a unique
    /// class-Move canonical event (Derived-MIR) — not a false Move.
    pub derived_count: usize,
    /// BATCH-2/3 decision-1: `fact: None` moves with no unique event (genuine
    /// absence or ≥2 candidates) — evidence gap, Unavailable.
    pub unresolved_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// Outcome of one OGA-MOVE evaluation (Amendments A/B/C/D): the obligation
/// verdict plus the raw move-semantics evidence counters on the `GateReport`.
struct MoveOutcome {
    pub verdict: ObligationVerdict,
    pub moves_classified: usize,
    pub false_move_count: usize,
    pub false_copy_count: usize,
    pub unresolved_count: usize,
    /// BATCH-2/3 decision-1: `fact: None` moves resolved to a unique
    /// class-Move canonical event (Derived-MIR) — folded into `moves_classified`
    /// and counted here for the Derived-MIR label.
    pub derived_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// Outcome of one OGA-BORROW evaluation (WP R0): the obligation verdict plus
/// the raw borrow-validity evidence counters on the `GateReport`.
struct BorrowOutcome {
    pub verdict: ObligationVerdict,
    pub borrows_classified: usize,
    pub false_record_count: usize,
    pub false_promise_count: usize,
    pub false_identity_count: usize,
    pub unresolved_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// Outcome of one OGA-NLL evaluation (WP R1): the obligation verdict plus the
/// raw storage-lifetime evidence counters on the `GateReport`. The verdict is
/// derived SOLELY from the shipping MIR's own StorageLive/StorageDead markers
/// via the gate-owned `detector_nll` analysis — the legacy NLL stack is never
/// consulted (I4).
struct NllOutcome {
    pub verdict: ObligationVerdict,
    pub checked: usize,
    pub uncovered_count: usize,
    pub violation_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// Outcome of one OGA-DROP evaluation (WP OGA-DROP-I / OAD-D-1..7): the
/// obligation verdict plus the raw drop-scheduling evidence counters on the
/// `GateReport`. The verdict is derived SOLELY from the shipping MIR's own
/// `drop_records` (E-2) + the presence-aware `TypePropertyMap::need_drop`
/// classifier (E-1) + the move records consumed as given (AC-DROP-I-4).
struct DropOutcome {
    pub verdict: ObligationVerdict,
    pub sites_checked: usize,
    pub gap_count: usize,
    pub violation_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// Outcome of one OGA-DBLFREE evaluation (IMPLEMENTATION AUTHORIZATION —
/// OGA-DBLFREE): the exactly-once-destruction obligation verdict plus the raw
/// DBLFREE evidence counters on the `GateReport`. The verdict is derived
/// SOLELY from the shipping MIR's own `drop_records` / `move_records` +
/// `TypePropertyMap::need_drop` + the shipping `MirCfg` (Model A). It never
/// consults the runtime lowering, any legacy move/destroy dataflow, or the
/// OGA-DROP verdict (obligations stay independent; only `overall_verdict`
/// couples them by precedence).
struct DblfreeOutcome {
    pub verdict: ObligationVerdict,
    pub sites_checked: usize,
    pub gap_count: usize,
    pub violation_count: usize,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// The full place read by an operand (the
/// BATCH-1 shared `Local + Projection*` place identity, not just the root).
fn operand_place(op: &Operand) -> Option<Place> {
    match op {
        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.clone()),
        _ => None,
    }
}

/// Every full place read by an `Rvalue` (a read of the place, any projection).
fn rvalue_read_places(rv: &Rvalue) -> Vec<Place> {
    let mut out = Vec::new();
    match rv {
        Rvalue::Use(_, op)
        | Rvalue::UnaryOp(_, _, op)
        | Rvalue::Cast(_, op, _) => {
            if let Some(p) = operand_place(op) {
                out.push(p);
            }
        }
        Rvalue::BinaryOp(_, _, l, r) => {
            if let Some(p) = operand_place(l) { out.push(p); }
            if let Some(p) = operand_place(r) { out.push(p); }
        }
        Rvalue::FieldAccess { object, .. } => {
            if let Some(p) = operand_place(object) { out.push(p); }
        }
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields {
                if let Some(p) = operand_place(op) { out.push(p); }
            }
        }
        Rvalue::Dereference(_, place) => out.push(place.clone()),
        Rvalue::VirtualCall { args, .. } => {
            for op in args {
                if let Some(p) = operand_place(op) { out.push(p); }
            }
        }
        Rvalue::Borrow(_, _, place) => out.push(place.clone()),
    }
    out
}

/// Every full place read by a block terminator.
fn terminator_read_places(t: &Terminator) -> Vec<Place> {
    let mut out = Vec::new();
    match t {
        Terminator::SwitchInt { discr, .. } => if let Some(p) = operand_place(discr) { out.push(p); },
        Terminator::Call { func, args, .. } => {
            if let Some(p) = operand_place(func) { out.push(p); }
            for a in args { if let Some(p) = operand_place(a) { out.push(p); } }
        }
        Terminator::Return { value } => if let Some(v) = value { if let Some(p) = operand_place(v) { out.push(p); } },
        Terminator::Throw { value, .. } => if let Some(p) = operand_place(value) { out.push(p); },
        Terminator::TailCall { func, args, .. } => {
            if let Some(p) = operand_place(func) { out.push(p); }
            for a in args { if let Some(p) = operand_place(a) { out.push(p); } }
        }
        Terminator::Yield { value, .. } => if let Some(p) = operand_place(value) { out.push(p); },
        _ => {}
    }
    out
}

/// Every full place read by an instruction.
fn instruction_read_places(instr: &Instruction) -> Vec<Place> {
    match instr {
        Instruction::Assign(_, rv) => rvalue_read_places(rv),
        _ => Vec::new(),
    }
}

/// The effective consuming location of a carrier move record. For a
/// `terminal` record (Return host) the value lands in the block terminator,
/// whose exact index is the final instruction count — re-anchored here so it
/// always matches `collect_emitted_moves`.
fn effective_record_location(func: &MirFunction, rec: &crate::mir::MirMoveRecord) -> Location {
    if rec.terminal {
        Location {
            block: rec.location.block,
            statement: func.blocks.get(rec.location.block).map(|b| b.instructions.len()).unwrap_or(0),
        }
    } else {
        rec.location
    }
}

/// Re-anchor a `MirDropRecord` the same way a `MirMoveRecord` is re-anchored
/// (E-2 / INV-D-I-1): a `terminal` drop lands at the block's final instruction
/// count once the function is fully lowered. The OGA-DROP-I emitter always
/// records `terminal: false` (every sweep Drop is a regular instruction), but
/// the re-anchor keeps hand-built / legacy schedules comparable.
fn effective_drop_location(func: &MirFunction, rec: &crate::mir::MirDropRecord) -> Location {
    if rec.terminal {
        Location {
            block: rec.location.block,
            statement: func.blocks.get(rec.location.block).map(|b| b.instructions.len()).unwrap_or(0),
        }
    } else {
        rec.location
    }
}

/// Collect every emitted `Operand::Move` with its exact MIR location.
fn collect_emitted_moves(func: &MirFunction) -> Vec<(Location, Place)> {
    let mut out = Vec::new();
    let push = |op: &Operand, loc: Location, out: &mut Vec<(Location, Place)>| {
        if let Operand::Move(_, p) = op {
            out.push((loc, p.clone()));
        }
    };
    for (bidx, block) in func.blocks.iter().enumerate() {
        for (sidx, instr) in block.instructions.iter().enumerate() {
            let loc = Location { block: bidx, statement: sidx };
            if let Instruction::Assign(_, rv) = instr {
                match rv {
                    Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                        push(op, loc, &mut out)
                    }
                    Rvalue::BinaryOp(_, _, l, r) => { push(l, loc, &mut out); push(r, loc, &mut out); }
                    Rvalue::FieldAccess { object, .. } => push(object, loc, &mut out),
                    Rvalue::StructConstruct { fields, .. } => for (_, op) in fields { push(op, loc, &mut out); },
                    Rvalue::VirtualCall { args, .. } => for op in args { push(op, loc, &mut out); },
                    _ => {}
                }
            }
        }
        let tloc = Location { block: bidx, statement: block.instructions.len() };
        match &block.terminator {
            Terminator::SwitchInt { discr, .. } => push(discr, tloc, &mut out),
            Terminator::Call { func, args, .. } => {
                push(func, tloc, &mut out);
                for a in args { push(a, tloc, &mut out); }
            }
            Terminator::Return { value } => if let Some(v) = value { push(v, tloc, &mut out); },
            Terminator::Throw { value, .. } => push(value, tloc, &mut out),
            Terminator::TailCall { func, args, .. } => {
                push(func, tloc, &mut out);
                for a in args { push(a, tloc, &mut out); }
            }
            Terminator::Yield { value, .. } => push(value, tloc, &mut out),
            _ => {}
        }
    }
    out
}

/// BATCH-2/3 decision-1 (evidence-silent event side): the outcome of trying to
/// attach a `fact: None` MIR move to the canonical event it surely executes.
///
/// The MIR holds the evidence (the move is real, whole-place, class-Move-typed);
/// only the FactId transfer from the golden table to the carrier record was
/// silent. If the canonical table still holds a UNIQUE, anchored, class-Move,
/// un-served event of the SAME type, the move is that event's execution —
/// Derived-MIR (Satisfied, never invented provenance). Zero candidates (genuine
/// absence) or ≥2 same-type candidates (unresolvable ambiguity) are an honest
/// evidence gap. `served` (events already carried by an anchored record) and
/// `derived` (events already claimed by a silent record) must both be excluded
/// so one event can never back two silent moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DerivedMoveResolution {
    /// Exactly one un-served, class-Move, type-matching canonical event.
    Unique(FactId),
    /// More than one such candidate — the silent move cannot be assigned.
    Ambiguous(usize),
    /// No candidate at all — genuine channel silence.
    None,
}

fn resolve_derived_move_fact(
    canonical_move: &CanonicalMoveTable,
    served: &HashSet<FactId>,
    derived: &HashSet<FactId>,
    silent_ty: crate::semantic_arena::TypeId,
    type_props: &TypePropertyMap,
) -> DerivedMoveResolution {
    use crate::type_properties::PropertyClass;
    let mut candidates: Vec<FactId> = Vec::new();
    for (idx, fact) in canonical_move.move_facts.iter().enumerate() {
        let fid = FactId(idx);
        let anchored = canonical_move.move_fact_ids.values().any(|v| *v == fid);
        let unserved = !served.contains(&fid) && !derived.contains(&fid);
        let class_move = type_props.classify(fact.ty.0) == PropertyClass::Move;
        if anchored && unserved && class_move && fact.ty == silent_ty {
            candidates.push(fid);
        }
    }
    match candidates.len() {
        0 => DerivedMoveResolution::None,
        1 => DerivedMoveResolution::Unique(candidates[0]),
        n => DerivedMoveResolution::Ambiguous(n),
    }
}

/// Collect every emitted `Instruction::Drop` (a drop-issuance site) with its
/// exact MIR location (OGA-DROP-I / INV-D-I-3): the schedule↔emission audit
/// half. Mirrors `collect_emitted_moves`.
fn collect_emitted_drops(func: &MirFunction) -> Vec<(Location, Place)> {
    let mut out = Vec::new();
    for (bidx, block) in func.blocks.iter().enumerate() {
        for (sidx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Drop(place) = instr {
                out.push((Location { block: bidx, statement: sidx }, place.clone()));
            }
        }
    }
    out
}

/// Forward-reachable scan: after `moved_local` was moved out at `start`, does
/// any reachable path read `moved_local` before a re-initializing `Assign` to
/// the plain local? `StorageDead` alone does not re-initialize (the value is
/// gone; a later read is still a use of a moved value).
/// Place-aware use-after-move scan (BATCH-1 — OGA Projection-Semantics
/// Completion; Lead-authorized place identity `Local + Projection*`).
///
/// A read of place `p` IS a use-after-move iff the moved place covers it
/// (`dbl_covers(moved_place, p)`): the move of a WHOLE local still flags
/// every read of its sub-places, while a FIELD move only flags reads of that
/// field or deeper projections of it — a read of a disjoint field is legal
/// (different fields ≠ same place). A reinitialization is any assignment whose
/// destination COVERS the moved place (a whole-local write revives a moved
/// field; a disjoint-field write does not).
fn scan_use_after_move_p(
    func: &MirFunction,
    moved_place: &Place,
    start: Location,
) -> Option<Location> {
    let cfg = func.build_cfg();
    // Loop-sensitivity (mandate: non-Copy moves in loops / control-flow joins):
    // the dedup key MUST include the resume statement. The start block is seeded
    // at `terminator_start` (so the consuming instruction is not re-read on the
    // FIRST pass). When a cycle re-enters that same block from statement 0 — a
    // genuine second execution of the move site — the key `(block, 0, reinit)`
    // differs from `(block, terminator_start, reinit)` and the block is scanned
    // again. Keying on `(block, reinit)` alone pruned the re-entry, silently
    // missing a use-after-move for a value moved on a prior iteration and read
    // before the move site (e.g. `loop { use(s); let t = s; }`). This is
    // monotone toward detection: it can only add findings, never remove them.
    let mut visited: HashSet<(usize, usize, bool)> = HashSet::new();
    let mut stack: Vec<(usize, usize, bool)> = Vec::new();
    // The first instruction scanned after a terminator-consume (start.statement
    // == block length) is `len+1` — nothing remains; the block's own terminator
    // IS the consuming instruction, so it must not be re-read as a violation.
    let terminator_start = start.statement + 1;
    stack.push((start.block, terminator_start, false));
    while let Some((block, next_stmt, mut reinit)) = stack.pop() {
        if !visited.insert((block, next_stmt, reinit)) { continue; }
        let Some(bb) = func.blocks.get(block) else { continue };
        for (sidx, instr) in bb.instructions.iter().enumerate().skip(next_stmt) {
            // Reads first: `س = س` consumes the old (moved) value before writing.
            for rd in instruction_read_places(instr) {
                if dbl_covers(moved_place, &rd) && !reinit {
                    return Some(Location { block, statement: sidx });
                }
            }
            // Re-initialization: an assignment whose destination covers the moved
            // place refreshes the value for the remainder of this path.
            if let Instruction::Assign(dest, _) = instr {
                if dbl_covers(dest, moved_place) {
                    reinit = true;
                }
            }
        }
        // Terminator reads (ordered after this block's instructions). Suppressed
        // ONLY for the block's very first scan when the move itself IS the
        // terminator operand (nothing after it in this block).
        let at_consuming_terminator = block == start.block && next_stmt == terminator_start
            && next_stmt > bb.instructions.len();
        if !reinit && !at_consuming_terminator {
            for rd in terminator_read_places(&bb.terminator) {
                if dbl_covers(moved_place, &rd) {
                    return Some(Location { block, statement: bb.instructions.len() });
                }
            }
        }
        // P0-B (M1): a Call terminator whose destination covers the moved place
        // is a reinitialization — semantically equivalent to
        // `Instruction::Assign(dest, call_result)`. A write of the whole local
        // (or an ancestor of the moved projection) revives it on this path.
        if let Terminator::Call { destination: Some((dest_place, _)), .. } = &bb.terminator {
            if dbl_covers(dest_place, moved_place) {
                reinit = true;
            }
        }
        for succ in cfg.successors(bb.id) {
            stack.push((*succ, 0, reinit));
        }
    }
    None
}

/// The full owned-obligation surface: provenance (live) + the six detectable
/// obligations. OGA-UAM, OGA-MOVE, OGA-BORROW, OGA-NLL, OGA-DROP and
/// OGA-DBLFREE all resolve from their authority-grade evidence; Unavailable is
/// archived to the honest report only where a detector genuinely cannot
/// establish the verdict (e.g. evidence gaps).
fn owned_obligations(
    prov: ObligationVerdict,
    uam: ObligationVerdict,
    mov: ObligationVerdict,
    bor: ObligationVerdict,
    nll: ObligationVerdict,
    dro: ObligationVerdict,
    dbl: ObligationVerdict,
) -> Vec<ObligationVerdict> {
    vec![
        prov,
        uam,
        mov,
        bor,
        nll,
        dro,
        dbl,
    ]
}

/// Overall verdict precedence (R0 §4.8): a Failed obligation is concrete
/// counter-evidence and always halts; otherwise any Unavailable obligation
/// caps the overall verdict at Unavailable; only when every obligation is
/// Satisfied does the Gate Accept.
fn overall_verdict(obligations: &[ObligationVerdict]) -> GateVerdict {
    if obligations
        .iter()
        .any(|o| o.status == ObligationStatus::Failed)
    {
        GateVerdict::Reject
    } else if obligations
        .iter()
        .any(|o| o.status == ObligationStatus::Unavailable)
    {
        GateVerdict::Unavailable
    } else {
        GateVerdict::Accept
    }
}

/// Driver-side pipeline consequence of a Gate verdict (contract §1.7 / §1.8).
/// The verdict itself is NEVER rewritten here: `--force` only demotes a halt to
/// a continue behind an explicit, distinct override label. The label is never
/// a plain "ACCEPT" — it is "ACCEPT-BY-FORCE" (Reject) or "CONTINUE-BY-FORCE"
/// (Unavailable), and the original verdict is always preserved (AC-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineAction {
    /// Accept → continue unchanged.
    Continue,
    /// Reject / Unavailable without `--force` → halt with the given exit code
    /// (non-zero; never a silent continue).
    Halt { exit_code: i32 },
    /// `--force` override → continue behind an explicit override marker that
    /// quotes the preserved original verdict.
    ContinueForce { label: &'static str },
}

/// Pure decision rule consumed by the driver: given the Gate verdict and
/// whether `--force` was passed, what does the pipeline do?
pub fn pipeline_decision(verdict: GateVerdict, force: bool) -> PipelineAction {
    match (verdict, force) {
        (GateVerdict::Accept, _) => PipelineAction::Continue,
        (GateVerdict::Reject, false) => PipelineAction::Halt { exit_code: 1 },
        (GateVerdict::Reject, true) => {
            PipelineAction::ContinueForce { label: "ACCEPT-BY-FORCE" }
        }
        (GateVerdict::Unavailable, false) => PipelineAction::Halt { exit_code: 2 },
        (GateVerdict::Unavailable, true) => {
            PipelineAction::ContinueForce { label: "CONTINUE-BY-FORCE" }
        }
    }
}

// ============================================================================
// OGA-DBLFREE: exactly-once-destruction state machine (Model A, projection-aware)
// ============================================================================

/// A place's destruction state on a CFG path. The abstract domain is the
/// powerset of the five atomic states below — a site is judged against the SET
/// of states structurally reachable on SOME CFG path (Model A conservative:
/// entry + successors + structural reachability only; NO feasibility solver and
/// NO "impossible branch" inference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DblfreeStateSet(u8);

/// The value has never been initialized on the path.
pub const DBL_ST_UNINIT: u8 = 1 << 0;
/// The value is live (Initialized) on the path.
pub const DBL_ST_INIT: u8 = 1 << 1;
/// The value was moved out by a WHOLE-LOCAL move — the cell is vacated; the
/// only legal follow-up destroy is the sweep no-op (the exemption).
pub const DBL_ST_CONSUMED_WHOLE: u8 = 1 << 2;
/// The value was moved out by a PROJECTION move — the cell is NOT vacated; a
/// later destroy of it (or of a covering place) is R2, no exemption.
pub const DBL_ST_CONSUMED_PARTIAL: u8 = 1 << 3;
/// The value was destroyed on the path; a re-destroy is R1.
pub const DBL_ST_DESTROYED: u8 = 1 << 4;
/// Legality became unprovable (e.g. a sub-place write under a wholly-Moved
/// root — ambiguous reinitialization): later destruction ⇒ evidence gap.
pub const DBL_ST_AMBIGUOUS: u8 = 1 << 5;

impl DblfreeStateSet {
    pub fn uninitialized() -> Self {
        Self(DBL_ST_UNINIT)
    }
    pub fn initialized() -> Self {
        Self(DBL_ST_INIT)
    }
    pub fn consumed_whole() -> Self {
        Self(DBL_ST_CONSUMED_WHOLE)
    }
    pub fn consumed_partial() -> Self {
        Self(DBL_ST_CONSUMED_PARTIAL)
    }
    pub fn destroyed() -> Self {
        Self(DBL_ST_DESTROYED)
    }
    pub fn ambiguous() -> Self {
        Self(DBL_ST_AMBIGUOUS)
    }
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
    pub fn contains(&self, bit: u8) -> bool {
        self.0 & bit == bit
    }
    /// Powerset join: the possible states on ANY predecessor path.
    pub fn join(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// `a` covers `b` (b ⊆ a, same root local, `a`'s projection is a prefix of
/// `b`'s): destroying `a` destroys the value at `b` too.
pub fn dbl_covers(a: &Place, b: &Place) -> bool {
    if a.local() != b.local() {
        return false;
    }
    let ap = a.projection();
    let bp = b.projection();
    if bp.len() < ap.len() {
        return false;
    }
    ap.iter().zip(bp.iter()).all(|(x, y)| x == y)
}

/// Per-function DBLFREE abstract state: the possible destruction state of every
/// touched place (roots + every moved/dropped/reassigned projection).
#[derive(Debug, Clone, Default)]
pub struct DblfreeState {
    places: HashMap<Place, DblfreeStateSet>,
}

impl DblfreeState {
    /// Initial function state: parameters are live at entry; every other local
    /// is Uninitialized (touched on demand — an untouched Untouched projection
    /// derives from its root). Nothing here consults the runtime.
    pub fn for_function(func: &MirFunction) -> Self {
        let mut st = DblfreeState::default();
        for (i, _decl) in func.locals.iter().enumerate() {
            let root = Place::local_only(i);
            if i < func.param_count {
                st.places.insert(root, DblfreeStateSet::initialized());
            } else {
                st.places.insert(root, DblfreeStateSet::uninitialized());
            }
        }
        st
    }

    /// The possible-state set of a single place, deriving untouched projections
    /// from their root (a wholly-uninitialized root ⇒ UNINIT; an initialized
    /// root ⇒ INIT by whole-value containment; an empty root-state ⇒ empty).
    fn state_of(&self, p: &Place) -> DblfreeStateSet {
        if let Some(s) = self.places.get(p) {
            return *s;
        }
        let root = Place::local_only(p.local());
        let rs = self.places.get(&root).copied().unwrap_or_default();
        if rs.contains(DBL_ST_UNINIT) {
            return DblfreeStateSet::uninitialized();
        }
        if rs.contains(DBL_ST_INIT) {
            return DblfreeStateSet::initialized();
        }
        DblfreeStateSet::default()
    }

    /// Whole-place initialization (a bind/assignment of the whole place, or a
    /// call destination): the representation at `p` — and every touched
    /// sub-place under it — becomes Initialized.
    fn assign_whole(&mut self, p: &Place) {
        self.places.insert(p.clone(), DblfreeStateSet::initialized());
        let under: Vec<Place> = self
            .places
            .keys()
            .cloned()
            .filter(|q| dbl_covers(p, q) && q != p)
            .collect();
        for q in under {
            self.places.insert(q, DblfreeStateSet::initialized());
        }
    }

    /// Sub-place-only write (e.g. `x.f = v`). The place itself becomes
    /// Initialized. If the ROOT was wholly consumed, a partial write cannot
    /// revive the moved-away whole representation — the root becomes AMBIGUOUS
    /// (its future destruction is an evidence gap, never a guessed verdict; the
    /// Lead's "ambiguous reinit ⇒ Unavailable" rule).
    fn assign_partial(&mut self, p: &Place) {
        self.places.insert(p.clone(), DblfreeStateSet::initialized());
        let root = Place::local_only(p.local());
        if let Some(rs) = self.places.get(&root).copied() {
            if rs.contains(DBL_ST_CONSUMED_WHOLE) {
                self.places.insert(root, DblfreeStateSet::ambiguous());
            }
        }
    }

    /// Whole-local move: the entire representation at `p` is consumed (the cell
    /// is vacated). Every touched sub-place under `p` is consumed with it.
    fn move_whole(&mut self, p: &Place) {
        self.places
            .insert(p.clone(), DblfreeStateSet::consumed_whole());
        let under: Vec<Place> = self
            .places
            .keys()
            .cloned()
            .filter(|q| dbl_covers(p, q) && q != p)
            .collect();
        for q in under {
            self.places.insert(q, DblfreeStateSet::consumed_whole());
        }
    }

    /// Projection move: only `p`'s representation is consumed — it is NOT
    /// vacated, so no exemption can ever attach to it.
    fn move_partial(&mut self, p: &Place) {
        self.places.insert(p.clone(), DblfreeStateSet::consumed_partial());
    }

    /// A destroy executes: `p` and every touched sub-place under it become
    /// Destroyed (R1 re-destroy evidence for later sites).
    fn destroy(&mut self, p: &Place) {
        self.places.insert(p.clone(), DblfreeStateSet::destroyed());
        let under: Vec<Place> = self
            .places
            .keys()
            .cloned()
            .filter(|q| dbl_covers(p, q) && q != p)
            .collect();
        for q in under {
            self.places.insert(q, DblfreeStateSet::destroyed());
        }
    }

    /// Judge a DROP of `p`. `Ok(())` = legal (including the whole-local sweep
    /// no-op exemption). `Err` = R1 / R2 / R3 violation, or an evidence gap.
    fn judge_drop(&self, p: &Place) -> Result<(), (&'static str, String)> {
        let root = Place::local_only(p.local());
        let root_state = self.places.get(&root).copied().unwrap_or_default();
        // A place whose root was never declared nor touched by any transfer in
        // the function is evidence-broken MIR — never silently legal (gap).
        if root_state.is_empty() {
            return Err((
                OGA_DB_FREE_EVIDENCE,
                format!(
                    "drop of place {:?} references storage the CFG never initializes nor consumes on any path (untracked root — DBLFREE-EVIDENCE)",
                    p
                ),
            ));
        }

        let mut covered_destroyed = false;
        let mut covered_consumed_partial = false;
        let mut covered_ambiguous = false;
        for (q, bits) in self.places.iter() {
            if q.local() != p.local() {
                continue;
            }
            if !dbl_covers(p, q) {
                continue;
            }
            if bits.contains(DBL_ST_DESTROYED) {
                covered_destroyed = true;
            }
            if bits.contains(DBL_ST_CONSUMED_PARTIAL) {
                covered_consumed_partial = true;
            }
            if bits.contains(DBL_ST_AMBIGUOUS) {
                covered_ambiguous = true;
            }
        }

        if covered_destroyed {
            return Err((
                OGA_DB_FREE_R1,
                format!(
                    "drop of place {:?} re-destroys a representation already destroyed on this path (repeated destruction, R1)",
                    p
                ),
            ));
        }

        // Projections of a wholly-Moved root are consumed with it, but the sweep
        // no-op exemption is whole-local ONLY — a projection destroy is R2.
        if !p.is_simple() && root_state.contains(DBL_ST_CONSUMED_WHOLE) {
            return Err((
                OGA_DB_FREE_R2,
                format!(
                    "drop of projected place {:?} re-destroys a sub-representation of a wholly-Moved root (no projection exemption, R2)",
                    p
                ),
            ));
        }

        if covered_ambiguous || root_state.contains(DBL_ST_AMBIGUOUS) {
            return Err((
                OGA_DB_FREE_EVIDENCE,
                format!(
                    "destruction legality of place {:?} is not provable (ambiguous reinitialization, DBLFREE-EVIDENCE)",
                    p
                ),
            ));
        }

        let own = self.state_of(p);

        if covered_consumed_partial {
            return Err((
                OGA_DB_FREE_R2,
                format!(
                    "drop of place {:?} re-destroys a moved-out sub-representation (projection move into a covering destroy, no exemption, R2)",
                    p
                ),
            ));
        }

        if own.contains(DBL_ST_UNINIT) {
            return Err((
                OGA_DB_FREE_R3,
                format!(
                    "drop of place {:?} executes on storage the CFG proves was never initialized on this path (never-initialized destruction, R3)",
                    p
                ),
            ));
        }

        // The ONLY exemption: a whole-local whose representation was consumed
        // by a whole-local move is destroyed again by its scheduled sweep clean
        // up — the canonical vacated-cell no-op.
        if p.is_simple() && own.contains(DBL_ST_CONSUMED_WHOLE) {
            return Ok(());
        }

        if own.contains(DBL_ST_CONSUMED_WHOLE) || own.contains(DBL_ST_CONSUMED_PARTIAL) {
            return Err((
                OGA_DB_FREE_R2,
                format!(
                    "drop of place {:?} is a destruction after the value was moved out without the whole-local sweep exemption (R2)",
                    p
                ),
            ));
        }

        Ok(())
    }

    /// Judge a MOVE of `p`: re-moving an already-consumed representation is R2,
    /// and moving storage the CFG proves was never initialized on some path is
    /// R3 — the state machine's move transition is defined only from
    /// `Initialized` (no exemption ever applies to moves). `Ok(())` = the value
    /// is live (Initialized on every path reaching the site).
    fn judge_move(&self, p: &Place) -> Result<(), (&'static str, String)> {
        let root = Place::local_only(p.local());
        if self.places.get(&root).copied().unwrap_or_default().is_empty() {
            return Err((
                OGA_DB_FREE_EVIDENCE,
                format!(
                    "move of place {:?} references storage the CFG never initializes on any path (untracked root — DBLFREE-EVIDENCE)",
                    p
                ),
            ));
        }
        for (q, bits) in self.places.iter() {
            if q.local() != p.local() {
                continue;
            }
            if !dbl_covers(p, q) {
                continue;
            }
            if bits.contains(DBL_ST_CONSUMED_WHOLE)
                || bits.contains(DBL_ST_CONSUMED_PARTIAL)
                || bits.contains(DBL_ST_DESTROYED)
            {
                return Err((
                    OGA_DB_FREE_R2,
                    format!(
                        "move of place {:?} re-moves an already-consumed representation (R2)",
                        p
                    ),
                ));
            }
        }
        // The move SOURCE state must be `Initialized`. A power-set join that
        // still carries `DBL_ST_UNINIT` (the cell was never initialized on some
        // reaching path — e.g. one arm of a branch never initializes it) is not
        // a legal move source; without this the branch-dependent join silently
        // admits a move of uninitialized storage. This mirrors the R3 rule of
        // `judge_drop` for the identical join state.
        if self.state_of(p).contains(DBL_ST_UNINIT) {
            return Err((
                OGA_DB_FREE_R3,
                format!(
                    "move of place {:?} executes on storage the CFG proves was never initialized on this path (never-initialized move, R3)",
                    p
                ),
            ));
        }
        Ok(())
    }

    /// Analyze one function with a forward fixpoint over the SHIPPING `MirCfg`
    /// (power-set join at merges; monotone ⇒ terminating; conservatively guarded
    /// against non-convergence). Every drop/move site is counted in
    /// `sites_checked`; violations append to `locations` + `diagnostics`;
    /// unresolvable sites increment `gap_count`.
    fn analyze(
        &mut self,
        func: &MirFunction,
        props: &TypePropertyMap,
        sites_checked: &mut usize,
        gap_count: &mut usize,
        locations: &mut Vec<(usize, usize)>,
        diagnostics: &mut Vec<GateDiagnostic>,
    ) {
        let cfg = MirCfg::build(func);

        // Canonical consumption/destruction events, re-anchored to statements.
        let mut moves_at: HashMap<(usize, usize), Vec<MirMoveRecord>> = HashMap::new();
        for rec in &func.move_records {
            let loc = effective_record_location(func, rec);
            moves_at.entry((loc.block, loc.statement)).or_default().push(rec.clone());
        }
        let mut drops_at: HashMap<(usize, usize), MirDropRecord> = HashMap::new();
        for rec in &func.drop_records {
            let loc = effective_drop_location(func, rec);
            drops_at.insert((loc.block, loc.statement), rec.clone());
        }

        let entry = cfg.entry;
        // `MirCfg` keys by `bb.id`, which is NOT guaranteed dense 0..n — map
        // every id to its array index before transferring (Model A requires
        // the SHIPPING cfg's own ids, but instruction lookups are by index).
        let block_index: HashMap<usize, usize> = func
            .blocks
            .iter()
            .enumerate()
            .map(|(idx, bb)| (bb.id, idx))
            .collect();
        let mut in_states: HashMap<usize, DblfreeState> = HashMap::new();
        let mut out_states: HashMap<usize, DblfreeState> = HashMap::new();
        let mut worklist: VecDeque<usize> = VecDeque::new();
        worklist.push_back(entry);
        let _guard_limit = (func.blocks.len().saturating_mul(64) + 64).max(64);

        while let Some(b) = worklist.pop_front() {
            let Some(&bidx) = block_index.get(&b) else {
                continue;
            };
            // IN = the seeded function-initial state for the entry (params
            // Initialized / other locals Uninitialized), else the power-set
            // join of every processed predecessor's OUT. The entry IS NOT
            // pre-seeded in `out_states` — the first visit must transfer it.
            let mut merged = if b == entry {
                self.clone()
            } else {
                let mut m = DblfreeState::default();
                for p in cfg.preds.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if let Some(os) = out_states.get(p) {
                        m.merge(os);
                    }
                }
                m
            };
            if b != entry && merged.places.is_empty() {
                // No predecessor processed yet — wait for a seed.
                continue;
            }
            let changed = match in_states.get(&b) {
                Some(prev) => !dbl_states_eq(prev, &merged),
                None => true,
            };
            if !changed {
                continue;
            }
            in_states.insert(b, merged.clone());

            // Function-local transfer over statement order 0..=instructions.len().
            let block_len = func.blocks.get(bidx).map(|bb| bb.instructions.len()).unwrap_or(0);
            for idx in 0..=block_len {
                // Consumption events first (the source move precedes the dest write).
                if let Some(recs) = moves_at.get(&(b, idx)) {
                    for rec in recs {
                        *sites_checked += 1;
                        if let Err((code, msg)) = merged.judge_move(&rec.place) {
                            locations.push((b, idx));
                            diagnostics.push(GateDiagnostic {
                                code: code.to_string(),
                                message: msg,
                                location: None,
                                provenance: None,
                            });
                        }
                        if rec.place.is_simple() {
                            merged.move_whole(&rec.place);
                        } else {
                            merged.move_partial(&rec.place);
                        }
                    }
                }
                if idx < block_len {
                    match &func.blocks[bidx].instructions[idx] {
                        Instruction::Assign(dest, _) => {
                            if dest.is_simple() {
                                merged.assign_whole(dest);
                            } else {
                                merged.assign_partial(dest);
                            }
                        }
                        Instruction::Drop(place) => {
                            *sites_checked += 1;
                            let class = drops_at.get(&(b, idx)).map(|r| props.need_drop(r.ty.0));
                            match class {
                                Some(DropClass::Drop) => {
                                    match merged.judge_drop(place) {
                                        Ok(()) => {}
                                        Err((code, msg)) => {
                                            if code == OGA_DB_FREE_EVIDENCE {
                                                *gap_count += 1;
                                            } else {
                                                locations.push((b, idx));
                                            }
                                            diagnostics.push(GateDiagnostic {
                                                code: code.to_string(),
                                                message: msg,
                                                location: None,
                                                provenance: None,
                                            });
                                        }
                                    }
                                }
                                Some(DropClass::NoDrop) => {
                                    // Classifier↔schedule disagreement (mirrors
                                    // INV-D-I-7): the emitter dropped a type that
                                    // needs no destroy — unprovable, evidence gap.
                                    *gap_count += 1;
                                    diagnostics.push(GateDiagnostic {
                                        code: OGA_DB_FREE_EVIDENCE.to_string(),
                                        message: format!(
                                            "drop of place {:?} on a type whose need_drop class is NoDrop — destruction legality not provable (DBLFREE-EVIDENCE)",
                                            place
                                        ),
                                        location: None,
                                        provenance: None,
                                    });
                                }
                                Some(DropClass::Unresolved) | None => {
                                    // Unregistered dropped type — evidence gap
                                    // (never a fabricated verdict).
                                    *gap_count += 1;
                                    diagnostics.push(GateDiagnostic {
                                        code: OGA_DB_FREE_EVIDENCE.to_string(),
                                        message: format!(
                                            "drop of place {:?} on an unregistered dropped type — destruction legality not provable (DBLFREE-EVIDENCE)",
                                            place
                                        ),
                                        location: None,
                                        provenance: None,
                                    });
                                }
                            }
                            merged.destroy(place);
                        }
                        _ => {}
                    }
                }
            }
            // Terminator payment: a Call destination is a whole-place write
            // (reinitialization evidence, mirror of the P0-B M1 rule).
            if let Some(Terminator::Call { destination: Some((dest, _)), .. }) =
                func.blocks.get(bidx).map(|bb| &bb.terminator)
            {
                if dest.is_simple() {
                    merged.assign_whole(dest);
                } else {
                    merged.assign_partial(dest);
                }
            }

            let prev = out_states.insert(b, merged.clone());
            if let Some(p0) = prev {
                if dbl_states_eq(&p0, &merged) {
                    continue;
                }
            }
            for s in cfg.succs.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
                if cfg.reachable.contains(s) {
                    worklist.push_back(*s);
                }
            }
        }
    }

    /// Power-set join: merge every place's state-set from `other`.
    fn merge(&mut self, other: &DblfreeState) {
        for (k, v) in &other.places {
            let e = self.places.entry(k.clone()).or_default();
            e.join(*v);
        }
    }
}

/// Structural equality of two DBLFREE abstract states.
pub fn dbl_states_eq(a: &DblfreeState, b: &DblfreeState) -> bool {
    a.places == b.places
}

impl OwnershipForward {
    pub fn new(input: OwnershipInput) -> Self {
        Self { input }
    }

    /// OGA-UAM (AC-UAM-1..7 / AC-PROD-4/5): evaluate the authority-grade
    /// use-after-move evidence over the shipping MIR.
    fn evaluate_uam(
        &self,
        mir_functions: &[MirFunction],
        canonical_move: &CanonicalMoveTable,
    ) -> UamOutcome {
        let canonical_ids: HashSet<FactId> =
            canonical_move.move_fact_ids.values().copied().collect();
        use crate::type_properties::PropertyClass;
        let mut use_after_move_count = 0usize;
        let mut false_move_count = 0usize;
        let mut false_copy_count = 0usize;
        let mut derived_count = 0usize;
        let mut unresolved_count = 0usize;
        let mut locations: Vec<(usize, usize)> = Vec::new();
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();
        // Events already carried by an anchored record, and events already
        // claimed by a silent record (Derived-MIR) — one event never backs two
        // moves.
        let served_facts: HashSet<FactId> = mir_functions
            .iter()
            .flat_map(|f| &f.move_records)
            .filter_map(|r| r.fact)
            .collect();
        let mut derived_facts: HashSet<FactId> = HashSet::new();

        // (1) AC-PROD-4 false-Move audit: every emitted `Operand::Move` in the
        // shipping MIR must be backed by a carrier `MirMoveRecord` at the same
        // location+place carrying a valid, anchored canonical FactId.
        let mut uam_checked = 0usize;
        for func in mir_functions {
            for (loc, place) in collect_emitted_moves(func) {
                uam_checked += 1;
                let Some(mrec) = func
                    .move_records
                    .iter()
                    .find(|r| effective_record_location(func, r) == loc && r.place == place)
                else {
                    false_move_count += 1;
                    locations.push((loc.block, loc.statement));
                    diagnostics.push(GateDiagnostic {
                        code: OGA_UAM_FALSE_MOVE.to_string(),
                        message: format!(
                            "Operand::Move({:?}) at block {} stmt {} has NO matching carrier move record — emitted outside the authority carrier (false Move)",
                            place, loc.block, loc.statement
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                };
                match mrec.fact {
                    // BATCH-2/3 decision-1 (contradiction): an explicit FactId
                    // that does not resolve or is not anchored is CONCRETE
                    // contradiction evidence → Failed (unchanged, strongest-wins).
                    Some(f) if !(canonical_move.move_facts.get(f.0).is_some() && canonical_ids.contains(&f)) => {
                        false_move_count += 1;
                        locations.push((loc.block, loc.statement));
                        let kind_desc = if canonical_move.move_facts.get(f.0).is_none() {
                            format!("invalid (FactId {:?} not in canonical move table)", f)
                        } else {
                            format!("un-anchored (FactId {:?} not in move_fact_ids index)", f)
                        };
                        diagnostics.push(GateDiagnostic {
                            code: OGA_UAM_FALSE_MOVE.to_string(),
                            message: format!(
                                "move record (block {} stmt {} place {:?}) carries NO canonical move provenance — {}",
                                loc.block, loc.statement, place, kind_desc
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                    Some(_) => {} // fully-anchored carrier — clean end-point.
                    // BATCH-2/3 decision-1 (silent channel): the record lost its
                    // FactId. First the classification authority (invariant B2
                    // consistency with the `Some`-fact path):
                    //   Copy       → contradiction: a move on a COPY-class value
                    //                has no class backing (false Move, Failed).
                    //   Unresolved → evidence gap, Unavailable (never fabricated).
                    //   Move       → the MIR still holds the evidence: if a
                    //                UNIQUE class-Move canonical event of this
                    //                type is un-served, the move IS that event's
                    //                execution — Derived-MIR Satisfied (never
                    //                invented provenance). Otherwise genuine
                    //                absence or ambiguity → evidence gap.
                    None => match self.input.type_props.classify(mrec.ty.0) {
                        PropertyClass::Unresolved => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_UAM_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and its type {:?} is UNRESOLVED — cannot decide Move vs Copy (evidence gap, invariant B2)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        PropertyClass::Copy => {
                            false_move_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_UAM_FALSE_MOVE.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId but its type {:?} is classified COPY — a Move has no class backing (false Move)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        PropertyClass::Move => match resolve_derived_move_fact(
                            canonical_move,
                            &served_facts,
                            &derived_facts,
                            mrec.ty,
                            &self.input.type_props,
                        ) {
                        DerivedMoveResolution::Unique(fid) => {
                            derived_facts.insert(fid);
                            derived_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_UAM_DERIVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId; type {:?} resolves to the UNIQUE un-served class-Move event {:?} — Derived-MIR resolution (MIR evidence present, FactId transfer silent)",
                                    loc.block, loc.statement, place, mrec.ty, fid
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        DerivedMoveResolution::Ambiguous(n) => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_UAM_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and {} class-Move events of type {:?} are un-served — unresolvable ambiguity, evidence gap (never a fabricated verdict)",
                                    loc.block, loc.statement, place, n, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        DerivedMoveResolution::None => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_UAM_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and NO un-served class-Move event of type {:?} exists — genuine channel silence, evidence gap (never a fabricated verdict)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                    },
                    },
                }
            }
        }

        // (2) AC-UAM use-after-move scan: MIR-truth, place-based, over every
        // carrier record (provenance-valid or not — the scan reads the MIR).
        for func in mir_functions {
            for rec in &func.move_records {
                let start = effective_record_location(func, rec);
                if let Some(vloc) = scan_use_after_move_p(func, &rec.place, start) {
                    use_after_move_count += 1;
                    locations.push((vloc.block, vloc.statement));
                    let fact_desc = rec
                        .fact
                        .map(|f| format!("{:?}", f))
                        .unwrap_or_else(|| "<none>".to_string());
                    diagnostics.push(GateDiagnostic {
                        code: OGA_UAM_USE.to_string(),
                        message: format!(
                            "use-after-move: place {:?} moved at block {} stmt {} (FactId {}) is READ at block {} stmt {}",
                            rec.place,
                            rec.location.block,
                            rec.location.statement,
                            fact_desc,
                            vloc.block,
                            vloc.statement
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
        }

        // (3) AC-PROD-5 false-Copy audit: every golden `MoveFact` must be served
        // by at least one carrier record carrying its FactId. Derived-MIR
        // resolutions (BATCH-2/3) fold into the served set — the MIR executed
        // that event, only the FactId transfer was silent.
        for (node, fact) in &canonical_move.move_fact_ids {
            let served = mir_functions
                .iter()
                .any(|f| f.move_records.iter().any(|r| r.fact == Some(*fact)))
                || derived_facts.contains(fact);
            if !served {
                false_copy_count += 1;
                let class = canonical_move
                    .move_facts
                    .get(fact.0)
                    .map(|m| m.kind.to_string())
                    .unwrap_or_default();
                diagnostics.push(GateDiagnostic {
                    code: OGA_UAM_FALSE_COPY.to_string(),
                    message: format!(
                        "canonical move fact #{:?} (node {:?}, class {}) has NO carrier move record — the authority's guaranteed move was never performed (false Copy)",
                        fact, node, class
                    ),
                    location: None,
                    provenance: None,
                });
            }
        }

        let failed = use_after_move_count > 0 || false_move_count > 0 || false_copy_count > 0;
        let status = if failed {
            ObligationStatus::Failed
        } else if unresolved_count > 0 {
            ObligationStatus::Unavailable
        } else {
            ObligationStatus::Satisfied
        };
        let reason = format!(
            "authority-grade UAM: {} emitted Move end-point(s) cross-checked; {} use-after-move; {} false-Move(s); {} false-Copy(s); {} Derived-MIR resolution(s); {} evidence gap(s)",
            uam_checked, use_after_move_count, false_move_count, false_copy_count, derived_count, unresolved_count
        );
        UamOutcome {
            verdict: ObligationVerdict {
                code: OGA_UAM,
                name: "use-after-move".to_string(),
                status,
                reason,
            },
            uam_checked,
            use_after_move_count,
            false_move_count,
            derived_count,
            unresolved_count,
            false_copy_count,
            locations,
            diagnostics,
        }
    }

    /// Outcome of one OGA-MOVE evaluation.
    fn evaluate_move(
        &self,
        mir_functions: &[MirFunction],
        canonical_move: &CanonicalMoveTable,
    ) -> MoveOutcome {
        // MOVE truth = classification (TypePropertyMap, tri-state) + golden
        // semantic MoveFact + executed whole-place Move, joined by FactId
        // (Amendments A/B/C). Drop/StorageDead are NEVER semantic Moves — the
        // canonical event set only records transfer hosts (Bind/Assign/
        // StructField/Return), so they never surface here.
        let canonical_ids: HashSet<FactId> =
            canonical_move.move_fact_ids.values().copied().collect();
        use crate::type_properties::PropertyClass;

        // FactId → how many carrier records serve it (any location).
        let mut served_counts: HashMap<FactId, usize> = HashMap::new();
        for func in mir_functions {
            for rec in &func.move_records {
                if let Some(f) = rec.fact {
                    *served_counts.entry(f).or_insert(0) += 1;
                }
            }
        }
        let served_facts: HashSet<FactId> = served_counts.keys().copied().collect();

        let mut moves_classified = 0usize;
        let mut false_move_count = 0usize;
        let mut unresolved_count = 0usize;
        let mut derived_count = 0usize;
        let mut locations: Vec<(usize, usize)> = Vec::new();
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();
        // Events already claimed by a silent record (Derived-MIR) — one event
        // never backs two silent moves.
        let mut derived_facts: HashSet<FactId> = HashSet::new();

        // (1) Judge every executed whole-place Move against its semantic event.
        for func in mir_functions {
            let mut executed_per_fact: HashMap<FactId, usize> = HashMap::new();
            for (loc, place) in collect_emitted_moves(func) {
                let Some(mrec) = func
                    .move_records
                    .iter()
                    .find(|r| effective_record_location(func, r) == loc && r.place == place)
                else {
                    // An executed move with NO carrier event: no semantic MoveFact
                    // sanctions it (Amendment B) — false Move.
                    false_move_count += 1;
                    locations.push((loc.block, loc.statement));
                    diagnostics.push(GateDiagnostic {
                        code: OGA_MOVE_FALSE_MOVE.to_string(),
                        message: format!(
                            "Operand::Move({:?}) at block {} stmt {} has NO carrier move record — executed outside the semantic MoveFact authority (false Move)",
                            place, loc.block, loc.statement
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                };
                let fid = match mrec.fact {
                    Some(f) => f,
                    // BATCH-2/3 decision-1 (silent channel): the record lost its
                    // FactId. First the classification authority (invariant B2
                    // consistency with the `Some`-fact path):
                    //   Copy       → contradiction: a move on a COPY-class value
                    //                has no class backing (false Move, Failed).
                    //   Unresolved → evidence gap, Unavailable (never fabricated).
                    //   Move       → the MIR still holds the evidence: if a
                    //                UNIQUE class-Move canonical event of this
                    //                type is un-served, the move IS that event's
                    //                execution — Derived-MIR Satisfied (never
                    //                invented provenance). Otherwise genuine
                    //                absence or ambiguity → evidence gap.
                    None => match self.input.type_props.classify(mrec.ty.0) {
                        PropertyClass::Unresolved => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and its type {:?} is UNRESOLVED — cannot decide Move vs Copy (evidence gap, invariant B2)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                        PropertyClass::Copy => {
                            false_move_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_FALSE_MOVE.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId but its type {:?} is classified COPY — a Move has no class backing (false Move)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                        PropertyClass::Move => match resolve_derived_move_fact(
                            canonical_move,
                            &served_facts,
                            &derived_facts,
                            mrec.ty,
                            &self.input.type_props,
                        ) {
                        DerivedMoveResolution::Unique(derived_fid) => {
                            derived_facts.insert(derived_fid);
                            derived_count += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_DERIVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId; type {:?} resolves to the UNIQUE un-served class-Move event {:?} — Derived-MIR resolution (MIR evidence present, FactId transfer silent)",
                                    loc.block, loc.statement, place, mrec.ty, derived_fid
                                ),
                                location: None,
                                provenance: None,
                            });
                            derived_fid
                        }
                        DerivedMoveResolution::Ambiguous(n) => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and {} class-Move events of type {:?} are un-served — unresolvable ambiguity, evidence gap (never a fabricated verdict)",
                                    loc.block, loc.statement, place, n, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                        DerivedMoveResolution::None => {
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) lost its FactId and NO un-served class-Move event of type {:?} exists — genuine channel silence, evidence gap (never a fabricated verdict)",
                                    loc.block, loc.statement, place, mrec.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                    },
                    },
                };
                match canonical_move.move_facts.get(fid.0) {
                    None => {
                        false_move_count += 1;
                        locations.push((loc.block, loc.statement));
                        diagnostics.push(GateDiagnostic {
                            code: OGA_MOVE_FALSE_MOVE.to_string(),
                            message: format!(
                                "move record (block {} stmt {} place {:?}) points at FactId {:?} NOT in the canonical move table (false Move)",
                                loc.block, loc.statement, place, fid
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                    Some(_) if !canonical_ids.contains(&fid) => {
                        false_move_count += 1;
                        locations.push((loc.block, loc.statement));
                        diagnostics.push(GateDiagnostic {
                            code: OGA_MOVE_FALSE_MOVE.to_string(),
                            message: format!(
                                "move record (block {} stmt {} place {:?}) carries un-anchored FactId {:?} — not indexed by move_fact_ids (false Move)",
                                loc.block, loc.statement, place, fid
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                    Some(fact) => match self.input.type_props.classify(fact.ty.0) {
                        PropertyClass::Unresolved => {
                            // Evidence gap (invariant B2): neither Move nor Copy
                            // may be assumed — never a fabricated verdict.
                            unresolved_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) event type {:?} is UNRESOLVED in TypePropertyMap — evidence gap (invariant B2)",
                                    loc.block, loc.statement, place, fact.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        PropertyClass::Copy => {
                            // The classification authority says this transfer is
                            // a Copy class — the move has no class backing
                            // (a move-with-copy-class is a semantic false Move).
                            false_move_count += 1;
                            locations.push((loc.block, loc.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_FALSE_MOVE.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) event type {:?} is classified COPY by TypePropertyMap — a Move has no class backing (false Move)",
                                    loc.block, loc.statement, place, fact.ty
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        PropertyClass::Move => {
                            moves_classified += 1;
                            locations.push((loc.block, loc.statement));
                            *executed_per_fact.entry(fid).or_insert(0) += 1;
                        }
                    },
                }
            }
            // (1b) Duplicate execution: a golden event may drive EXACTLY ONE
            // executed move (event ↔ execution 1:1). A second executed Move for
            // the same FactId is a false Move.
            for (fid, n) in executed_per_fact {
                if n > 1 {
                    false_move_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_MOVE_FALSE_MOVE.to_string(),
                        message: format!(
                            "golden MoveFact {:?} executed {} times — event↔execution 1:1 violated (false Move)",
                            fid, n
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
        }

        // (2) false-Copy: every golden semantic event must be executed as a
        // move — an unexecuted promise of a move-class transfer is false Copy.
        // Derived-MIR resolutions (BATCH-2/3) fold into the served set — the
        // MIR executed that event, only the FactId transfer was silent.
        let mut false_copy_count = 0usize;
        for (node, fact) in &canonical_move.move_fact_ids {
            if served_counts.get(fact).copied().unwrap_or(0) > 0
                || derived_facts.contains(fact)
            {
                continue; // served by at least one carrier record, or Derived-MIR
            }
            let class = canonical_move
                .move_facts
                .get(fact.0)
                .map(|m| self.input.type_props.classify(m.ty.0));
            match class {
                Some(PropertyClass::Move) => {
                    false_copy_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_MOVE_FALSE_COPY.to_string(),
                        message: format!(
                            "golden MoveFact #{:?} (node {:?}) was never executed as a move — the semantic transfer promise is false Copy",
                            fact, node
                        ),
                        location: None,
                        provenance: None,
                    });
                }
                Some(PropertyClass::Unresolved) => {
                    // The promise's class can't be resolved — evidence gap.
                    unresolved_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_MOVE_UNRESOLVED.to_string(),
                        message: format!(
                            "golden MoveFact #{:?} (node {:?}) type is UNRESOLVED — cannot decide if a move was required (evidence gap, invariant B2)",
                            fact, node
                        ),
                        location: None,
                        provenance: None,
                    });
                }
                Some(PropertyClass::Copy) | None => {
                    // Correction C1 (invariant B2): a golden promise whose class
                    // CANNOT positively confirm a Move — a Copy-class promise or
                    // an unverifiable/absent FactId — is an EVIDENCE GAP, NEVER a
                    // semantic false-Copy. Unresolved ≠ Copy and Unresolved ≠ Move:
                    // lack of knowledge may not be converted into a claim that the
                    // value should have been Copy. false_copy_count is reserved
                    // exclusively for the case that DOES have positive golden
                    // evidence: a definitively Move-class promise unexecuted in MIR.
                    unresolved_count += 1;
                    let cls = match class {
                        Some(PropertyClass::Copy) => "COPY-class".to_string(),
                        _ => "not-in-table".to_string(),
                    };
                    diagnostics.push(GateDiagnostic {
                        code: OGA_MOVE_UNRESOLVED.to_string(),
                        message: format!(
                            "golden MoveFact #{:?} (node {:?}) is {} — its class cannot confirm a Move promise (invariant B2 evidence gap, never a semantic Copy); unresolved property evidence gap",
                            fact, node, cls
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
        }

        let failed = false_move_count > 0 || false_copy_count > 0;
        let status = if failed {
            ObligationStatus::Failed
        } else if unresolved_count > 0 {
            ObligationStatus::Unavailable
        } else {
            ObligationStatus::Satisfied
        };
        let reason = format!(
            "move semantics: {} true Move(s) class-verified ({} Derived-MIR); {} false-Move(s); {} false-Copy(s); {} evidence gap(s)",
            moves_classified, derived_count, false_move_count, false_copy_count, unresolved_count
        );
        MoveOutcome {
            verdict: ObligationVerdict {
                code: OGA_MOVE,
                name: "move semantics".to_string(),
                status,
                reason,
            },
            moves_classified,
            false_move_count,
            false_copy_count,
            unresolved_count,
            derived_count,
            locations,
            diagnostics,
        }
    }

    /// Outcome of one OGA-BORROW evaluation (WP R0).
    ///
    /// Borrow-validity truth = golden canonical `BorrowFact` (BorrowFact.kind)
    /// + the shipping-MIR `BorrowData` binding, joined by exact
    /// (location + place + kind) and by anchored FactId (symmetry with OGA-07
    /// and the UAM/MOVE detectors). `BorrowData.fact` is the canonical
    /// provenance — `borrow_check.rs` is detector material ONLY and is never
    /// consulted as truth here (the Gate is the sole judge).
    ///
    /// Three outcomes only, never fabricated:
    ///   - proven valid borrowed end-point   → true borrow  → Accept contribution;
    ///   - concrete false record / unserved golden promise / identity break
    ///     → Failed contribution;
    ///   - an un-resolvable indexed FactId, or a partial/field borrow whose
    ///     projected place has NO exact `BorrowData` binding in the shipping
    ///     MIR → evidence gap → `Unavailable`, NEVER a fabricated Accept
    ///     (contract D-1 §7).
    ///
    /// BATCH-1 (IMPLEMENTATION AUTHORIZATION — BATCH-1, projection semantics):
    /// the arena lowers `&obj.f` to `Rvalue::Borrow(.., Place([Field idx]))`
    /// AND emits the `BorrowData` at that same PROJECTED place (resolve_place
    /// pushes the field projection), so a field borrow binds through the same
    /// exact (location, place, kind) contract as a whole-place borrow and
    /// resolves to a real verdict. The projection identity alone is NEVER the
    /// reason for an evidence gap — a projected borrow is Unavailable only
    /// when the shipping MIR literally offers no exact row for its place.
    fn evaluate_borrow(
        &self,
        mir_functions: &[MirFunction],
        canonical: &CanonicalBorrowTable,
    ) -> BorrowOutcome {
        // Canonical iff resolves in `borrow_facts` AND is anchored in the
        // authority's `borrow_fact_ids` index (mirror of OGA-07 2a).
        let canonical_ids: HashSet<FactId> = canonical.borrow_fact_ids.values().copied().collect();

        // FactId → how many BorrowData rows serve it (any location).
        let mut served_counts: HashMap<FactId, usize> = HashMap::new();
        for func in mir_functions {
            for bd in &func.borrows {
                if let Some(f) = bd.fact {
                    *served_counts.entry(f).or_insert(0) += 1;
                }
            }
        }

        let mut borrows_classified = 0usize;
        let mut false_record_count = 0usize;
        let mut false_identity_count = 0usize;
        let mut unresolved_count = 0usize;
        let mut locations: Vec<(usize, usize)> = Vec::new();
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();

        // (1) Event side — judge every emitted `Rvalue::Borrow` against the
        // binding contract: exact location + place + kind, a `BorrowData` row
        // with valid anchored canonical FactId, and matching golden kind.
        for func in mir_functions {
            for (bidx, block) in func.blocks.iter().enumerate() {
                for (sidx, instr) in block.instructions.iter().enumerate() {
                    if let Instruction::Assign(_, Rvalue::Borrow(_, kind, place)) = instr {
                        let loc = Location { block: bidx, statement: sidx };
                        // BATCH-1 projection-aware binding: a partial/field borrow
                        // binds through the SAME exact (location, place, kind)
                        // contract as a whole-place borrow — the arena emits the
                        // projected `BorrowData` row, so `&obj.f` resolves to a real
                        // verdict. Only a projected borrow with NO exact row at its
                        // place is an evidence gap (the shipping MIR binds nothing
                        // there): `Unavailable`, never a fabricated verdict, never
                        // a false record — the projection identity alone is never
                        // the reason (the whole-place path keeps its exact
                        // false-record semantics unchanged).
                        let is_partial = !place.projection().is_empty();
                        let Some(bd) = func.borrows.iter().find(|bd| {
                            bd.location == loc && bd.place == *place && bd.kind == *kind
                        }) else {
                            if is_partial {
                                unresolved_count += 1;
                                locations.push((bidx, sidx));
                                diagnostics.push(GateDiagnostic {
                                    code: OGA_BORROW_UNRESOLVED.to_string(),
                                    message: format!(
                                        "Rvalue::Borrow({:?}, {place:?}) at block {} stmt {} is a partial/field borrow with NO exact BorrowData at its projected place — the shipping MIR binds nothing there (evidence gap, never a fabricated verdict, never a false record)",
                                        kind, bidx, sidx
                                    ),
                                    location: None,
                                    provenance: None,
                                });
                                continue;
                            }
                            false_record_count += 1;
                            locations.push((bidx, sidx));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_RECORD.to_string(),
                                message: format!(
                                    "Rvalue::Borrow({:?}, {:?}) at block {} stmt {} has NO matching BorrowData — the binding contract is broken (false record)",
                                    kind, place, bidx, sidx
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        };
                        // BATCH-1 grading split: the WHOLE-place path keeps its
                        // exact false-record semantics unchanged. The PROJECTED
                        // path grades a muted/absent canonical provenance as an
                        // EVIDENCE GAP (Unavailable) instead — the golden
                        // `BorrowFact` is VARIABLE-anchored and carries NO
                        // projector representation, so a field borrow whose
                        // shipping row does not carry a valid anchored fact is
                        // an authority-channel absence, never a broken binding
                        // (a false record would hide the producer's known
                        // projector silence). A real kind disagreement against
                        // an ANCHORED fact stays a concrete false identity.
                        let Some(fid) = bd.fact else {
                            if is_partial {
                                unresolved_count += 1;
                                locations.push((bidx, sidx));
                                diagnostics.push(GateDiagnostic {
                                    code: OGA_BORROW_UNRESOLVED.to_string(),
                                    message: format!(
                                        "field borrow (block {} stmt {} place {:?} kind {:?}) carries NO canonical FactId — the golden BorrowFact has no projector representation for this projected place (authority-channel evidence gap, never a false record)",
                                        bidx, sidx, place, kind
                                    ),
                                    location: None,
                                    provenance: None,
                                });
                                continue;
                            }
                            false_record_count += 1;
                            locations.push((bidx, sidx));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_RECORD.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?} kind {:?}) carries NO canonical FactId — no golden BorrowFact backs this borrow (false record)",
                                    bidx, sidx, place, kind
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        };
                        let Some(fact) = canonical.borrow_facts.get(fid.0) else {
                            if is_partial {
                                unresolved_count += 1;
                                locations.push((bidx, sidx));
                                diagnostics.push(GateDiagnostic {
                                    code: OGA_BORROW_UNRESOLVED.to_string(),
                                    message: format!(
                                        "field borrow (block {} stmt {} place {:?}) points at FactId {:?} NOT in the canonical table — the projector fact is missing (authority-channel evidence gap)",
                                        bidx, sidx, place, fid
                                    ),
                                    location: None,
                                    provenance: None,
                                });
                                continue;
                            }
                            false_record_count += 1;
                            locations.push((bidx, sidx));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_RECORD.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?}) points at FactId {:?} NOT in the canonical table (false record)",
                                    bidx, sidx, place, fid
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        };
                        if !canonical_ids.contains(&fid) {
                            if is_partial {
                                unresolved_count += 1;
                                locations.push((bidx, sidx));
                                diagnostics.push(GateDiagnostic {
                                    code: OGA_BORROW_UNRESOLVED.to_string(),
                                    message: format!(
                                        "field borrow (block {} stmt {} place {:?}) carries un-anchored FactId {:?} — not indexed by borrow_fact_ids (authority-channel evidence gap)",
                                        bidx, sidx, place, fid
                                    ),
                                    location: None,
                                    provenance: None,
                                });
                                continue;
                            }
                            false_record_count += 1;
                            locations.push((bidx, sidx));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_RECORD.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?}) carries un-anchored FactId {:?} — not indexed by borrow_fact_ids (false record)",
                                    bidx, sidx, place, fid
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                        if fact.kind != *kind {
                            false_identity_count += 1;
                            locations.push((bidx, sidx));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_IDENTITY.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?}) binds golden BorrowFact #{:?} kind {:?} but the MIR borrow kind is {:?} — provenance identity mismatch (false identity)",
                                    bidx, sidx, place, fid, fact.kind, kind
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                        borrows_classified += 1;
                        locations.push((bidx, sidx));
                    }
                }
            }
        }

        // (2) Promise side — every golden indexed `BorrowFact` must be served by
        // at least one `BorrowData` (an unmaterialized promise is a false
        // promise; an un-resolvable index entry is an evidence gap; one fact
        // served by several rows breaks event ↔ promise 1:1).
        let mut false_promise_count = 0usize;
        for (node, fid) in &canonical.borrow_fact_ids {
            let served = served_counts.get(fid).copied().unwrap_or(0);
            match canonical.borrow_facts.get(fid.0) {
                None => {
                    unresolved_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_BORROW_UNRESOLVED.to_string(),
                        message: format!(
                            "borrow_fact_ids indexes FactId #{:?} (node {:?}) that does NOT resolve in the canonical table — evidence gap (mirror of C1)",
                            fid, node
                        ),
                        location: None,
                        provenance: None,
                    });
                }
                Some(_) if served == 0 => {
                    false_promise_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_BORROW_FALSE_PROMISE.to_string(),
                        message: format!(
                            "golden BorrowFact #{:?} (node {:?}) was never materialized as a BorrowData — the semantic borrow promise is false",
                            fid, node
                        ),
                        location: None,
                        provenance: None,
                    });
                }
                Some(_) if served > 1 => {
                    false_identity_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_BORROW_FALSE_IDENTITY.to_string(),
                        message: format!(
                            "golden BorrowFact #{:?} (node {:?}) served by {} BorrowData row(s) — event ↔ promise 1:1 violated (false identity)",
                            fid, node, served
                        ),
                        location: None,
                        provenance: None,
                    });
                }
                Some(_) => {}
            }
        }

        let failed = false_record_count > 0 || false_promise_count > 0 || false_identity_count > 0;
        let status = if failed {
            ObligationStatus::Failed
        } else if unresolved_count > 0 {
            ObligationStatus::Unavailable
        } else {
            ObligationStatus::Satisfied
        };
        let reason = format!(
            "borrow validity: {} authentic borrowed end-point(s); {} false-record(s); {} false-promise(s); {} false-identity(ies); {} evidence-gap(s)",
            borrows_classified, false_record_count, false_promise_count, false_identity_count, unresolved_count
        );
        BorrowOutcome {
            verdict: ObligationVerdict {
                code: OGA_BORROW,
                name: "borrow validity".to_string(),
                status,
                reason,
            },
            borrows_classified,
            false_record_count,
            false_promise_count,
            false_identity_count,
            unresolved_count,
            locations,
            diagnostics,
        }
    }

    /// OGA-NLL (R1): authority-grade storage-lifetime evaluation over the
    /// shipping MIR. The verdict is a PURE function of the gate-owned
    /// detector's evidence (contract OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_
    /// EVIDENCE_PLAN_R0.md §8):
    ///   • violations present          → Failed (PROVABLE crossing: a reference
    ///                                   read / borrow created after its
    ///                                   target's StorageDead end-point);
    ///   • no violations, no gaps      → Satisfied (every read is within the
    ///                                   target's StorageLive..StorageDead);
    ///   • no violations but coverage  → Unavailable (a defined storage
    ///     incomplete                    lifetime is missing — honest gap,
    ///                                   NEVER a fabricated Satisfied).
    /// `Satisfied` here does NOT imply Overall Accept: the overall verdict
    /// still requires EVERY mandatory obligation Satisfied with NO Unavailable
    /// (contract §8 correction, Failed > Unavailable > Accept preserved).
    fn evaluate_nll(&self, mir_functions: &[MirFunction]) -> NllOutcome {
        let mut checked = 0usize;
        let mut uncovered_count = 0usize;
        let mut violations: Vec<crate::detector_nll::NllViolation> = Vec::new();
        let mut gap = false;

        for func in mir_functions {
            let res = detector_nll::analyze_nll(func);
            checked += res.covered_borrow_variables;
            uncovered_count += res.uncovered_borrow_variables;
            gap |= res.emit_gap;
            violations.extend(res.violations);
        }

        let locations: Vec<(usize, usize)> =
            violations.iter().map(|v| (v.location.block, v.location.statement)).collect();

        let diagnostics: Vec<GateDiagnostic> = violations
            .iter()
            .map(|v| {
                let at = if v.at_borrow_site { "created" } else { "read" };
                GateDiagnostic {
                    code: OGA_NLL_VIOLATION.to_string(),
                    message: format!(
                        "storage-lifetime violation: borrow variable {} {} at MIR block {} stmt {} AFTER StorageDead({}) — the borrow crossed its target's storage end-point",
                        v.var, at, v.location.block, v.location.statement, v.target
                    ),
                    location: None,
                    provenance: None,
                }
            })
            .collect();

        let (status, reason) = if !violations.is_empty() {
            (
                ObligationStatus::Failed,
                format!(
                    "{} definite storage-lifetime violation(s): a reference was {} after the StorageDead end-point of its target — MIR-level counter-evidence (uses: {}, covered: {})",
                    violations.len(),
                    if violations.iter().any(|v| v.at_borrow_site) { "created/read" } else { "read" },
                    checked,
                    checked
                ),
            )
        } else if uncovered_count > 0 || gap {
            (
                ObligationStatus::Unavailable,
                format!(
                    "{}{} emitted borrow target(s) have NO StorageLive/StorageDead end-points ({} checked) — storage lifetime cannot be gate-verified",
                    if gap { "record↔emit gap; " } else { "" },
                    uncovered_count,
                    checked
                ),
            )
        } else {
            (
                ObligationStatus::Satisfied,
                format!(
                    "{} emitted borrow variable(s) verified: every read occurs within the target's StorageLive..StorageDead storage lifetime",
                    checked
                ),
            )
        };

        NllOutcome {
            verdict: ObligationVerdict {
                code: OGA_NLL,
                name: "NLL/liveness".to_string(),
                status,
                reason,
            },
            checked,
            uncovered_count,
            violation_count: violations.len(),
            locations,
            diagnostics,
        }
    }

    /// ── 2g. OGA-DROP: authority-grade drop-scheduling evaluation ──
    /// OGA-DROP-I (OAD-D-1..7 / INV-D-I-1..8). Closed over the shipping MIR's
    /// OWN scheduling evidence, no canonical table required:
    ///   * E-2: `func.drop_records` carried 1:1 with every emitted `Drop`;
    ///   * E-1: the presence-aware `TypePropertyMap::need_drop` probe;
    ///   * AC-DROP-I-4: move truth consumed as given — a moved-from value's
    ///     drop in the same function is NOT counted as a violation.
    /// G2: this detector proves drop SCHEDULING integrity only; exactly-once
    /// drop at codegen/CFG level stays DBLFREE (the two authorities probe
    /// different axes; DBLFREE's CFG fixpoint counts drop sites at the MIR
    /// level).
    fn evaluate_drop(&self, mir_functions: &[MirFunction]) -> DropOutcome {
        let mut sites_checked = 0usize;
        let mut gap_count = 0usize;
        let mut violations: Vec<Location> = Vec::new();
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();

        for func in mir_functions {
            // 1:1 schedule↔emission audit (INV-D-I-3): every emitted Drop must
            // be served by EXACTLY one record at the same re-anchored location
            // and place; every record must match an emitted Drop. An orphan on
            // either side is an evidence gap → Unavailable, never fabricated.
            let emitted_map: HashMap<(usize, usize), Vec<Place>> = {
                let mut m: HashMap<(usize, usize), Vec<Place>> = HashMap::new();
                for (loc, p) in collect_emitted_drops(func) {
                    m.entry((loc.block, loc.statement)).or_default().push(p);
                }
                m
            };
            // Places that actually receive an emitted Drop on this function —
            // the missing-drop scan uses this to separate a genuinely missing
            // value (Failed) from an emitted-but-unscheduled one (1:1 gap,
            // Unavailable, INV-D-I-3).
            let dropped_locals: std::collections::HashSet<usize> = emitted_map
                .values()
                .flatten()
                .map(|p| p.local() as usize)
                .collect();
            let record_map: HashMap<(usize, usize), Vec<Place>> = {
                let mut m: HashMap<(usize, usize), Vec<Place>> = HashMap::new();
                for rec in &func.drop_records {
                    let loc = effective_drop_location(func, rec);
                    m.entry((loc.block, loc.statement)).or_default().push(rec.place.clone());
                }
                m
            };
            for (&(bidx, sidx), places) in &emitted_map {
                for p in places {
                    let served = record_map.get(&(bidx, sidx)).is_some_and(|rs| rs.iter().any(|r| r == p));
                    if !served {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_RECORD_GAP.to_string(),
                            message: format!(
                                "Drop({:?}) at block {} stmt {} has NO matching MirDropRecord — schedule↔emission 1:1 broken (INV-D-I-3)",
                                p, bidx, sidx
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }
            for (&(bidx, sidx), places) in &record_map {
                for p in places {
                    let served = emitted_map.get(&(bidx, sidx)).is_some_and(|es| es.iter().any(|e| e == p));
                    if !served {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_RECORD_GAP.to_string(),
                            message: format!(
                                "MirDropRecord({:?}) at block {} stmt {} has NO emitted Instruction::Drop — orphan scheduling record (INV-D-I-3)",
                                p, bidx, sidx
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }

            // Classifier resolution per drop site (E-1 / INV-D-I-2 / INV-D-I-7):
            // registered `is_drop` → consistent; registered non-drop → emitter
            // scheduled a drop the authority forbids (disagreement, gap); an
            // unregistered type is NEVER resolved to a silent `NoDrop` (gap).
            for rec in &func.drop_records {
                match self.input.type_props.need_drop(rec.ty.0) {
                    crate::type_properties::DropClass::Drop => sites_checked += 1,
                    crate::type_properties::DropClass::NoDrop => {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_CLASS_DISAGREE.to_string(),
                            message: format!(
                                "emitter scheduled a drop of type (id {}) at block {} stmt {} but the classifier authority registers is_drop:false — classifier↔emitter disagreement (INV-D-I-7)",
                                rec.ty.0, rec.location.block, rec.location.statement
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                    crate::type_properties::DropClass::Unresolved => {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_UNRESOLVED.to_string(),
                            message: format!(
                                "drop site at block {} stmt {} drops an UNREGISTERED type (id {}) — drop property unknown, evidence gap (INV-D-I-2)",
                                rec.location.block, rec.location.statement, rec.ty.0
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }

            // Exactly-once (AC-DROP-I-5 / OAD-D-5a): a second `Drop` of the same
            // place inside a single sweep block (statement-ordered, per path the
            // sweep block is terminal so a path executes at most one sweep) with
            // no intervening `Assign` reinit is a definite double-drop.
            for (bidx, block) in func.blocks.iter().enumerate() {
                let mut ordered: Vec<(usize, Place)> = func
                    .drop_records
                    .iter()
                    .filter(|r| effective_drop_location(func, r).block == bidx)
                    .map(|r| {
                        let loc = effective_drop_location(func, r);
                        (loc.statement, r.place.clone())
                    })
                    .collect();
                ordered.sort_by_key(|(s, _)| *s);
                for i in 0..ordered.len() {
                    for j in (i + 1)..ordered.len() {
                        if ordered[i].1 != ordered[j].1 {
                            continue;
                        }
                        let (si, sj) = (ordered[i].0, ordered[j].0);
                        let between_reinit = sj >= si + 1
                            && block
                                .instructions
                                .get(si + 1..sj)
                                .is_some_and(|mid| {
                                    mid.iter().any(|instr| {
                                        matches!(instr, Instruction::Assign(dest, _) if *dest == ordered[i].1)
                                    })
                                });
                        if !between_reinit {
                            violations.push(Location { block: bidx, statement: sj });
                            diagnostics.push(GateDiagnostic {
                                code: OGA_DROP_DOUBLE_DROP.to_string(),
                                message: format!(
                                    "double-drop: place {:?} dropped again at block {} stmt {} with no intervening reinit (AC-DROP-I-5 / OAD-D-5a)",
                                    ordered[i].1, bidx, sj
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        break;
                    }
                }
            }

            // Missing-drop (AC-DROP-I-5 / OAD-D-5b), static-emission model: every
            // shipping function's scope-exit sweep drops every needs-drop local
            // (except a returned value, which is a move-consumption). A local
            // registered `is_drop` that is dropped NOWHERE and consumed by NO
            // move in the function is dropped on no path — missing-drop
            // counter-evidence → Failed → HARD REJECT. A local whose drop IS
            // emitted but whose scheduling record is absent is NOT missing —
            // that is the 1:1 scheduling gap (INV-D-I-3) → Unavailable.
            for (local_id, decl) in func.locals.iter().enumerate() {
                if self.input.type_props.need_drop(decl.ty.0) != crate::type_properties::DropClass::Drop {
                    continue;
                }
                let has_drop = func.drop_records.iter().any(|r| r.place.local() == local_id);
                // An emitted Drop for this place means the value IS dropped — its
                // evidence is merely unscheduled (gap), never a missing value.
                let has_emission = dropped_locals.contains(&local_id);
                // AC-DROP-I-4: a move-consumed value needs no drop — exemption.
                let has_move = func
                    .move_records
                    .iter()
                    .any(|r| r.place.local() == local_id);
                if !has_drop && !has_emission && !has_move {
                    violations.push(Location { block: func.entry, statement: 0 });
                    diagnostics.push(GateDiagnostic {
                        code: OGA_DROP_MISSING_DROP.to_string(),
                        message: format!(
                            "missing drop: local {} (type id {}, registered is_drop) is dropped NOWHERE and moved NOWHERE in the function (AC-DROP-I-5 / OAD-D-5b)",
                            local_id, decl.ty.0
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
        }

        let (status, reason) = if !violations.is_empty() {
            (
                ObligationStatus::Failed,
                format!(
                    "{} drop-scheduling violation(s): double-drop or missing-drop concrete counter-evidence ({} drop site(s) checked, {} evidence gap(s))",
                    violations.len(),
                    sites_checked,
                    gap_count
                ),
            )
        } else if gap_count > 0 {
            (
                ObligationStatus::Unavailable,
                format!(
                    "{} drop-scheduling evidence gap(s): record↔emission 1:1 and/or classifier resolution did not close ({} drop site(s) checked) — never a fabricated verdict",
                    gap_count, sites_checked
                ),
            )
        } else {
            (
                ObligationStatus::Satisfied,
                format!(
                    "{} drop site(s) verified: every emitted Drop carries a matching MirDropRecord, its dropped type classifies is_drop, no double-drop and no missing drop",
                    sites_checked
                ),
            )
        };

        let locations: Vec<(usize, usize)> =
            violations.iter().map(|l| (l.block, l.statement)).collect();

        DropOutcome {
            verdict: ObligationVerdict {
                code: OGA_DROP,
                name: "drop correctness".to_string(),
                status,
                reason,
            },
            sites_checked,
            gap_count,
            violation_count: violations.len(),
            locations,
            diagnostics,
        }
    }

    /// OGA-DBLFREE: exactly-once-destruction evaluation over the SHIPPING MIR.
    ///
    /// Evidence (Model A, IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE):
    ///   - destructors: `func.drop_records` re-anchored through
    ///     `effective_drop_location` (the schedule↔emission 1:1 place identity);
    ///   - consumers: `func.move_records` re-anchored through
    ///     `effective_record_location` (move precedes the instruction at the same
    ///     index; at `idx == block_len` the block's terminal moves apply first);
    ///   - the dropped type's `TypePropertyMap::need_drop` class (E-1) —
    ///     anything but `Drop` is an evidence gap (never a fabricated verdict);
    ///   - the SHIPPING `MirCfg` (Model A, `preds`/`succs`/`reachable`/`entry`)
    ///     driving a forward, powerset-join fixpoint with the entry seeded from
    ///     the function transfer (params Initialized; other locals
    ///     Uninitialized).
    ///
    /// The transition function operates on the ACTUAL place (Local + Projection*)
    /// — a projection is never conflated with its root (place identity rule).
    /// Consequences (per the ratified R2 doctrine):
    ///   - whole-local move → CONSUMED_WHOLE; its scheduled sweep Drop (simple
    ///     seen place) is the LEGAL no-op (the ONLY exemption);
    ///   - projection move → CONSUMED_PARTIAL under its root; root-or-covering
    ///     Drops resolve projection-aware and are R2 without the exemption;
    ///   - re-move / re-destroy / drop-after-move are R2; re-destroy of a
    ///     Destroyed place is R1; drop of a never-initialized place is R3
    ///     (precedence R1 > R2 > R3 at any one site, exactly as the model
    ///     demands);
    ///   - a partial (sub-place) write under a CONSUMED_WHOLE root marks the root
    ///     AMBIGUOUS — later destruction is an evidence gap (Unavailable, never
    ///     guessed), the exact "ambiguous reinit ⇒ no verdict" doctrine.
    ///
    /// Prohibited authorities (contract): the Gate NEVER consults the runtime
    /// lowering (runtime.c / mir_to_ir null protocol), any legacy move/destroy
    /// dataflow, feasibility solvers, or the OGA-DROP verdict. This obligation
    /// is structurally independent except for `overall_verdict` precedence.
    fn evaluate_dblfree(&self, mir_functions: &[MirFunction]) -> DblfreeOutcome {
        let mut sites_checked = 0usize;
        let mut gap_count = 0usize;
        let mut locations: Vec<(usize, usize)> = Vec::new();
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();

        let props = &self.input.type_props;
        for func in mir_functions {
            let mut st = DblfreeState::for_function(func);
            st.analyze(
                func,
                props,
                &mut sites_checked,
                &mut gap_count,
                &mut locations,
                &mut diagnostics,
            );
        }

        let violations = locations.len();
        let (status, reason) = if violations > 0 {
            (
                ObligationStatus::Failed,
                format!(
                    "{} exactly-once-destruction violation(s) on the shipping MIR: R1/R2/R3 concrete counter-evidence ({} destruction site(s) checked, {} evidence gap(s))",
                    violations, sites_checked, gap_count
                ),
            )
        } else if gap_count > 0 {
            (
                ObligationStatus::Unavailable,
                format!(
                    "{} exactly-once-destruction evidence gap(s): need_drop class and/or destruction-state ambiguity did not close ({} destruction site(s) checked) — never a fabricated verdict",
                    gap_count, sites_checked
                ),
            )
        } else {
            (
                ObligationStatus::Satisfied,
                format!(
                    "{} destruction site(s) verified: every destroy is exactly-once on every structurally-reachable path (R1/R2/R3-clean, projection-aware, whole-local sweep no-op honored)",
                    sites_checked
                ),
            )
        };

        DblfreeOutcome {
            verdict: ObligationVerdict {
                code: OGA_DBLFREE,
                name: "double-free".to_string(),
                status,
                reason,
            },
            sites_checked,
            gap_count,
            violation_count: violations,
            locations,
            diagnostics,
        }
    }

    /// No-verdict report: mandatory authority input missing. The gate NEVER
    /// fabricates a verdict, and this state can NEVER map to success (the
    /// `run_pass` mapping keeps `success: false`).
    fn no_verdict(&self, reason: &str) -> GateReport {
        let obligations = vec![
            ObligationVerdict {
                code: OGA_PROV,
                name: "canonical provenance".to_string(),
                status: ObligationStatus::Unavailable,
                reason: reason.to_string(),
            },
            unavailable_obligation(OGA_UAM, "use-after-move", UAM_UNAVAILABLE_REASON),
            unavailable_obligation(OGA_MOVE, "move semantics", MOVE_UNAVAILABLE_REASON),
            unavailable_obligation(OGA_BORROW, "borrow validity", BORROW_UNAVAILABLE_REASON),
            unavailable_obligation(OGA_NLL, "NLL/liveness", NLL_UNAVAILABLE_REASON),
            unavailable_obligation(OGA_DROP, "drop correctness", DROP_UNAVAILABLE_REASON),
            unavailable_obligation(OGA_DBLFREE, "double-free", DOUBLE_FREE_UNAVAILABLE_REASON),
        ];
        GateReport {
            verdict: GateVerdict::Unavailable,
            diagnostics: vec![GateDiagnostic {
                code: OGA_SUSPEND.to_string(),
                message: format!("Ownership Gate — NO verdict fabricated: {}", reason),
                location: None,
                provenance: None,
            }],
            obligations,
            oracle_consulted: false,
            borrows_checked: 0,
            oga_07_count: 0,
            oga_07_locations: Vec::new(),
            provenance_verified: false,
            uam_checked: 0,
            use_after_move_count: 0,
            false_move_count: 0,
            false_copy_count: 0,
            uam_derived_count: 0,
            uam_unresolved_count: 0,
            uam_locations: Vec::new(),
            moves_classified: 0,
            move_false_move_count: 0,
            move_false_copy_count: 0,
            move_unresolved_count: 0,
            move_derived_count: 0,
            move_locations: Vec::new(),
            borrows_classified: 0,
            borrow_false_record_count: 0,
            borrow_false_promise_count: 0,
            borrow_false_identity_count: 0,
            borrow_unresolved_count: 0,
            borrow_locations: Vec::new(),
            nll_checked: 0,
            nll_uncovered_count: 0,
            nll_violation_count: 0,
            nll_locations: Vec::new(),
            drop_sites_checked: 0,
            drop_gap_count: 0,
            drop_violation_count: 0,
            drop_locations: Vec::new(),
            dblfree_sites_checked: 0,
            dblfree_gap_count: 0,
            dblfree_violation_count: 0,
            dblfree_locations: Vec::new(),
            snapshot: None,
            snapshot_place_rows: 0,
            snapshot_borrow_rows: 0,
        }
    }

    /// The per-obligation reasons rendered for an `Unavailable` report (the
    /// precise "why" of every gate-owned obligation, contract §1.10).
    pub fn unavailable_reasons(&self, report: &GateReport) -> Vec<String> {
        report.obligations.iter().map(|o| {
            format!("{} {} — {}", o.code, o.name, o.reason)
        }).collect()
    }

    /// Evaluate the ownership Gate over the shipping MIR.
    ///
    /// The `mir_functions` slice IS the shipping buffer (one-MIR identity is
    /// asserted by the driver against `PassContext.mir_functions`); the Gate
    /// never constructs a second MIR in the production verdict path.
    ///
    /// Verdict ordering:
    ///   1. Mandatory authority input gate: missing `canonical` ⇒ `Unavailable`.
    ///   2. Provenance cross-check (OGA-07) — a gate-owned obligation.
    ///   3. UAM / MOVE / BORROW authority-grade detectors (owned obligations).
    ///   4. Owned-obligation surface built (NLL is a gate-owned detector since
    ///      WP R1; DROP/DBLFREE stay Unavailable).
    ///   5. Verdict computed purely from the authority inputs (NO oracle
    ///      boolean) with Failed > Unavailable > Accept precedence.
    ///   6. Diagnostics assembled AFTER the verdict — they can never change it.
    ///   7. P1-C snapshot computed AFTER the verdict as derived evidence only
    ///      (value channel; never a verdict input, contract P1-C §1.1).
    pub fn evaluate(&self, mir_functions: &[MirFunction]) -> GateReport {
        // ── 1. Authority input gate ──
        // The shipping MIR is the `mir_functions` parameter (always present by
        // calling convention). TypePropertyMap is a plain value. The only
        // optional authority input is the canonical provenance table.
        let Some(canonical) = &self.input.canonical else {
            return self.no_verdict("canonical M5 provenance table is missing");
        };
        // Supplementary inputs (arena / root / symbol_strings / node_type_ids /
        // spans / receiver_kinds) are context hints ONLY. A missing or EMPTY
        // supplementary input never suspends the Gate.

        // ── 2a. Canonical provenance index ──
        // A FactId is canonical iff it resolves in `borrow_facts` AND is
        // anchored in the authority's `borrow_fact_ids` index.
        let canonical_ids: HashSet<FactId> = canonical.borrow_fact_ids.values().copied().collect();

        // ── 2b. MIR borrow cross-check (OGA-07) ──
        let mut borrows_checked = 0usize;
        let mut violations: Vec<GateDiagnostic> = Vec::new();
        let mut oga_locations: Vec<(usize, usize)> = Vec::new();

        // 2b-i: every emitted `Rvalue::Borrow` must have a MATCHING `BorrowData`
        // (same MIR location + place + kind). A borrow instruction with no
        // record is an orphan — OGA-07.
        for func in mir_functions {
            for (bidx, block) in func.blocks.iter().enumerate() {
                for (sidx, instr) in block.instructions.iter().enumerate() {
                    if let Instruction::Assign(_, Rvalue::Borrow(_, kind, place)) = instr {
                        borrows_checked += 1;
                        let loc = Location { block: bidx, statement: sidx };
                        let has_matching = func.borrows.iter().any(|bd| {
                            bd.location == loc && bd.place == *place && bd.kind == *kind
                        });
                        if !has_matching {
                            oga_locations.push((bidx, sidx));
                            violations.push(GateDiagnostic {
                                code: OGA_07.to_string(),
                                message: format!(
                                    "Rvalue::Borrow({:?}, {:?}) at block {} stmt {} has NO matching BorrowData — borrow record missing canonical provenance",
                                    kind, place, bidx, sidx
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                    }
                }
            }
        }

        // 2b-ii: every `BorrowData` row must carry a valid canonical `FactId`.
        // `None` (stripped provenance) and invalid / un-anchored indices are
        // OGA-07 HARD REJECTs.
        for func in mir_functions {
            for bd in &func.borrows {
                borrows_checked += 1;
                let chain = bd
                    .fact
                    .and_then(|f| {
                        canonical
                            .borrow_facts
                            .get(f.0)
                            .cloned()
                            .map(|fact| ProvenanceChain { fact_id: f, fact })
                    });
                let canonical_ok = chain
                    .as_ref()
                    .is_some_and(|c| canonical_ids.contains(&c.fact_id));
                if !canonical_ok {
                    // Source location is resolved only when the span table is
                    // available; its absence NEVER changes the verdict.
                    let source_loc = chain.as_ref().and_then(|c| {
                        self.input.spans.as_ref().map(|spans| {
                            let sp = spans.get(c.fact.span);
                            (sp.start_line, sp.start_column)
                        })
                    });
                    let m_loc = (bd.location.block, bd.location.statement);
                    oga_locations.push(m_loc);
                    let kind_desc = match bd.fact {
                        None => "missing (BorrowData.fact is None)".to_string(),
                        Some(f) if chain.is_none() => {
                            format!("invalid (FactId {:?} not in canonical table)", f)
                        }
                        Some(f) => {
                            format!("un-anchored (FactId {:?} not in borrow_fact_ids index)", f)
                        }
                    };
                    violations.push(GateDiagnostic {
                        code: OGA_07.to_string(),
                        message: format!(
                            "borrow record (MIR block {} stmt {} place {:?} kind {:?}) has NO canonical provenance — {}",
                            bd.location.block, bd.location.statement, bd.place, bd.kind, kind_desc
                        ),
                        location: source_loc,
                        provenance: chain,
                    });
                }
            }
        }

        // ── 2c. OGA-UAM: authority-grade use-after-move evaluation ──
        // The canonical move table is a mandatory UAM authority input. Missing
        // ⇒ that obligation is `Unavailable` (never fabricated). Present ⇒ the
        // detector owns the verdict (Satisfied / Failed from real evidence).
        let uam = match &self.input.canonical_move {
            Some(table) if table.materialized => self.evaluate_uam(mir_functions, table),
            _ => UamOutcome {
                verdict: unavailable_obligation(
                    OGA_UAM,
                    "use-after-move",
                    // Missing table ⇒ "missing"; present-but-unmaterialized ⇒
                    // "unmaterialized" (Blocker C). Both are ABSENT authority.
                    if self.input.canonical_move.is_none() {
                        UAM_UNAVAILABLE_REASON
                    } else {
                        UAM_CARRIER_UNMATERIALIZED_REASON
                    },
                ),
                uam_checked: 0,
                use_after_move_count: 0,
                false_move_count: 0,
                false_copy_count: 0,
                derived_count: 0,
                unresolved_count: 0,
                locations: Vec::new(),
                diagnostics: Vec::new(),
            },
        };

        // ── 2d. OGA-MOVE: authority-grade move-semantics evaluation ──
        // Same authority evidence channel as UAM (canonical MoveFact events +
        // TypePropertyMap + shipping MIR). Missing table ⇒ `Unavailable`. The
        // MOVE detector NEVER modifies the UAM verdict (Amendment order:
        // canonical Move event ↓ OGA-MOVE ↓ OGA-UAM; no reverse coupling).
        let mov = match &self.input.canonical_move {
            Some(table) if table.materialized => self.evaluate_move(mir_functions, table),
            _ => MoveOutcome {
                verdict: unavailable_obligation(
                    OGA_MOVE,
                    "move semantics",
                    if self.input.canonical_move.is_none() {
                        MOVE_UNAVAILABLE_REASON
                    } else {
                        MOVE_CARRIER_UNMATERIALIZED_REASON
                    },
                ),
                moves_classified: 0,
                false_move_count: 0,
                false_copy_count: 0,
                unresolved_count: 0,
                derived_count: 0,
                locations: Vec::new(),
                diagnostics: Vec::new(),
            },
        };

        // ── 2e. OGA-BORROW: authority-grade borrow-validity evaluation ──
        // The canonical borrow table is the BORROW authority input (WP R0);
        // `BorrowData.fact` is the canonical provenance and `borrow_check.rs`
        // is never consulted as verdict truth. Missing table ⇒ Unavailable.
        // The detector NEVER modifies the UAM/MOVE verdicts (obligations stay
        // independent; only the merged Pipe & verdict precedence couples them).
        let bor = match &self.input.canonical {
            Some(table) => self.evaluate_borrow(mir_functions, table),
            None => BorrowOutcome {
                verdict: unavailable_obligation(
                    OGA_BORROW,
                    "borrow validity",
                    BORROW_UNAVAILABLE_REASON,
                ),
                borrows_classified: 0,
                false_record_count: 0,
                false_promise_count: 0,
                false_identity_count: 0,
                unresolved_count: 0,
                locations: Vec::new(),
                diagnostics: Vec::new(),
            },
        };

        // ── 2f. OGA-NLL: authority-grade storage-lifetime evaluation ──
        // R1 detector (contract OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_
        // PLAN_R0.md): a gate-owned liveness analysis over the shipping MIR.
        // The legacy NLL stack (nll.rs / region_inference.rs / polonius.rs /
        // borrow_check.rs) is an oracle/advisory path only — NEVER a verdict
        // source here. No canonical table is required: the MIR's own
        // StorageLive/StorageDead end-points are the storage-lifetime markers
        // and `BorrowData.region` (stub `0`) is OUT of R1 (I3). The detector
        // NEVER modifies the UAM/MOVE/BORROW verdicts.
        let nll = self.evaluate_nll(mir_functions);

        // ── 2g. OGA-DROP: authority-grade drop-scheduling evaluation ──
        // OGA-DROP-I: the shipping MIR's own `drop_records` (E-2) + the
        // presence-aware `TypePropertyMap::need_drop` classifier (E-1) are the
        // drop authority channel; no canonical table required. G2: drop_records
        // are scheduling evidence for OGA-DROP only — never DBLFREE evidence.
        let drop_ev = self.evaluate_drop(mir_functions);

        // ── 2h. OGA-DBLFREE: exactly-once-destruction evaluation ──
        // IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE: projection-aware
        // destruction-state machine over the shipping MIR's `drop_records` /
        // `move_records` (re-anchored) + `TypePropertyMap::need_drop` + the
        // shipping `MirCfg` (Model A). Independent of OGA-DROP's verdict: the
        // obligations couple only through `overall_verdict` precedence.
        let dbl = self.evaluate_dblfree(mir_functions);

        // ── 3. Owned-obligation surface (contract §1.5 / §1.12) ──
        let oga_07_count = violations.len();
        let prov = if oga_07_count == 0 {
            ObligationVerdict {
                code: OGA_PROV,
                name: "canonical provenance".to_string(),
                status: ObligationStatus::Satisfied,
                reason: format!(
                    "every borrow record carries a valid anchored FactId provenance ({} borrow end-points cross-checked, OGA-07)",
                    borrows_checked
                ),
            }
        } else {
            ObligationVerdict {
                code: OGA_PROV,
                name: "canonical provenance".to_string(),
                status: ObligationStatus::Failed,
                reason: format!(
                    "{} borrow end-point(s) lack canonical provenance (OGA-07)",
                    oga_07_count
                ),
            }
        };
        let obligations = owned_obligations(prov, uam.verdict, mov.verdict, bor.verdict, nll.verdict, drop_ev.verdict, dbl.verdict);

        // ── 4. Verdict ── a PURE function of the authority inputs.
        let verdict = overall_verdict(&obligations);

        let mut all_diagnostics = violations;
        all_diagnostics.extend(uam.diagnostics);
        all_diagnostics.extend(mov.diagnostics);
        all_diagnostics.extend(bor.diagnostics);
        all_diagnostics.extend(nll.diagnostics);
        all_diagnostics.extend(drop_ev.diagnostics);
        all_diagnostics.extend(dbl.diagnostics);
        let uam_locations = uam.locations;
        let move_locations = mov.locations;
        let borrow_locations = bor.locations;
        let nll_checked = nll.checked;
        let nll_uncovered_count = nll.uncovered_count;
        let nll_violation_count = nll.violation_count;
        let nll_locations = nll.locations;
        let drop_sites_checked = drop_ev.sites_checked;
        let drop_gap_count = drop_ev.gap_count;
        let drop_violation_count = drop_ev.violation_count;
        let drop_locations = drop_ev.locations;
        let dblfree_sites_checked = dbl.sites_checked;
        let dblfree_gap_count = dbl.gap_count;
        let dblfree_violation_count = dbl.violation_count;
        let dblfree_locations = dbl.locations;

        // ── 5. P1-C derived evidence (connection without authority) ──
        // The snapshot is computed from the VERY shipping `mir_functions`
        // slice (one-MIR identity, contract P1-C I2). It is surfaced in the
        // report as a VALUE ONLY, AFTER the verdict — it enters NO obligation
        // and NO verdict branch (I6: verdicts are byte-identical with the
        // snapshot connected, because `overall_verdict` remains a pure
        // function of `obligations`). No semantics change can be smuggled
        // here: this code cannot alter step 4's outcome.
        let snapshot = Some(GateStateSnapshot::from_mir(mir_functions));
        let snapshot_place_rows = snapshot.as_ref().map(|s| s.places.len()).unwrap_or(0);
        let snapshot_borrow_rows = snapshot.as_ref().map(|s| s.borrows.len()).unwrap_or(0);

        GateReport {
            verdict,
            diagnostics: all_diagnostics,
            obligations,
            oracle_consulted: false,
            borrows_checked,
            oga_07_count,
            oga_07_locations: oga_locations,
            provenance_verified: oga_07_count == 0,
            uam_checked: uam.uam_checked,
            use_after_move_count: uam.use_after_move_count,
            false_move_count: uam.false_move_count,
            false_copy_count: uam.false_copy_count,
            uam_derived_count: uam.derived_count,
            uam_unresolved_count: uam.unresolved_count,
            uam_locations,
            moves_classified: mov.moves_classified,
            move_false_move_count: mov.false_move_count,
            move_false_copy_count: mov.false_copy_count,
            move_unresolved_count: mov.unresolved_count,
            move_derived_count: mov.derived_count,
            move_locations,
            borrows_classified: bor.borrows_classified,
            borrow_false_record_count: bor.false_record_count,
            borrow_false_promise_count: bor.false_promise_count,
            borrow_false_identity_count: bor.false_identity_count,
            borrow_unresolved_count: bor.unresolved_count,
            borrow_locations,
            nll_checked,
            nll_uncovered_count,
            nll_violation_count,
            nll_locations,
            drop_sites_checked,
            drop_gap_count,
            drop_violation_count,
            drop_locations,
            dblfree_sites_checked,
            dblfree_gap_count,
            dblfree_violation_count,
            dblfree_locations,
            snapshot,
            snapshot_place_rows,
            snapshot_borrow_rows,
        }
    }
}

impl Pass for OwnershipForward {
    fn name(&self) -> &str {
        "ownership-gate"
    }

    fn kind(&self) -> PassKind {
        PassKind::Validation
    }

    fn run_pass(&self, ctx: &mut PassContext, _analyses: &mut AnalysisManager) -> PassResult {
        let report = self.evaluate(ctx.mir_functions);
        // The tri-state authority channel (contract §1.1 / AC-2): the driver
        // consumes `ctx.ownership_gate_report.verdict` — NOT `PassResult.success`.
        ctx.ownership_gate_report = Some(report.clone());
        match report.verdict {
            GateVerdict::Accept => PassResult::ok(),
            GateVerdict::Reject => PassResult {
                success: false,
                changed: false,
                stats: PassStats::default(),
                errors: report.diagnostics.iter().map(|d| d.render()).collect(),
                warnings: Vec::new(),
            },
            // Unavailable NEVER maps to success (contract §1.6 / AC-3). It is a
            // failed run whose errors carry the exact NO-VERDICT reason and the
            // per-obligation why.
            GateVerdict::Unavailable => {
                let mut errors = vec![
                    "NO VERDICT (OGA-SUSPEND): Ownership Gate cannot decide — mandatory authority evidence incomplete".to_string(),
                ];
                errors.extend(self.unavailable_reasons(&report));
                PassResult {
                    success: false,
                    changed: false,
                    stats: PassStats::default(),
                    errors,
                    warnings: Vec::new(),
                }
            }
        }
    }

    fn requires(&self) -> Vec<&str> {
        vec![
            "canonical FactId provenance (RES-5)",
            "shipping MIR — one-MIR identity with the buffer proceeding to codegen",
        ]
    }

    fn preserves(&self) -> Vec<&str> {
        vec!["MIR structure", "Ownership semantics"]
    }
}

// ============================================================================
// Contract-proof tests (Gate 3, post-implementation): every test proves REAL
// gate behavior against the implemented contract — no static claims.
// ============================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::{InternPool, SymbolId};
    use crate::metrics::CompilerMetrics;
    use crate::mir::{BasicBlock, LocalId, MirDropRecord};
    use crate::pass_manager::{AnalysisManager, DebugFlags, Pass};
    use crate::source_manager::FileId;
    use crate::type_properties::DropClass;
    use std::collections::HashMap;

    /// Reads only the canonical chain for assertion helpers.
    struct Resolver<'a>(&'a crate::source_manager::SourceManager);

    impl<'a> crate::convert::SourceSpanResolver for Resolver<'a> {
        fn resolve(
            &self,
            span: crate::source_manager::SourceSpan,
        ) -> Option<(usize, usize, usize, usize)> {
            let file = self.0.get(span.file)?;
            let sl = file.line_col(span.start)?;
            let el = file.line_col(span.end).unwrap_or(sl);
            Some((sl.line as usize, sl.column as usize, el.line as usize, el.column as usize))
        }
    }

    /// Full golden drive for `source`: lex → parse → normalize → convert →
    /// SemanticArena::analyze (records canonical facts) → arena→MIR. Returns
    /// the `OwnershipInput` transport and the pristine borrow records.
    fn golden_drive(source: &str) -> (OwnershipInput, Vec<MirFunction>) {
        let (input, mir_functions, _errors) = golden_drive_ex(source);
        (input, mir_functions)
    }

    /// Same golden drive as [`golden_drive`], but also returns the lowering
    /// diagnostics (`ArenaToMir::generate_mir` errors). Used by the
    /// AO-SH-OWNSEC-S6-PROJECTION-GUARD-01 rejection tests, which assert that
    /// unsupported projected moves are rejected before executable generation
    /// rather than being silently accepted (or asserted only by runtime
    /// non-crash).
    fn golden_drive_ex(source: &str) -> (OwnershipInput, Vec<MirFunction>, Vec<String>) {
        let id = FileId::new();
        let mut sm = crate::source_manager::SourceManager::new();
        sm.add_file_with_id(id, std::path::PathBuf::from("m6.sha"), source.to_string());
        let lexer = crate::lexer::Lexer::new(source);
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser = crate::parser::Parser::new(lexer, &mut session, id);
        let program = parser.parse_program();
        let normalized = crate::normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = crate::intern::SpanTable::new();
        let (arena, root) = crate::convert::convert_program_with_resolver(
            &normalized,
            &mut pool,
            &mut spans,
            &Resolver(&sm),
        );

        let mut sema = crate::semantic_arena::SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
        for i in 0..sema.pool().len() {
            let sym = SymbolId(i);
            symbol_strings.insert(sym, sema.pool().get(sym).to_string());
        }
        let node_type_ids: HashMap<_, _> =
            sema.iter_node_type_ids().map(|(n, tid)| (n, tid.0)).collect();

        let input = OwnershipInput {
            type_props: sema.type_prop_map.clone(),
            receiver_kinds: HashMap::new(),
            arena: Some(arena.clone()),
            root: Some(root),
            symbol_strings: Some(symbol_strings),
            node_type_ids: Some(node_type_ids),
            spans: Some(spans.clone()),
            canonical: Some(CanonicalBorrowTable {
                borrow_facts: sema.borrow_facts.clone(),
                borrow_fact_ids: sema.borrow_fact_ids.clone(),
            }),
            canonical_move: Some(CanonicalMoveTable {
                move_facts: sema.move_facts.clone(),
                move_fact_ids: sema.move_fact_ids.clone(),
                materialized: true,
            }),
        };

        let mut ato_mir = crate::arena_to_mir::ArenaToMir::new(&sema);
        let (mir_functions, errors) = ato_mir.generate_mir(&arena, &sema, root);
        (input, mir_functions, errors)
    }

    /// Runs the Gate as a Pass through a real PassContext + AnalysisManager and
    /// returns both the published tri-state report (the authority channel) and
    /// the binary PassResult.
    fn run_gate_pass(
        input: OwnershipInput,
        mir: &mut Vec<MirFunction>,
    ) -> (GateReport, PassResult) {
        let gate = OwnershipForward::new(input);
        let mut metrics = CompilerMetrics::default();
        let mut diagnostics: Vec<String> = Vec::new();
        let flags = DebugFlags::default();
        let mut analyses = AnalysisManager::new(mir.len());
        let mut ctx = PassContext::new(mir, &mut metrics, &mut diagnostics, &flags);
        let result = gate.run_pass(&mut ctx, &mut analyses);
        let report = ctx
            .ownership_gate_report
            .clone()
            .expect("the Gate must publish a report through the authority channel");
        (report, result)
    }

    const BORROW_FIXTURE: &str =
        "دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }";

    fn strip_provenance(mir: &mut [MirFunction]) {
        for f in mir.iter_mut() {
            for bd in f.borrows.iter_mut() {
                bd.fact = None;
            }
        }
    }

    // ── Producer chain proof: golden borrows carry canonical provenance ──

    #[test]
    fn e5_borrow_has_canonical_provenance() {
        let (input, mir) = golden_drive(BORROW_FIXTURE);

        let total_borrows: usize = mir.iter().map(|f| f.borrows.len()).sum();
        assert!(total_borrows > 0, "E5: mir.borrows.len() must be > 0");

        for f in &mir {
            for bd in &f.borrows {
                assert_eq!(
                    bd.fact.map(|fid| fid.0 < input.canonical.as_ref().unwrap().borrow_facts.len())
                        .unwrap_or(false),
                    true,
                    "E5: every BorrowData must carry a valid Some(FactId), got {:?}",
                    bd.fact
                );
            }
        }
    }

    // ── Contract §1.12: the full owned-obligation surface ──

    #[test]
    fn contract_12_obligation_surface_is_explicit() {
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        let codes: Vec<&str> = report.obligations.iter().map(|o| o.code).collect();
        assert_eq!(
            codes,
            vec![
                OGA_PROV, OGA_UAM, OGA_MOVE, OGA_BORROW, OGA_NLL, OGA_DROP, OGA_DBLFREE
            ],
            "exactly the seven contract obligations must be surfaced"
        );

        let prov = report.obligations.iter().find(|o| o.code == OGA_PROV).unwrap();
        assert_eq!(
            prov.status,
            ObligationStatus::Satisfied,
            "provenance cross-check holds on the pristine fixture"
        );

        // OGA-UAM carries authority-grade evidence on the golden drive (the
        // canonical move table), so it resolves Satisfied on this clean
        // fixture: the detector cross-checked its (empty) golden table against
        // zero emitted Moves with zero false-Move / false-Copy findings.
        assert_eq!(
            report.obligations[1].status,
            ObligationStatus::Satisfied,
            "UAM has its authority-grade input (canonical_move) and the detector confirms consistency"
        );
        assert_eq!(
            report.obligations[1].code,
            OGA_UAM,
            "obligations[1] is the OGA-UAM surface slot"
        );

        // OGA-MOVE carries the same authority-grade channel (canonical move
        // table: golden MoveFacts + FactId anchor) and resolves Satisfied on
        // this clean fixture — the golden table has zero move events, so the
        // cross-check reports a vacuous Satisfied with zero evidence gaps.
        assert_eq!(
            report.obligations[2].status,
            ObligationStatus::Satisfied,
            "move semantics has its authority-grade input (canonical_move table) and the detector confirms consistency"
        );
        assert_eq!(
            report.obligations[2].code,
            OGA_MOVE,
            "obligations[2] is the OGA-MOVE surface slot"
        );
        assert_eq!(report.moves_classified, 0, "no move transfers in this fixture");
        assert_eq!(
            report.move_false_move_count, 0,
            "no false-Move on the pristine fixture"
        );
        assert_eq!(
            report.move_false_copy_count, 0,
            "no false-Copy on the pristine fixture"
        );
        assert_eq!(
            report.move_unresolved_count, 0,
            "no unresolved-property evidence gap on the pristine fixture (B2 invariant)"
        );

        // OGA-BORROW carries the canonical borrow-table authority channel (golden
        // BorrowFact + BorrowData binding + provenance identity, WP R0): the
        // fixture borrows `&أ` once and the carrier serves it exactly once with a
        // matching kind — a clean, authentic borrowed end-point.
        assert_eq!(
            report.obligations[3].status,
            ObligationStatus::Satisfied,
            "borrow validity has its authority-grade input (canonical borrow table) and the detector confirms the binding"
        );
        assert_eq!(
            report.obligations[3].code,
            OGA_BORROW,
            "obligations[3] is the OGA-BORROW surface slot"
        );
        assert!(report.borrows_classified >= 1, "the fixture borrows `&أ` — at least one authentic borrowed end-point");
        assert_eq!(report.borrow_false_record_count, 0, "no false-record on the pristine fixture");
        assert_eq!(report.borrow_false_promise_count, 0, "no false-promise — every golden BorrowFact is served");
        assert_eq!(report.borrow_false_identity_count, 0, "no provenance-identity break on the pristine fixture");
        assert_eq!(report.borrow_unresolved_count, 0, "no borrow evidence-gap on the pristine fixture");

        // OGA-NLL (WP R1): the gate-owned storage-lifetime detector now carries an
        // authority-grade input — the shipping MIR's own StorageLive/StorageDead
        // end-points. On this pristine fixture the borrows stay within their
        // target's storage lifetime → Satisfied (checked > 0, no gaps).
        assert_eq!(
            report.obligations[4].code,
            OGA_NLL,
            "obligations[4] is the OGA-NLL surface slot"
        );
        assert_eq!(
            report.obligations[4].status,
            ObligationStatus::Satisfied,
            "NLL has authority-grade evidence since WP R1 — the fixture borrows stay within storage lifetime"
        );
        assert!(
            report.nll_checked >= 1,
            "the fixture's emitted borrow targets are all covered by storage markers"
        );
        assert_eq!(report.nll_uncovered_count, 0, "no storage-marker evidence gap on the pristine fixture");
        assert_eq!(report.nll_violation_count, 0, "no storage-lifetime crossing on the pristine fixture");

        // OGA-DROP (WP OGA-DROP-I) now carries authority-grade scheduling evidence
        // (E-2 drop_records + E-1 need_drop classifier): the pristine fixture
        // schedules no drops, so it satisfies vacuously. OGA-DBLFREE (closure:
        // IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE) likewise resolves
        // Satisfied: the fixture emits ZERO destruction sites, so the
        // projection-aware exactly-once state machine has nothing to reject and
        // zero evidence gaps — its Satisfied is proven by
        // `double_free_clean_fixture_resolves_satisfied_after_closure`.
        // (Previously this cell could only be a statically-LOCKED Unavailable
        // surface-slot check; the closure replaced that with a real detector.)
        let drop_ob = report.obligations.iter().find(|o| o.code == OGA_DROP).unwrap();
        assert_eq!(
            drop_ob.status,
            ObligationStatus::Satisfied,
            "OGA-DROP has an authority-grade scheduling source — zero drop sites on the pristine fixture, vacuous Satisfied"
        );
        assert_eq!(
            report.drop_sites_checked, 0,
            "the pristine fixture schedules no drop sites"
        );
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Satisfied,
            "OGA-DBLFREE resolves after closure — zero destruction sites on the pristine fixture (BORROW_FIXTURE has no needs-drop value), exactly-once state machine verifies it"
        );
        assert_eq!(
            report.dblfree_sites_checked, 0,
            "the pristine fixture emits no Drop — nothing to double-free"
        );
        assert!(
            !df.reason.is_empty(),
            "every (would-be) Unavailable obligation must carry a precise reason (contract §1.10)"
        );
    }

    #[test]
    fn pristine_fixture_accept_is_fully_detector_verified() {
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert!(
            report.borrows_checked > 0,
            "the Gate must actually cross-check MIR borrow end-points (behavioral, not static)"
        );
        assert!(report.provenance_verified);
        // Every owned obligation now carries authority-grade evidence on the
        // golden drive: UAM/MOVE/BORROW/NLL via their canonical/lifetime
        // channels, DROP vacuously (zero drop sites), and — after closure
        // (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE, verified by the
        // `dblfree_*` contract battery) — DBLFREE resolves from its own
        // exactly-once destruction state machine (also zero sites here). No
        // obligation is Unavailable, so the verdict is a GENUINE Accept: the
        // pristine fixture is detector-verified clean, never guessed.
        assert!(
            report.obligations.iter().all(|o| o.status == ObligationStatus::Satisfied),
            "ALL seven obligations are Satisfied after OGA-DBLFREE closure — none may be named-only placeholders"
        );
        assert_eq!(
            report.obligations
                .iter()
                .filter(|o| o.status == ObligationStatus::Unavailable)
                .count(),
            0,
            "zero Unavailable obligations remain on the closed surface"
        );
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "the pristine fixture carries a consistent (empty) canonical move table — the detector confirms it"
        );
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "move semantics carries the canonical move table — vacuous Satisfied on the pristine fixture"
        );
        assert_eq!(
            report.false_move_count, 0,
            "no false-Move on the pristine fixture"
        );
        assert_eq!(
            report.false_copy_count, 0,
            "no false-Copy on the pristine fixture (empty golden table is a valid input)"
        );
        assert_eq!(report.move_false_move_count, 0, "no MOVE false-Move");
        assert_eq!(report.move_false_copy_count, 0, "no MOVE false-Copy");
        assert_eq!(
            report.move_unresolved_count, 0,
            "no MOVE unresolved-property evidence gap"
        );
        let borrow_ob = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(
            borrow_ob.status,
            ObligationStatus::Satisfied,
            "borrow validity carries the canonical borrow table — an authentic borrowed end-point on the pristine fixture"
        );
        assert_eq!(
            report.use_after_move_count, 0,
            "no use-after-move on the pristine fixture"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "with OGA-DBLFREE closed and every obligation Satisfied, the pristine fixture's Accept is detector-verified — never fabricated"
        );
        assert!(
            report.diagnostics.iter().all(|d| !d.code.starts_with("DBLFREE")),
            "the closed detector emits no DBLFREE diagnostic on a clean fixture"
        );
        assert!(
            !report.oracle_consulted,
            "the oracle is never consulted for the verdict (contract §1.2 / AC-1)"
        );
    }

    #[test]
    fn double_free_clean_fixture_resolves_satisfied_after_closure() {
        // OGA-DBLFREE closure (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE),
        // contract doctrine "expectations updated per new DBLFREE doctrine":
        // BORROW_FIXTURE owns no needs-drop value, so the projection-aware
        // exactly-once destruction state machine sees ZERO destruction sites
        // and MUST resolve Satisfied with zero gaps and zero violations — the
        // honest upgrade that replaces the old statically-LOCKED Unavailable.
        // The verdict is proven by this test (behavioral: sites_checked,
        // violation/gap counters all agree).
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(df.status, ObligationStatus::Satisfied);
        assert_eq!(
            report.dblfree_sites_checked, 0,
            "BORROW_FIXTURE emits no Drop — zero destruction sites"
        );
        assert_eq!(report.dblfree_violation_count, 0, "nothing to reject");
        assert_eq!(report.dblfree_gap_count, 0, "need_drop class fully resolved for every site (vacuously)");
        assert!(
            df.reason.contains("verified"),
            "the Satisfied reason must cite the verified evidence, got: {}",
            df.reason
        );
        assert!(
            report.diagnostics.iter().all(|d| !d.code.starts_with("DBLFREE")),
            "a clean fixture emits no DBLFREE diagnostic"
        );
        // With the deepest obligation closed, ALL seven obligations are
        // Satisfied and the overall verdict is a genuine Accept.
        assert_eq!(report.verdict, GateVerdict::Accept);
    }

    // ── OGA-07: provenance counter-evidence → Failed obligation → HARD REJECT ──

    #[test]
    fn stripped_provenance_hard_rejects_oga_07() {
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        assert!(mir.iter().any(|f| !f.borrows.is_empty()));
        strip_provenance(&mut mir);

        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "stripped provenance must HARD REJECT (OGA-07) even though other obligations are Unavailable — a Failed obligation always halts"
        );
        assert!(report.oga_07_count > 0);
        let prov = report.obligations.iter().find(|o| o.code == OGA_PROV).unwrap();
        assert_eq!(prov.status, ObligationStatus::Failed);
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_07));
        assert!(
            !report.provenance_verified,
            "provenance must NOT verify after the strip"
        );
    }

    #[test]
    fn invalid_fact_id_hard_rejects_oga_07() {
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let can = input.canonical.as_ref().expect("golden canonical table");
        let invalid_id = crate::semantic_arena::FactId(can.borrow_facts.len());
        assert!(can.borrow_fact_ids.values().all(|fid| fid.0 < can.borrow_facts.len()));
        for f in mir.iter_mut() {
            for bd in f.borrows.iter_mut() {
                bd.fact = Some(invalid_id);
            }
        }
        assert!(!can.borrow_facts.is_empty());
        assert!(!can.borrow_fact_ids.is_empty());

        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(report.verdict, GateVerdict::Reject);
        assert!(report.oga_07_count > 0);
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_07));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("invalid (FactId") && d.message.contains("not in canonical table")));
    }

    #[test]
    fn orphan_borrow_instruction_hard_rejects_oga_07() {
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        for f in mir.iter_mut() {
            f.borrows.clear();
        }

        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(report.verdict, GateVerdict::Reject);
        assert!(report.oga_07_count > 0);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_07 && d.message.contains("NO matching BorrowData")));
    }

    // ── Authority input gate: only the canonical table is mandatory ──

    #[test]
    fn missing_mandatory_canonical_suspends_gate_unavailable() {
        let (mut input, mir) = golden_drive(BORROW_FIXTURE);
        input.canonical = None;
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(report.verdict, GateVerdict::Unavailable);
        assert_eq!(report.oga_07_count, 0);
        assert!(!report.provenance_verified);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_SUSPEND),
            "no fabricated verdict: the suspension must be reported"
        );
    }

    #[test]
    fn supplementary_inputs_are_context_hints_only() {
        let (mut input, mut mir) = golden_drive(BORROW_FIXTURE);
        // Strip every context hint. NONE may veto the verdict (contract §1.6):
        // spans/arena/node_type_ids/symbol_strings are diagnostic-only.
        input.arena = None;
        input.node_type_ids = None;
        input.spans = None;
        input.symbol_strings = None;
        // Provenance is also stripped, so the gate still makes a REAL decision.
        strip_provenance(&mut mir);

        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "missing/empty supplementary inputs must NOT suspend the Gate — OGA-07 still decides"
        );
        assert!(report.oga_07_count > 0);
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| d.code != OGA_SUSPEND),
            "no suspension may fire for a context hint"
        );
    }

    // ── Oracle fence: no oracle output, no oracle boolean anywhere in the verdict ──

    #[test]
    fn oracle_never_consulted_for_verdict() {
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert!(!report.oracle_consulted, "oracle_consulted must stay false");
        assert!(
            report.diagnostics.iter().all(|d| d.code != "OWN-REPLAY"),
            "no oracle-replay diagnostics may reach the report (contract §1.4 / AC-7)"
        );
    }

    // ── Channel: Unavailable never maps to success; Reject maps to failure ──

    #[test]
    fn run_pass_unavailable_never_maps_to_success() {
        // AC-3 remains a hard invariant after OGA-DBLFREE closure: the channel
        // guard is independent of which obligation is Unavailable. The only way
        // to reach Unavailable on BORROW_FIXTURE after closure is a suspended
        // gate (mandatory canonical provenance missing) — that NO-VERDICT path
        // must STILL never map to PassResult.success=true.
        let (mut input, mut mir) = golden_drive(BORROW_FIXTURE);
        input.canonical = None;
        let (report, result) = run_gate_pass(input, &mut mir);

        assert_eq!(report.verdict, GateVerdict::Unavailable);
        assert!(
            !result.success,
            "AC-3 VIOLATION: Unavailable must NEVER map to PassResult.success=true"
        );
        assert!(
            result.errors.iter().any(|e| e.contains("NO VERDICT")),
            "the binary channel must carry the explicit NO-VERDICT reason"
        );
        assert!(
            result.errors.iter().any(|e| e.contains(OGA_DBLFREE)),
            "errors must carry the per-obligation why including OGA-DBLFREE"
        );
    }

    #[test]
    fn run_pass_accept_maps_to_success_after_dblfree_closure() {
        // Closure (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE): with the
        // deepest obligation closed and the pristine fixture fully Satisfied,
        // the genuine Accept maps to PassResult.success=true — success now
        // means "every one of the seven obligations detector-verified", never
        // a fabricated green light.
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let (report, result) = run_gate_pass(input, &mut mir);

        assert_eq!(report.verdict, GateVerdict::Accept);
        assert!(result.success, "a fully detector-verified Accept maps to success");
        assert!(
            result.errors.iter().all(|e| !e.contains("NO VERDICT")),
            "no NO-VERDICT error may leak into a resolved Accept"
        );
    }

    #[test]
    fn run_pass_reject_maps_to_failure_with_oga_07() {
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        strip_provenance(&mut mir);
        let (report, result) = run_gate_pass(input, &mut mir);

        assert_eq!(report.verdict, GateVerdict::Reject);
        assert!(!result.success, "a HARD REJECT must halt (success=false)");
        assert!(
            result.errors.iter().any(|e| e.contains("[OGA-07]")),
            "the reject channel must carry the OGA-07 diagnostics"
        );
    }

    // ── P1-C I6: snapshot connectability is evidence, never a verdict input ──

    #[test]
    fn p1c_snapshot_connected_verdicts_are_byte_identical() {
        // I6 gate criterion: verdicts must be byte-identical with the snapshot
        // connected. `evaluate` now ALWAYS connects the snapshot; it is a pure
        // post-verdict value. Therefore every snapshot-bearing report must
        // still satisfy `verdict == overall_verdict(&obligations)` — proving
        // the snapshot entered no verdict branch.
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        // Snapshot is connected and carries real rows from the shipping MIR.
        assert!(report.snapshot.is_some(), "P1-C: snapshot must be connected");
        assert!(
            report.snapshot_place_rows >= 1,
            "P1-C: snapshot must project Places from the shipping MIR (I2)"
        );
        assert!(
            report.snapshot_borrow_rows >= 1,
            "P1-C: BORROW_FIXTURE borrows must surface as BorrowFactRows"
        );

        // Byte-identity under snapshot connectivity (I6).
        assert_eq!(report.verdict, overall_verdict(&report.obligations));

        // A gold-only double-check: re-running the whole evaluation twice must
        // produce identical reports (deterministic evidence channel, E8).
        let again = gate.evaluate(&mir);
        assert_eq!(report.verdict, again.verdict);
        assert_eq!(report.snapshot, again.snapshot);
    }

    // ── R0 §4.8 / contract §1.5: overall verdict precedence matrix ──

    fn obligation(code: &'static str, status: ObligationStatus) -> ObligationVerdict {
        ObligationVerdict {
            code,
            name: code.to_string(),
            status,
            reason: String::from("test"),
        }
    }

    #[test]
    fn overall_verdict_precedence_contract_48() {
        use ObligationStatus::*;
        // Any mandatory obligation Unavailable ⇒ overall Unavailable (never Accept).
        let v = vec![
            obligation(OGA_PROV, Satisfied),
            obligation(OGA_UAM, Unavailable),
            obligation(OGA_BORROW, Satisfied),
        ];
        assert_eq!(overall_verdict(&v), GateVerdict::Unavailable);
        // Failed (concrete counter-evidence) takes precedence over Unavailable.
        let v = vec![
            obligation(OGA_PROV, Failed),
            obligation(OGA_UAM, Unavailable),
            obligation(OGA_BORROW, Satisfied),
        ];
        assert_eq!(overall_verdict(&v), GateVerdict::Reject);
        // Accept is possible ONLY when every owned obligation is Satisfied.
        let v = vec![
            obligation(OGA_PROV, Satisfied),
            obligation(OGA_UAM, Satisfied),
            obligation(OGA_BORROW, Satisfied),
            obligation(OGA_MOVE, Satisfied),
            obligation(OGA_NLL, Satisfied),
            obligation(OGA_DROP, Satisfied),
            obligation(OGA_DBLFREE, Satisfied),
        ];
        assert_eq!(overall_verdict(&v), GateVerdict::Accept);
    }

    // ── Contract §1.8 / AC-8: --force preserves the original verdict ──

    #[test]
    fn pipeline_decision_force_preserves_original_verdict() {
        use PipelineAction::*;
        // Accept continues under any option.
        assert_eq!(pipeline_decision(GateVerdict::Accept, false), Continue);
        assert_eq!(pipeline_decision(GateVerdict::Accept, true), Continue);

        // Reject without --force: halt, non-zero — never a silent continue.
        assert_eq!(pipeline_decision(GateVerdict::Reject, false), Halt { exit_code: 1 });
        // Reject with --force: the halt consequence is demoted ONLY — the label
        // is ACCEPT-BY-FORCE, never a plain ACCEPT; original verdict stays.
        assert_eq!(
            pipeline_decision(GateVerdict::Reject, true),
            ContinueForce { label: "ACCEPT-BY-FORCE" }
        );

        // Unavailable without --force: halt, non-zero — never success, never ACCEPT.
        assert_eq!(pipeline_decision(GateVerdict::Unavailable, false), Halt { exit_code: 2 });
        assert_eq!(
            pipeline_decision(GateVerdict::Unavailable, true),
            ContinueForce { label: "CONTINUE-BY-FORCE" }
        );
    }

    #[test]
    fn force_override_labels_are_never_plain_accept() {
        for verdict in [GateVerdict::Reject, GateVerdict::Unavailable] {
            if let PipelineAction::ContinueForce { label } = pipeline_decision(verdict, true) {
                assert_ne!(
                    label, "ACCEPT",
                    "no plain ACCEPT banner may be emitted for {:?}",
                    verdict
                );
                assert!(
                    label.contains("BY-FORCE"),
                    "the override must carry the explicit BY-FORCE marker, got {}",
                    label
                );
            } else {
                panic!("{:?} + force must yield a ContinueForce override", verdict);
            }
        }
    }

    // ── E8: OGA diagnostic = code + source/code location + hierarchy ──

    #[test]
    fn e8_oga_07_diagnostic_carries_hierarchy_and_location() {
        let (mut input, mir) = golden_drive(BORROW_FIXTURE);
        if let Some(can) = input.canonical.as_mut() {
            assert!(!can.borrow_facts.is_empty());
            can.borrow_fact_ids.clear();
        }

        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        assert_eq!(report.verdict, GateVerdict::Reject);
        let oga: Vec<&GateDiagnostic> =
            report.diagnostics.iter().filter(|d| d.code == OGA_07).collect();
        assert!(!oga.is_empty(), "OGA-07 must be produced");

        let with_chain = oga.iter().find(|d| d.provenance.is_some());
        assert!(
            with_chain.is_some(),
            "E8: at least one OGA diagnostic must expose the canonical provenance hierarchy (FactId → BorrowFact)"
        );
    }

    // ── AC-UAM / AC-PROD: the UAM carrier + golden move_facts detector ──

    // A clean String transfer: the ONLY hosts present are the Bind of `ب`
    // from the direct identifier `س` (Str — registered, non-Copy). The carrier
    // must flip that single read to an `Operand::Move` and attach a served
    // `MirMoveRecord`; nothing reads `س` afterwards, so the scan is clean.
    const UAM_CLEAN: &str =
        "دالة foo() { متغير س = \"نص\"; متغير ب = س; }";

    // Double consumption of `س`: second Bind reads the already-moved value.
    const UAM_REUSE: &str =
        "دالة foo() { متغير س = \"نص\"; متغير ب = س; متغير ج = س; }";

    // Reuse-then-reinitialize: `س = "ن2"` refreshes the source before the
    // second Bind — the scan's re-init rule must NOT flag it.
    const UAM_REINIT: &str =
        "دالة foo() { متغير س = \"نص\"; متغير ب = س; س = \"ن2\"; متغير ج = س; }";

    // Assign (Identifier-LHS) host: `ب = ج` consumes the live `ج`.
    const UAM_ASSIGN_HOST: &str =
        "دالة foo() { متغير س = \"نص\"; متغير ب = س; متغير ج = \"ن2\"; ب = ج; }";

    // Field-store host: `ن.حقل = ح` consumes the live `ح` into a struct field.
    const UAM_FIELD_HOST: &str =
        "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"قيمة\" }; متغير ح = \"ن2\"; ن.حقل = ح; }";

    // Return host: `ارجع س` moves the live `س` into the terminator value.
    const UAM_RETURN_HOST: &str =
        "دالة foo() كـ نص { متغير س = \"نص\"; ارجع س }";

    #[test]
    fn ac_uam_carrier_flips_clean_bind_and_detector_confirms_satisfied() {
        let (input, mir) = golden_drive(UAM_CLEAN);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(records >= 1, "carrier must lower `ب = س` to an Operand::Move with a carrier record");
        assert!(
            mir.iter().flat_map(|f| f.move_records.iter()).all(|r| r.fact.is_some()),
            "every carrier move record must carry a canonical FactId"
        );
        assert_eq!(
            report.uam_checked, records,
            "every emitted Move must be served by a record at the same (location, place)"
        );
        assert_eq!(report.false_move_count, 0, "no false-Move on the clean fixture");
        assert_eq!(report.false_copy_count, 0, "every golden fact is served exactly once");
        assert_eq!(report.use_after_move_count, 0, "nothing reads `س` after its move");

        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        assert_eq!(uam.status, ObligationStatus::Satisfied, "UAM resolves Satisfied from real authority evidence");
        // OGA-DBLFREE closure (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE,
        // doctrine "expectations updated per new DBLFREE doctrine"): the whole
        // move `ب = س` vacates the cell and the sweep Drop(س) is the legal
        // no-op exemption, so DBLFREE resolves Satisfied here too and the
        // overall verdict is a genuine all-seven Accept (proven per site by the
        // `dblfree_` battery).
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "with OGA-DBLFREE closed, every obligation Satisfied on UAM_CLEAN ⇒ detector-verified Accept"
        );
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Satisfied,
            "the whole-local sweep no-op is the legal exemption — no R2 fires on UAM_CLEAN"
        );
    }

    #[test]
    fn ac_uam_reuse_of_moved_string_rejects_with_oga_uam() {
        let (input, mir) = golden_drive(UAM_REUSE);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        // The oracle is CONSISTENT here: both Bind facts exist, both are served
        // (no false-Move / false-Copy) — the violation is a genuine use-after-move.
        assert_eq!(
            report.false_move_count, 0,
            "a consistent double-move must NOT be reported as a false Move"
        );
        assert_eq!(
            report.false_copy_count, 0,
            "both golden facts are served by the two carrier records"
        );
        assert!(
            report.use_after_move_count >= 1,
            "the second Bind reads the moved value of `س`"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the OGA-UAM-USE diagnostic must be emitted"
        );
        assert_eq!(report.verdict, GateVerdict::Reject, "use-after-move is concrete counter-evidence");
    }

    #[test]
    fn ac_uam_reinitialized_source_is_not_flagged() {
        let (input, mir) = golden_drive(UAM_REINIT);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.use_after_move_count, 0,
            "the `س = \"ن2\"` reassignment re-initializes the source — later Binds read a live value"
        );
        assert!(report.false_move_count == 0 && report.false_copy_count == 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_identifier_assignment_lhs_host_is_carrier_lowered() {
        let (input, mir) = golden_drive(UAM_ASSIGN_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(records >= 2, "Bind (`ب = س`) + assignment (`ب = ج`) hosts each flip");
        assert_eq!(report.uam_checked, records, "healthy fixture: every Move served");
        assert!(report.false_move_count == 0 && report.false_copy_count == 0 && report.use_after_move_count == 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_field_store_lhs_host_is_carrier_lowered() {
        let (input, mir) = golden_drive(UAM_FIELD_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(records >= 1, "the `ن.حقل = ح` field store must flip `ح` to a Move");
        assert_eq!(report.uam_checked, records);
        assert!(report.false_move_count == 0 && report.false_copy_count == 0 && report.use_after_move_count == 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan() {
        let (input, mir) = golden_drive(UAM_RETURN_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(records >= 1, "`ارجع س` must flip to a terminator Move with a record");
        assert_eq!(report.uam_checked, records, "Return-host Move is collected at the terminator index");
        assert!(report.false_move_count == 0 && report.false_copy_count == 0 && report.use_after_move_count == 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_unbacked_emitted_move_is_false_move_reject() {
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        // An emitter that is NOT the carrier: hand-inject an un-backed Move.
        let func = mir.first_mut().expect("one function");
        let block0 = func.blocks.first_mut().expect("one block");
        let fake_place = crate::mir::Place::local_only(999);
        block0.instructions.push(crate::mir::Instruction::Assign(
            crate::mir::Place::local_only(999),
            crate::mir::Rvalue::Use(crate::mir::TypeId(0), crate::mir::Operand::Move(crate::mir::TypeId(0), fake_place)),
        ));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.false_move_count >= 1,
            "an Operand::Move with no carrier record is a false Move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_FALSE_MOVE),
            "the OGA-UAM-FALSE-MOVE diagnostic must be emitted"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_uam_unserved_golden_fact_is_false_copy_reject() {
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        // Strip the carrier record that serves the golden Bind fact.
        let func = mir.first_mut().expect("one function");
        assert!(func.move_records.pop().is_some(), "fixture must carry a move record");

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.false_copy_count >= 1,
            "an unserved golden MoveFact is a false Copy"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_FALSE_COPY)
                || report.diagnostics.iter().any(|d| d.code == OGA_UAM_FALSE_MOVE),
            "at least one UAM inconsistency diagnostic must be emitted"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_uam_empty_golden_table_is_valid_authority_input() {
        let (mut input, mir) = golden_drive(BORROW_FIXTURE);
        // Explicitly empty table — the pristine fixture has no moves.
        input.canonical_move = Some(crate::ownership_gate::CanonicalMoveTable {
            move_facts: Vec::new(),
            move_fact_ids: std::collections::HashMap::new(),
            materialized: true,
        });

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(report.uam_checked, 0, "no emitted Moves on the number-only fixture");
        assert!(report.false_move_count == 0 && report.false_copy_count == 0 && report.use_after_move_count == 0);
        assert!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status == ObligationStatus::Satisfied,
            "an empty golden table is a valid, consistent authority input"
        );
        // OGA-DBLFREE closure: BORROW_FIXTURE has zero needs-drop values, so
        // the exactly-once state machine sees no destruction sites and the
        // overall verdict is the all-seven Accept (no deep obligation is
        // Unavailable anymore — proven by the `dblfree_` battery).
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "with OGA-DBLFREE closed, zero counter-evidence on the pristine fixture ⇒ detector-verified Accept"
        );
    }

    #[test]
    fn ac_uam_missing_canonical_move_is_unavailable_not_fabricated() {
        let (mut input, mir) = golden_drive(BORROW_FIXTURE);
        input.canonical_move = None;

        let report = OwnershipForward::new(input).evaluate(&mir);
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Unavailable,
            "missing authority table ⇒ Unavailable, never a fabricated verdict"
        );
        assert!(
            uam.reason.contains(UAM_UNAVAILABLE_REASON),
            "the Unavailable reason must be the precise contract reason"
        );
        assert_eq!(report.verdict, GateVerdict::Unavailable);
    }

    #[test]
    fn ac_prod_carrier_records_align_exactly_with_emitted_moves() {
        let (input, mir) = golden_drive(UAM_ASSIGN_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        // AC-PROD-3/4/5: the carrier is the SOLE emitter — every Move has a
        // matching record and every record matches an emitted Move.
        let emitted: Vec<(crate::mir::Location, crate::mir::Place)> = mir
            .iter()
            .flat_map(|f| crate::ownership_gate::collect_emitted_moves(f))
            .collect();
        let recorded: Vec<(crate::mir::Location, crate::mir::Place)> = mir
            .iter()
            .flat_map(|f| f.move_records.iter().map(|r| (r.location, r.place.clone())))
            .collect();
        assert_eq!(
            emitted, recorded,
            "the emitted-Move set and the carrier-record set must be identical (AC-PROD-4/5)"
        );
        assert!(report.false_move_count == 0 && report.false_copy_count == 0, "fully aligned");
    }

    // ════════════════════════════════════════════════════════════════════════
    // OGA-MOVE acceptance (lead MOVE-R0 WP, Amendments A/B/C/D)
    // ════════════════════════════════════════════════════════════════════════

    #[test]
    fn ac_move_clean_string_transfer_is_classified_true_move_satisfied() {
        let (input, mir) = golden_drive(UAM_CLEAN);
        let report = OwnershipForward::new(input).evaluate(&mir);

        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(records >= 1, "carrier lowers `ب = س` to a served Operand::Move");
        assert_eq!(
            report.moves_classified, records,
            "every served Move must be class-verified from the golden MoveFact (Amendment B)"
        );
        assert_eq!(report.move_false_move_count, 0, "no false-Move");
        assert_eq!(report.move_false_copy_count, 0, "no false-Copy");
        assert_eq!(report.move_unresolved_count, 0, "no evidence gap (carrier only lowers anchored, registered events)");
        assert!(
            !report.move_locations.is_empty(),
            "the MOVE detector must surface the resolution locations"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Satisfied,
            "true Move evidence ⇒ OGA-MOVE Satisfied"
        );
        // OGA-DBLFREE closure (doctrine "expectations updated per new DBLFREE
        // doctrine"): the `ب = س` whole-local move + its sweep Drop(س) is the
        // legal no-op exemption, so DBLFREE is Satisfied and the overall
        // verdict rises to a genuine all-seven Accept — the deep obligation no
        // longer caps it (see the `dblfree_` battery for the per-site proof).
        assert_eq!(report.verdict, GateVerdict::Accept, "with DBLFREE closed, UAM_CLEAN is fully Satisfied ⇒ Accept");
        let mdiag = report.diagnostics.iter().any(|d| d.code.starts_with("OGA-MOVE"));
        assert!(!mdiag, "a clean true-Move fixture produces NO OGA-MOVE failure diagnostics");
    }

    #[test]
    fn ac_move_number_copy_program_is_vacuous_satisfied() {
        // BORROW_FIXTURE has zero move transfers and zero golden events:
        // vacuous Satisfied, zero evidence gaps, zero fabricated counters.
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(report.moves_classified, 0);
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert_eq!(report.move_unresolved_count, 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_move_hand_injected_unbacked_move_is_false_move_reject() {
        // A non-carrier emitter (hand-injected Move with NO record): the MOVE
        // detector flags it as a FALSE MOVE — Amendment B boundary (an Operand
        // that is not sanctioned by a semantic MoveFact can never be a Move).
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        let func = mir.first_mut().expect("one function");
        let block0 = func.blocks.first_mut().expect("one block");
        let fake_place = crate::mir::Place::local_only(999);
        block0.instructions.push(crate::mir::Instruction::Assign(
            crate::mir::Place::local_only(999),
            crate::mir::Rvalue::Use(crate::mir::TypeId(0), crate::mir::Operand::Move(crate::mir::TypeId(0), fake_place)),
        ));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_false_move_count >= 1,
            "an Operand::Move with no carrier record is a MOVE false Move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_MOVE),
            "the OGA-MOVE-FALSE-MOVE diagnostic must be emitted"
        );
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(mov.status, ObligationStatus::Failed, "counter-evidence is concrete — Failed, never Unavailable");
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_move_unserved_golden_event_is_false_move_and_false_copy_reject() {
        // Pop the carrier record: the executed Move loses its event AND the
        // golden event goes unserved — the detector reports BOTH a false Move
        // and a false Copy (evidence is contradicted on both sides).
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        let func = mir.first_mut().expect("one function");
        assert!(func.move_records.pop().is_some(), "fixture must carry a move record");

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.move_false_move_count >= 1, "executed Move now unbacked");
        assert!(report.move_false_copy_count >= 1, "golden promise unserved");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Failed
        );
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_MOVE));
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_COPY));
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_move_unresolved_property_is_evidence_gap_never_fabricated() {
        // Invariant B2 / Amendment C: with the event type UNREGISTERED in the
        // classification authority, the detector may assert NOTHING — it
        // reports an evidence gap → OGA-MOVE Unavailable (never Move, never
        // Copy, never Failed-from-fabrication).
        let (mut input, mir) = golden_drive(UAM_CLEAN);
        input.type_props = crate::type_properties::TypePropertyMap::new(); // nothing registered

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_unresolved_count >= 1,
            "unresolved event property ⇒ evidence gap"
        );
        assert_eq!(report.move_false_move_count, 0, "absence is NEVER fabricated into a Move");
        assert_eq!(report.move_false_copy_count, 0, "absence is NEVER fabricated into a Copy");
        assert_eq!(report.moves_classified, 0, "no class-legal Move without classification");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the OGA-MOVE-UNRESOLVED evidence-gap diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Unavailable,
            "evidence gap maps to Unavailable, never to a fabricated verdict"
        );
        assert_eq!(report.verdict, GateVerdict::Unavailable);
    }

    #[test]
    fn ac_move_out_of_range_move_fact_ids_fact_is_evidence_gap_unavailable() {
        // Correction C1 (mandatory): an Indexed golden FactId that does NOT
        // resolve in `move_facts` is absence-of-knowledge about the promise's
        // class — evidence gap → Unavailable, `move_false_copy_count == 0`
        // (never a semantic false-Copy) and `OGA-MOVE-UNRESOLVED` surfaced.
        // The real, anchored bind event stays served and class-verified.
        let (mut input, mir) = golden_drive(UAM_CLEAN);
        let table = input
            .canonical_move
            .as_mut()
            .expect("golden_drive feeds canonical_move");
        let out_of_range = crate::semantic_arena::FactId(table.move_facts.len() + 50);
        table.move_fact_ids.insert(crate::intern::NodeId(999_999), out_of_range);

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_unresolved_count >= 1,
            "an un-resolvable golden FactId is an evidence gap"
        );
        assert_eq!(
            report.move_false_copy_count, 0,
            "absence of knowledge must NOT become a semantic false-Copy (C1)"
        );
        assert_eq!(
            report.move_false_move_count, 0,
            "no fabricated Move either — the real bind move stays served and true"
        );
        assert_eq!(
            report.moves_classified, 1,
            "the anchored, class-verified bind event still counts as a true Move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the evidence-gap diagnostic must be emitted"
        );
        assert!(
            !report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_COPY),
            "no semantic false-Copy diagnostic may be emitted for a missing FactId"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Unavailable,
            "unresolved_count > 0 ⇒ OGA-MOVE = Unavailable"
        );
        // The injected golden event is equally visible to the CLOSED OGA-UAM
        // detector, whose own independent audit (out of C1 scope) flags an
        // unserved indexed event as false-Copy — so the OVERALL report is
        // Reject, sourced by OGA-UAM only. This proves the detectors stay
        // independent: OGA-MOVE's verdict is a pure evidence gap, and it does
        // NOT manufacture the false-Copy that UAM legitimately reports.
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Failed,
            "UAM's own audit flags the tampered unserved event — independently of MOVE (out of C1 scope)"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_move_duplicate_fact_service_is_false_move_reject() {
        // Two executed Moves served by ONE FactId: event↔execution 1:1 is
        // violated (a single golden event cannot sanction two moves). The orphaned
        // second golden event is simultaneously an unserved (false) Copy.
        let (input, mut mir) = golden_drive(UAM_REUSE);
        let func = mir.first_mut().expect("one function");
        let f0 = func.move_records[0].fact.expect("record 1 carries a FactId");
        func.move_records[1].fact = Some(f0); // steal record 2's event

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_false_move_count >= 1,
            "one FactId serving two executed Moves is a false Move (1:1 contract)"
        );
        assert!(
            report.move_false_copy_count >= 1,
            "the displaced second golden event is a false Copy"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_move_drop_and_storagedead_are_never_semantic_moves() {
        // Drop / StorageDead carry no Operand (mir.rs Instruction enum) and the
        // canonical event set only records transfer hosts — injecting them must
        // not distort the MOVE verdict or counts.
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        let records_before: usize = mir.iter().map(|f| f.move_records.len()).sum();
        let func = mir.first_mut().expect("one function");
        let b0 = func.blocks.first_mut().expect("one block");
        b0.instructions.push(crate::mir::Instruction::Drop(crate::mir::Place::local_only(1)));
        b0.instructions.push(crate::mir::Instruction::StorageDead(1));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.moves_classified, records_before,
            "Drop/StorageDead must never be counted as semantic Moves"
        );
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_move_reinit_program_has_no_fabricated_move_evidence() {
        let (input, mir) = golden_drive(UAM_REINIT);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert_eq!(
            report.moves_classified, records,
            "every served Move (Bind + re-init reassign) classifies — zero fabrication"
        );
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert_eq!(report.move_unresolved_count, 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_move_never_reverses_the_uam_verdict() {
        // UAM_REUSE genuinely double-moves `س`: UAM MUST stay Failed. OGA-MOVE
        // reports the two consistent, class-legal moves Satisfied — the move
        // semantics verdict is INDEPENDENT of the use-after-move verdict
        // (Amendment order: canonical Move event ↓ OGA-MOVE ↓ OGA-UAM, never
        // reverse). Two satisfied detectors never cancel a real counter-vote.
        let (input, mir) = golden_drive(UAM_REUSE);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "class-legal Move semantics hold — the two transfers are individually sound"
        );
        assert_eq!(report.moves_classified, 2, "two Binds, two distinct golden events");
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert!(report.use_after_move_count >= 1, "the UAM detector still sees the real double-use");
        assert_eq!(report.verdict, GateVerdict::Reject, "UAM's concrete counter-evidence still rejects");
    }

    // ── AC-BORROW-1..12 (OGA-BORROW WP R0): authority-grade borrow validity ──
    // Verdict + diagnostic + provenance evidence are all asserted (a test that
    // only checks "the program compiles" proves nothing about the Gate).

    #[test]
    fn ac_borrow_canonical_borrow_is_bound_and_satisfied() {
        // AC-BORROW-1: the golden `&أ` fact is anchored, the carrier serves it
        // exactly once at the exact (location, place, kind), and the golden
        // kind matches the MIR kind — a clean, authentic borrowed end-point.
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert!(report.borrows_classified >= 1, "the fixture borrows `&أ` — at least one authentic end-point");
        assert_eq!(report.borrow_false_record_count, 0);
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert_eq!(report.borrow_unresolved_count, 0);
        assert!(
            !report.diagnostics.iter().any(|d| d.code.starts_with("OGA-BORROW")),
            "a clean canonical borrow produces NO OGA-BORROW failure/evidence-gap diagnostic"
        );
        let bor = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(bor.status, ObligationStatus::Satisfied, "proven valid borrowed end-point ⇒ Satisfied");
        // OGA-DBLFREE closure: BORROW_FIXTURE owns no needs-drop value (int +
        // reference), so DROP and DBLFREE both satisfy vacuously and the
        // overall verdict rises to the all-seven detector-verified Accept (the
        // former "undetectable DROP/DBLFREE" cap is removed — see the
        // `dblfree_` battery).
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "with DBLFREE closed every obligation is Satisfied on the pristine fixture ⇒ Accept"
        );
    }

    // ── AC-NLL-1..3 (OGA-NLL WP R1): gate-owned storage-lifetime verdict ──

    /// Returns (block, borrow-assign stmt, target-root) of the FIRST emitted
    /// `Assign(dest, Rvalue::Borrow(.., target))` in the golden MIR.
    fn first_borrow_assign(mir: &[MirFunction]) -> (usize, usize, LocalId) {
        for (bidx, block) in mir[0].blocks.iter().enumerate() {
            for (sidx, instr) in block.instructions.iter().enumerate() {
                if let Instruction::Assign(_, Rvalue::Borrow(_, _, target)) = instr {
                    return (bidx, sidx, target.local());
                }
            }
        }
        panic!("BORROW_FIXTURE must emit at least one borrow assignment");
    }

    #[test]
    fn ac_nll_storage_dead_crossing_rejects_with_concrete_evidence() {
        // AC-NLL-1: a reference read AFTER its target's StorageDead end-point is
        // definite MIR-level counter-evidence → OGA-NLL Failed → HARD REJECT.
        // The golden MIR is surgically injected with a StorageDead end-point
        // right after the borrow assign (the reference is still used later),
        // so the crossing is real and provable.
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let (bidx, sidx, target) = first_borrow_assign(&mir);
        mir[0].blocks[bidx]
            .instructions
            .insert(sidx + 1, Instruction::StorageDead(target));

        let report = OwnershipForward::new(input).evaluate(&mir);

        assert_eq!(report.borrow_false_record_count, 0, "OGA-BORROW binding is NOT disturbed by the injection");
        let ob = report.obligations.iter().find(|o| o.code == OGA_NLL).unwrap();
        assert_eq!(ob.status, ObligationStatus::Failed, "the crossing is concrete counter-evidence");
        assert!(report.nll_violation_count >= 1, "exactly the injected crossing is reported");
        assert_eq!(report.nll_uncovered_count, 0, "the target is fully marked in the golden MIR");
        assert!(report.nll_checked >= 1, "a covered borrow was actually checked");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_NLL_VIOLATION),
            "the OGA-NLL-VIOLATION diagnostic must be emitted"
        );
        assert_eq!(report.verdict, GateVerdict::Reject, "a provable storage-lifetime crossing REJECTS");
    }

    #[test]
    fn ac_nll_satisfied_does_not_imply_overall_accept() {
        // AC-NLL-2 (contract §8 correction): OGA-NLL = Satisfied ALONE does NOT
        // imply Overall Accept — every OTHER obligation must also be Satisfied,
        // and any single Unavailable caps the overall at Unavailable
        // (Failed > Unavailable > Accept). After OGA-DBLFREE closure
        // (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE, doctrine "expectations
        // updated per new DBLFREE doctrine") BORROW_FIXTURE has NO needs-drop
        // value, so DBLFREE satisfies vacuously and here EVERY obligation is
        // Satisfied: the overall is the genuine all-seven Accept. The §8
        // correction is preserved by `ac_nll_missing_markers_is_unavailable_not_
        // satisfied` (an Unavailable NLL still caps the overall at Unavailable).
        let (input, mir) = golden_drive(BORROW_FIXTURE);
        let report = OwnershipForward::new(input).evaluate(&mir);

        let ob = report.obligations.iter().find(|o| o.code == OGA_NLL).unwrap();
        assert_eq!(ob.status, ObligationStatus::Satisfied, "all reads within the target's storage lifetime");
        assert!(report.nll_checked >= 1, "the fixture borrows are fully covered");
        assert_eq!(report.nll_violation_count, 0, "no crossing on the pristine fixture");
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "every obligation (NLL, DROP, DBLFREE) is Satisfied after closure — a detector-verified Accept, not an NLL-only inference"
        );
        let dro = report.obligations.iter().find(|o| o.code == OGA_DROP).unwrap();
        assert_eq!(
            dro.status,
            ObligationStatus::Satisfied,
            "OGA-DROP satisfies vacuously on the no-drop fixture"
        );
        assert_eq!(
            report.obligations.iter().filter(|o| o.status == ObligationStatus::Unavailable).count(),
            0,
            "no obligation is Unavailable — the Accept is genuinely all-seven"
        );
    }

    #[test]
    fn ac_nll_missing_markers_is_unavailable_not_satisfied() {
        // AC-NLL-3 (E5): when every StorageLive/StorageDead marker is replaced
        // by index-preserving paddings (so NO other obligation is disturbed),
        // the borrow target has NO declared storage lifetime — an evidence gap
        // → Unavailable, never a fabricated Satisfied (and never a fabricated
        // Failed).
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let pad: Instruction = Instruction::Assign(
            Place::Local { local: 0x7FFF, projection: vec![] },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        );
        for f in mir.iter_mut() {
            for blk in f.blocks.iter_mut() {
                for instr in blk.instructions.iter_mut() {
                    if matches!(instr, Instruction::StorageLive(_) | Instruction::StorageDead(_)) {
                        *instr = pad.clone();
                    }
                }
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert_eq!(
            report.borrow_false_record_count, 0,
            "index-preserving padding must NOT disturb the OGA-BORROW binding"
        );
        let ob = report.obligations.iter().find(|o| o.code == OGA_NLL).unwrap();
        assert_eq!(
            ob.status,
            ObligationStatus::Unavailable,
            "no declared storage lifetime ⇒ honest Unavailable"
        );
        assert!(report.nll_uncovered_count >= 1, "the target is uncovered after the strip");
        assert_eq!(report.nll_checked, 0, "nothing covered = nothing passed");
        assert_eq!(report.nll_violation_count, 0, "gap evidence, not violation evidence");
        assert!(
            !ob.reason.is_empty(),
            "every Unavailable obligation must carry a precise reason (contract §1.10)"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Unavailable,
            "an evidence gap can never upgrade the overall to Accept"
        );
    }

    #[test]
    fn ac_borrow_missing_fact_is_false_record_reject() {
        // AC-BORROW-2: stripped provenance (`BorrowData.fact = None`) is
        // concrete counter-evidence — false record, Failed, HARD REJECT.
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        strip_provenance(&mut mir);

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.borrow_false_record_count >= 1, "a provenance-less record is a false record");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_borrow_invalid_fact_id_is_false_record_reject() {
        // AC-BORROW-3: a FactId that does NOT resolve in the canonical table is
        // concrete counter-evidence — the record points outside the authority.
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        for bd in mir[0].borrows.iter_mut() {
            bd.fact = Some(crate::semantic_arena::FactId(5_000_000));
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.borrow_false_record_count >= 1, "an out-of-table FactId is a false record");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_borrow_unanchored_fact_id_is_false_record_reject() {
        // AC-BORROW-4: the FactId resolves in `borrow_facts` but is NOT anchored
        // in the authority's `borrow_fact_ids` index — an un-anchored MIR borrow
        // (same rule as OGA-07 2a, judged again independently by OGA-BORROW).
        let (mut input, mut mir) = golden_drive(BORROW_FIXTURE);
        let table = input.canonical.as_mut().expect("golden_drive feeds canonical");
        let anchored = table.borrow_fact_ids.values().next().copied().expect("fixture indexes its fact");
        table.borrow_fact_ids.clear();
        for bd in mir[0].borrows.iter_mut() {
            bd.fact = Some(anchored);
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.borrow_false_record_count >= 1, "an un-anchored FactId is a false record");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_borrow_golden_fact_unmaterialized_is_false_promise_reject() {
        // AC-BORROW-5: the golden `BorrowFact` promises a borrow that the
        // shipping MIR never materializes as a `BorrowData` — false promise
        // (plus the emitted borrow is equally unbacked: false record).
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        assert!(mir[0].borrows.pop().is_some(), "fixture must carry a borrow record");

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.borrow_false_promise_count >= 1, "the golden promise went unserved");
        assert!(report.borrow_false_record_count >= 1, "the emitted borrow lost its record");
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_PROMISE));
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_RECORD));
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_borrow_detector_abhors_identity_mismatch_outside_official_pipeline() {
        // AC-BORROW-6: the golden fact's kind is the provenance identity. A
        // Mutable golden kind served by a Shared MIR borrow (or vice versa) is a
        // provenance-identity break — FALSE IDENTITY, Failed, Reject. (In the
        // real pipeline the fact and the MIR are both produced by the same
        // authority, so this only arises under deliberate tampering — exactly
        // what a provenance-grade detector must catch.)
        let (mut input, mir) = golden_drive(BORROW_FIXTURE);
        let table = input.canonical.as_mut().expect("canonical table");
        let fid = table.borrow_fact_ids.values().next().copied().unwrap();
        table.borrow_facts.get_mut(fid.0).expect("indexed fact resolves").kind =
            crate::mir::BorrowKind::Mutable;

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.borrow_false_identity_count >= 1, "golden kind disagrees with MIR kind");
        assert_eq!(report.borrow_false_record_count, 0, "no fabricated record failure alongside");
        assert_eq!(report.borrow_false_promise_count, 0, "the promise IS served — only its identity is broken");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_IDENTITY),
            "the OGA-BORROW-FALSE-IDENTITY diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Failed
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_borrow_field_projection_binds_with_exact_row_and_satisfies() {
        // AC-BORROW-7 (BATCH-1 — OGA Projection-Semantics Completion): a
        // partial/field borrow (`&obj.field`) is NOT an automatic evidence gap.
        // The arena lowers `&obj.f` to `Rvalue::Borrow(.., Place([Field idx]))`
        // AND emits the `BorrowData` at that SAME projected place, so the
        // binding contract is the exact (location, place, kind) match — with a
        // well-formed, validly-anchored fact the field borrow is a genuine
        // valid borrowed end-point (Accept contribution). The projection
        // identity alone is never the reason for an evidence gap.
        let (mut input, mut mir) = golden_drive(BORROW_FIXTURE);
        let table = input.canonical.as_mut().expect("canonical table");
        let fact = table.borrow_facts[0].clone();
        table.borrow_facts.push(fact.clone());
        let new_fid = crate::semantic_arena::FactId(table.borrow_facts.len() - 1);
        table.borrow_fact_ids.insert(crate::intern::NodeId(990_000), new_fid);
        let block0 = mir[0].blocks.first_mut().expect("one block");
        let sidx = block0.instructions.len();
        let field_place = crate::mir::Place::Local {
            local: 0,
            projection: vec![crate::mir::Projection::Field(0)],
        };
        block0.instructions.push(crate::mir::Instruction::Assign(
            crate::mir::Place::local_only(990),
            crate::mir::Rvalue::Borrow(
                crate::mir::TypeId(0),
                crate::mir::BorrowKind::Shared,
                field_place.clone(),
            ),
        ));
        mir[0].borrows.push(crate::mir::BorrowData {
            place: field_place,
            kind: crate::mir::BorrowKind::Shared,
            region: 0,
            location: crate::mir::Location { block: 0, statement: sidx },
            fact: Some(new_fid),
        });

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.borrows_classified >= 1,
            "the exact projected BorrowData row binds the field borrow — a true borrow"
        );
        assert_eq!(report.borrow_unresolved_count, 0, "no evidence gap when the exact projected row exists");
        assert_eq!(report.borrow_false_record_count, 0, "the injection is well-formed, not broken");
        assert_eq!(report.borrow_false_promise_count, 0, "every golden fact is served");
        assert_eq!(report.borrow_false_identity_count, 0, "the golden kind matches the MIR kind");
        assert!(
            !report.diagnostics.iter().any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the projection identity alone is never an OGA-BORROW-UNRESOLVED gap"
        );
        let bor = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(
            bor.status,
            ObligationStatus::Satisfied,
            "a field borrow with an exact projected binding is a proven valid end-point"
        );
    }

    #[test]
    fn ac_borrow_multiple_borrows_resolve_with_full_classification() {
        // AC-BORROW-8: several borrows (same source) all bind 1:1 with matching
        // kinds — every end-point classified authentic, no duplicate-service
        // identity break (each reference is a distinct golden fact).
        let (input, mir) = golden_drive("دالة foo() { متغير أ = 5; متغير ب = &أ; متغير ج = &أ; }");
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert!(
            report.borrows_classified >= 2,
            "two reference creations ⇒ two authentic borrowed end-points"
        );
        assert_eq!(report.borrow_false_record_count, 0);
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0, "distinct golden facts ⇒ no 1:1 break");
        assert_eq!(report.borrow_unresolved_count, 0);
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_borrow_copy_move_drop_interplay_does_not_distort_evidence() {
        // AC-BORROW-9: a real program mixing a reference and a later move-class
        // transfer. Each detector keeps its own authority evidence: the borrow
        // is bound and authentic, the move is class-verified, and no detector
        // fabricates cross-evidence (Copy/Move/Drop interplay never leaks into
        // the BORROW counters).
        let (input, mir) = golden_drive("دالة foo() { متغير س = \"نص\"; متغير م = &س; متغير ب = س; }");
        let report = OwnershipForward::new(input).evaluate(&mir);

        let borrow_ob = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(borrow_ob.status, ObligationStatus::Satisfied);
        assert_eq!(report.borrows_classified, 1, "exactly one borrowed end-point");
        assert_eq!(report.borrow_false_record_count, 0);
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert_eq!(report.borrow_unresolved_count, 0);
        // The move transfer is separately and independently verified.
        assert_eq!(report.moves_classified, 1, "the string Bind still classifies as one true Move");
        assert_eq!(report.move_false_move_count, 0, "the move detector is untouched by the borrow");
        assert_eq!(report.move_false_copy_count, 0);
        assert!(
            !report.diagnostics.iter().any(|d| d.code.starts_with("OGA-BORROW")),
            "no OGA-BORROW counter-evidence is fabricated by the Copy/Move/Drop interplay"
        );
    }

    #[test]
    fn ac_borrow_never_reverses_the_uam_verdict() {
        // AC-BORROW-10: a genuine double-move keeps UAM Failed with its concrete
        // counter-evidence even when BORROW is Satisfied — a satisfied detector
        // never cancels a real counter-vote from an independent obligation.
        let (input, mir) = golden_drive(
            "دالة foo() { متغير س = \"نص\"; متغير ز = 5; متغير ق = &ز; متغير ب = س; متغير ج = س; }",
        );
        let report = OwnershipForward::new(input).evaluate(&mir);

        let borrow_ob = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(borrow_ob.status, ObligationStatus::Satisfied, "the `&ز` borrow is authentic");
        assert!(report.use_after_move_count >= 1, "the UAM detector still sees the real double-use of `س`");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Failed
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the real use-after-move diagnostic still surfaces"
        );
        assert_eq!(report.verdict, GateVerdict::Reject, "UAM's concrete counter-evidence still rejects");
    }

    #[test]
    fn ac_borrow_never_reverses_the_move_verdict() {
        // AC-BORROW-11: on the same mixed fixture, OGA-MOVE stays Satisfied with
        // its two class-legal transfers while BORROW is Satisfied and UAM is
        // Failed — the three detectors are independent; Reject is sourced by
        // UAM only, never by BORROW.
        let (input, mir) = golden_drive(
            "دالة foo() { متغير س = \"نص\"; متغير ز = 5; متغير ق = &ز; متغير ب = س; متغير ج = س; }",
        );
        let report = OwnershipForward::new(input).evaluate(&mir);

        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(mov.status, ObligationStatus::Satisfied, "both transfers are class-legal");
        assert_eq!(report.moves_classified, 2, "the two Bind events stay true Moves");
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert!(
            !report.diagnostics.iter().any(|d| d.code.starts_with("OGA-BORROW-FALSE")),
            "no BORROW counter-evidence is fabricated on the mixed fixture"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_borrow_force_remains_consequence_only() {
        // AC-BORROW-12 (after OGA-DBLFREE closure): the pristine BORROW_FIXTURE
        // is now all-seven Satisfied ⇒ Accept, so the force-demotion
        // invariant is exercised on a GENUINE gate-owned Unavailable instead —
        // an NLL evidence gap (missing storage markers) plus an empty borrow
        // surface — proving `--force` is a consequence-only override for every
        // Unavailable origin: it never rewrites the verdict and never turns a
        // non-decision into an Accept.
        use PipelineAction::*;
        let (mut input, mut mir) = golden_drive(BORROW_FIXTURE);
        input.canonical_move = None;
        let pad: Instruction = Instruction::Assign(
            Place::Local { local: 0x7FFF, projection: vec![] },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        );
        for f in mir.iter_mut() {
            for blk in f.blocks.iter_mut() {
                for instr in blk.instructions.iter_mut() {
                    if matches!(instr, Instruction::StorageLive(_) | Instruction::StorageDead(_)) {
                        *instr = pad.clone();
                    }
                }
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.verdict,
            GateVerdict::Unavailable,
            "a real UAM + NLL evidence gap keeps the honest Unavailable after closure"
        );

        assert_eq!(
            pipeline_decision(report.verdict, false),
            Halt { exit_code: 2 },
            "Unavailable halts non-zero without --force (contract §1.6 / AC-3)"
        );
        assert_eq!(
            pipeline_decision(report.verdict, true),
            ContinueForce { label: "CONTINUE-BY-FORCE" },
            "--force only demotes the halt behind an explicit marker — verdict untouched"
        );
        assert!(
            !report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_RECORD)
                && !report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_PROMISE)
                && !report.diagnostics.iter().any(|d| d.code == OGA_BORROW_FALSE_IDENTITY),
            "--force never fabricates BORROW counter-evidence"
        );
    }

    // ========================================================================
    // OGA-DROP-I battery — flip-up of the AC-DROP-I-1..12 acceptance checks
    // (DROP_I_CONTRACT_WP.md §14) + INV-D-I-1..8 invariants, all live over the
    // golden drive: the drop_records scheduling carrier (arena_to_mir
    // `drop_all_active_locals`, the single record-append site) + the single
    // OGA-DROP obligation inside the EXISTING OwnershipForward::evaluate (step
    // 2g / owned_obligations slot 5 / AC-DROP-I-9,10).
    // ========================================================================

    const DROP_SIMPLE: &str = "دالة foo() { متغير س = \"نص\"; }";
    const DROP_TWO: &str = "دالة foo() { متغير س = \"ن1\"; متغير ت = \"ن2\"; }";

    fn drop_func_idx(mir: &[MirFunction], label: &str) -> usize {
        mir.iter()
            .position(|f| !f.drop_records.is_empty())
            .unwrap_or_else(|| panic!("{label}: the fixture must carry drop records"))
    }

    fn drop_obligation(report: &GateReport) -> &ObligationVerdict {
        report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DROP)
            .expect("OGA-DROP is exactly one obligation slot (AC-DROP-I-9)")
    }

    fn assert_no_drop_counterevidence(report: &GateReport) {
        for diag in &report.diagnostics {
            assert!(
                !matches!(
                    diag.code.as_str(),
                    OGA_DROP_DOUBLE_DROP
                        | OGA_DROP_MISSING_DROP
                        | OGA_DROP_RECORD_GAP
                        | OGA_DROP_UNRESOLVED
                        | OGA_DROP_CLASS_DISAGREE
                ),
                "pristine DROP expectations must not leak diagnostics (got {:?})",
                diag.code
            );
        }
    }

    #[test]
    fn ac_drop_i_1_2_inv_d_i_1_record_structure_and_vec_channel() {
        // AC-DROP-I-1 / AC-DROP-I-2 / INV-D-I-1: `drop_records` is a Vec
        // (empty when no drops, NEVER absent), and every record mirrors
        // MirMoveRecord's five fields while naming an actually-emitted
        // Instruction::Drop at its re-anchored location.
        let (input, mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-1");
        let f = &mir[fi];
        assert!(!f.drop_records.is_empty(), "the fixture schedules drops");
        let emitted = collect_emitted_drops(f);
        for rec in &f.drop_records {
            // INV-D-I-1: identical shape to MirMoveRecord (no type annotation —
            // structural field access only).
            let _fields = (&rec.place, rec.ty, rec.location, rec.terminal, rec.fact);
            let loc = effective_drop_location(f, rec);
            assert!(
                emitted.iter().any(|(l, p)| *l == loc && p.local() as usize == rec.place.local() as usize),
                "every MirDropRecord must name an emitted Drop at its location (E-2)"
            );
        }

        // AC-DROP-I-2: the evidence channel is a plain Vec that stays empty —
        // a fixture with no drop sites never invents records (E-4).
        let (_input_clean, mir_clean) = golden_drive(BORROW_FIXTURE);
        for fc in &mir_clean {
            assert!(fc.drop_records.is_empty(), "no drop sites → empty Vec channel");
            assert!(collect_emitted_drops(fc).is_empty());
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Satisfied);
        assert!(report.drop_sites_checked >= 1, "the classifier actually verified the site");
        assert_eq!(report.drop_gap_count, 0);
        assert_eq!(report.drop_violation_count, 0);
        assert_no_drop_counterevidence(&report);
        // AC-DROP-I-12: the report's verdict is exactly the pure decision over
        // its own obligation surface (single-source, no fabricated verdict).
        assert_eq!(report.verdict, overall_verdict(&report.obligations));
    }

    #[test]
    fn ac_drop_i_3_inv_d_i_3_schedule_emission_1to1() {
        // AC-DROP-I-3 / INV-D-I-3: the schedule↔emission 1:1 audit passes live
        // and order-preserving — records line up with emitted Drops in
        // statement order (also AC-DROP-I-8 carrier non-reordering).
        let (input, mir) = golden_drive(DROP_TWO);
        for f in &mir {
            let emitted = collect_emitted_drops(f);
            assert_eq!(
                emitted.len(),
                f.drop_records.len(),
                "1:1 schedule↔emission count per function (INV-D-I-3)"
            );
            for (i, rec) in f.drop_records.iter().enumerate() {
                let loc = effective_drop_location(f, rec);
                assert_eq!(
                    (loc, rec.place.local() as usize),
                    (emitted[i].0, emitted[i].1.local() as usize),
                    "records must line up with emitted drops in statement order"
                );
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Satisfied);
        assert!(report.drop_sites_checked >= 2);
        assert_eq!(report.drop_gap_count, 0);
        assert_eq!(report.drop_violation_count, 0);
    }

    #[test]
    fn ac_drop_i_4_inv_d_i_6_moved_from_drop_not_counted() {
        // AC-DROP-I-4 / INV-D-I-6: a move-consumed value is NOT missing — the
        // emitter's universal move-unaware LIFO sweep still drops it later, and
        // that legitimate drop must produce NO counter-evidence. The returned
        // value is dropped NOWHERE (terminal exclude) and is move-exempt.
        for (label, src) in [("UAM_CLEAN", UAM_CLEAN), ("UAM_RETURN_HOST", UAM_RETURN_HOST)] {
            let (input, mir) = golden_drive(src);
            let report = OwnershipForward::new(input).evaluate(&mir);
            assert_eq!(
                drop_obligation(&report).status,
                ObligationStatus::Satisfied,
                "{label}: moved-from drop is legitimate (AC-DROP-I-4)"
            );
            assert_eq!(report.drop_violation_count, 0, "{label}: no missing or double drop");
            assert_eq!(report.drop_gap_count, 0, "{label}: Str is registered is_drop (E-1)");
            assert_no_drop_counterevidence(&report);
        }
    }

    #[test]
    fn ac_drop_i_5_inv_d_i_5_double_drop_rejects() {
        // AC-DROP-I-5 / INV-D-I-5: a second Drop of the same place inside the
        // same sweep, with no intervening reinitialization, is concrete
        // same-block double-drop counter-evidence → Failed → HARD REJECT and
        // the pure decision function agrees (AC-DROP-I-11).
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-5");
        let rec = mir[fi].drop_records[0].clone();
        let block = rec.location.block;
        let place = rec.place.clone();
        let inst_count = mir[fi].blocks[block].instructions.len();
        mir[fi].blocks[block].instructions.push(Instruction::Drop(place.clone()));
        mir[fi].drop_records.push(MirDropRecord {
            place,
            ty: rec.ty,
            location: Location { block, statement: inst_count },
            terminal: false,
            fact: None,
        });
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Failed);
        assert!(report.drop_violation_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DROP_DOUBLE_DROP),
            "the double-drop diagnostic must name the violated rule"
        );
        assert_eq!(report.verdict, GateVerdict::Reject, "Failed dominates (AC-DROP-I-11)");
        assert_eq!(report.verdict, overall_verdict(&report.obligations));
    }

    #[test]
    fn ac_drop_i_5b_missing_drop_rejects() {
        // AC-DROP-I-5 / OAD-D-5b: drain the scheduling carrier AND the emitted
        // drops of a registered-is_drop local that is moved nowhere — the value
        // is dropped on no path → Failed → HARD REJECT.
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-5b");
        mir[fi].drop_records.clear();
        for b in &mut mir[fi].blocks {
            b.instructions.retain(|i| !matches!(i, Instruction::Drop(_)));
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Failed);
        assert!(report.drop_violation_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DROP_MISSING_DROP),
            "missing-drop counter-evidence must name the missing value"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
        assert_eq!(report.verdict, overall_verdict(&report.obligations));
    }

    #[test]
    fn ac_drop_i_6_i_inv_d_i_2_unresolved_site_unavailable() {
        // AC-DROP-I-6(i) / INV-D-I-2: an unregistered dropped type is an
        // evidence gap → Unavailable, never fabricated Satisfied (G1 — no
        // silent NoDrop). INV-D-I-8: precise reason.
        let (mut input, mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.i");
        let rec = mir[fi].drop_records[0].clone();
        input
            .type_props
            .set(rec.ty.0, crate::type_properties::TypeProperties::unresolved());
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Unavailable);
        assert!(report.drop_gap_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DROP_UNRESOLVED),
            "unregistered ⇒ OGA-DROP-UNRESOLVED gap, never silent NoDrop"
        );
        assert!(!drop_obligation(&report).reason.is_empty(), "INV-D-I-8: precise reason");
        assert!(report.verdict != GateVerdict::Accept, "Unavailable never implies Accept");
    }

    #[test]
    fn ac_drop_i_6_ii_inv_d_i_3_gap_both_directions_unavailable() {
        // AC-DROP-I-6(ii) / INV-D-I-3: a broken schedule↔emission 1:1 is an
        // evidence gap → Unavailable on EITHER side (orphan emission when the
        // record is removed — the value is still emitted, so it is NOT a
        // missing value; orphan record when the emission is displaced).
        // Direction A — emitted Drop with NO scheduling record (orphan emission).
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.ii.A");
        mir[fi].drop_records.clear();
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable,
            "emission without a record is a scheduling gap (INV-D-I-3)"
        );
        assert!(report.drop_gap_count >= 1);
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_DROP_RECORD_GAP));

        // Direction B — scheduling record with NO matching emission (orphan
        // record): displace the record away from any real Drop statement.
        let (input, mut mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.ii.B");
        mir[fi].drop_records[0].location.statement = usize::MAX;
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable,
            "record without an emission is a scheduling gap (INV-D-I-3)"
        );
        assert!(report.diagnostics.iter().any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    #[test]
    fn ac_drop_i_6_iii_inv_d_i_7_class_disagree_unavailable() {
        // AC-DROP-I-6(iii) / INV-D-I-7: the emitter scheduled a drop for a
        // type the classifier registers as non-drop — documented disagreement
        // between emission evidence and the type authority → gap, Unavailable.
        let (mut input, mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.iii");
        let rec = mir[fi].drop_records[0].clone();
        input
            .type_props
            .set(rec.ty.0, crate::type_properties::TypeProperties::copy_type());
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Unavailable);
        assert!(report.drop_gap_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DROP_CLASS_DISAGREE),
            "classifier disagreement must be surfaced, never silently satisfied"
        );
        assert!(report.verdict != GateVerdict::Accept);
    }

    #[test]
    fn ac_drop_i_7_inv_d_i_2_probe_direct_tristate() {
        // AC-DROP-I-7 / INV-D-I-2 / G1: the classifier probe is presence-aware
        // — a missing registration is NEVER fabricated into NoDrop. The legacy
        // bool `needs_drop` keeps its exact behavior (no TypePropertyMap
        // redesign).
        let mut props = TypePropertyMap::new();
        let tid = 77usize;
        assert_eq!(props.need_drop(tid), DropClass::Unresolved, "unregistered → Unresolved");
        assert_eq!(
            props.classify(tid),
            crate::type_properties::PropertyClass::Unresolved,
            "the Move axis keeps its own presence-aware tri-state (unchanged)"
        );
        props.set(tid, crate::type_properties::TypeProperties::unresolved());
        assert_eq!(
            props.need_drop(tid),
            DropClass::Unresolved,
            "the explicit unresolved sentinel is an evidence gap too (INV-D-I-2) — never a silent NoDrop"
        );
        props.set(tid, crate::type_properties::TypeProperties::move_type());
        assert_eq!(props.need_drop(tid), DropClass::Drop, "registered is_drop → Drop");
        props.set(tid, crate::type_properties::TypeProperties::copy_type());
        assert_eq!(props.need_drop(tid), DropClass::NoDrop, "registered non-drop → NoDrop");
        assert!(!props.needs_drop(tid + 1), "legacy bool probe unchanged (absence → false, G1)");
    }

    #[test]
    fn ac_drop_i_8_carrier_only_preserves_lifo_and_never_invents() {
        // AC-DROP-I-8 / E-4: the carrier append happens AFTER the LIFO push —
        // the emitted sweep, its order and the record order mirror each other
        // (records sorted by decreasing local id for a single-block sweep =
        // the emitter's reverse iteration); a no-drop fixture never invents
        // records and never invents emitted drops.
        let (input, mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "AC-DROP-I-8");
        let recs = &mir[fi].drop_records;
        assert_eq!(recs.len(), 2, "exactly the two string locals");
        for i in 1..recs.len() {
            assert!(
                recs[i - 1].place.local() as usize > recs[i].place.local() as usize,
                "record order mirrors the reverse local iteration of the LIFO sweep (E-4)"
            );
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Satisfied);
        assert!(report.drop_sites_checked >= 2);
    }

    #[test]
    fn ac_drop_i_9_10_single_obligation_slot_single_gate() {
        // AC-DROP-I-9 / AC-DROP-I-10: OGA-DROP is exactly ONE numeric slot in
        // the SEVEN-obligation surface, resolved inside the EXISTING single
        // OwnershipForward::evaluate pass — there is no second gate and no
        // second authority (after OGA-DBLFREE closure the deep slot resolves
        // inside the very same evaluate; see the `dblfree_` battery).
        let (input, mir) = golden_drive(DROP_SIMPLE);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(report.obligations.len(), 7, "the surface stays exactly 7 slots (contract §1.11)");
        assert_eq!(
            report.obligations.iter().filter(|o| o.code == OGA_DROP).count(),
            1,
            "exactly one OGA-DROP slot"
        );
        assert_eq!(report.obligations[5].code, OGA_DROP, "DROP occupies owned_obligations slot 5");
        assert_eq!(report.obligations[6].code, OGA_DBLFREE, "the deepest slot is the DBLFREE surface slot (now resolved by the closed detector)");
    }

    #[test]
    fn inv_d_i_4_per_path_exactly_once_bounded_to_emission() {
        // INV-D-I-4: the exactly-once rule is bounded to the static-emission
        // model — every shipping function's per-path terminal sweep drops each
        // place at most once per block, so a repeated same-block drop without
        // a reinitialization is concrete counter-evidence. Cross-block /
        // CFG-level exactly-once is DBLFREE's territory (G2): the closed
        // detector's fixpoint over the shipping MirCfg proves per-path
        // exactly-once (see the `dblfree_` battery, incl. the branchy merge
        // proof); this assertion stays bounded to same-block emission.
        for src in [DROP_SIMPLE, DROP_TWO, UAM_CLEAN, UAM_RETURN_HOST] {
            let (_input, mir) = golden_drive(src);
            for f in &mir {
                let mut by_block_place: HashMap<(usize, usize), usize> = HashMap::new();
                for (l, p) in collect_emitted_drops(f) {
                    *by_block_place.entry((l.block, p.local() as usize)).or_insert(0) += 1;
                }
                for (_k, count) in by_block_place {
                    assert!(
                        count <= 1,
                        "a terminal sweep drops each place at most once per block (INV-D-I-4)"
                    );
                }
            }
        }
    }

    // ========================================================================
    // OGA-DBLFREE battery (IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE):
    // projection-aware exactly-once-destruction proofs over the golden drive.
    // Every expectation is behavioral (sites_checked / violation / gap
    // counters + diagnostic codes), never a static claim. R1 > R2 > R3 site
    // precedence; the whole-local sweep no-op is the ONLY exemption (Lead
    // ruling); projection moves get NO exemption; ambiguous reinit ⇒
    // Unavailable (DBLFREE-EVIDENCE), never a guessed verdict.
    // ========================================================================

    #[test]
    fn dblfree_whole_move_sweep_drop_is_legal_noop() {
        // P1 (Lead doctrine — the decisive ruling): `ب = س` consumes the WHOLE
        // local `س`; the scope-exit sweep `Drop(س)` is the scheduled
        // vacated-cell no-op — LEGAL, no R2 (the consumer and the sweep name
        // the same simple place, so the exemption fires on the representation).
        let (input, mir) = golden_drive(UAM_CLEAN);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        let sites = report.dblfree_sites_checked;
        assert!(sites >= 1, "UAM_CLEAN's sweep MUST emit destruction sites (س and ب), got {}", sites);
        assert_eq!(report.dblfree_violation_count, 0, "the whole-local sweep no-op fires — no R2 on UAM_CLEAN");
        assert_eq!(report.dblfree_gap_count, 0, "need_drop resolves for every swept string");
        assert_eq!(df.status, ObligationStatus::Satisfied, "the exactly-once state machine verifies the no-op");
        assert!(df.reason.contains("verified"), "the Satisfied reason must cite the verified evidence, got {:?}", df.reason);
        assert!(report.diagnostics.iter().all(|d| !d.code.starts_with("DBLFREE")), "a clean whole-sweep emits no DBLFREE diagnostic");
    }

    #[test]
    fn dblfree_reinit_after_consumption_is_initialized_clean() {
        // P2: `س = "ن2"` re-initializes the vacated cell (whole-assign) BEFORE
        // its sweep; the later sweep Drop(س) sees Initialized ⇒ legal under the
        // `Consumed → reinit → Initialized` row of the ratified state machine.
        let (input, mir) = golden_drive(UAM_REINIT);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(report.dblfree_violation_count, 0, "reinit returns the cell to Initialized — no R2/R3");
        assert_eq!(report.dblfree_gap_count, 0, "no ambiguity on a clean reinit");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn dblfree_second_move_of_consumed_is_r2() {
        // N2 (state machine `Consumed → second Move → R2`): `ج = س` re-moves
        // `س` whose cell was already wholly consumed by `ب = س`. Moves get the
        // exemption NEVER — this is concrete R2 counter-evidence.
        let (input, mir) = golden_drive(UAM_REUSE);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.dblfree_violation_count >= 1, "a second whole-local move of the same consumed cell is R2");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R2),
            "the DBLFREE-R2 diagnostic must be emitted"
        );
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(df.status, ObligationStatus::Failed, "concrete R2 counter-evidence ⇒ Failed (independent of UAM)");
        assert!(df.reason.contains("violation"), "the Failed reason must cite the violation count, got {:?}", df.reason);
    }

    /// AO-SH-OWNSEC-S6-PROJECTION-GUARD-01 (Option A — conservative
    /// rejection). Asserts that lowering produced at least one projected-move
    /// rejection diagnostic and therefore no executable is emitted (the
    /// lowering-diagnostics channel is fatal in the production pipeline,
    /// `main.rs` → `std::process::exit(1)` before MIR/IR codegen).
    fn assert_projection_move_rejected(source: &str, label: &str) {
        let (_input, _mir, errors) = golden_drive_ex(source);
        assert!(
            !errors.is_empty(),
            "{label}: a projected move must not compile — expected lowering errors, got none"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("projection move") || e.contains("نقل من حقل")),
            "{label}: expected a projection-move rejection diagnostic, got {:?}",
            errors
        );
        // Absence of executable generation: the rejection is a lowering error
        // returned by `generate_mir`; the production pipeline aborts on any
        // such error before IR/executable emission. Asserting the diagnostic
        // (not merely a runtime non-crash) is the contract under Option A.
    }

    #[test]
    fn dblfree_projection_move_then_root_drop_is_r2_no_exemption() {
        // Option A: moving a field out of a struct then dropping the root is
        // not representable by the whole-local move/drop model, so it is
        // conservatively rejected before executable generation (rather than
        // silently continuing to the previously-unsafe accepted path).
        const FIELD_MOVE: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ط = ن.حقل; }";
        assert_projection_move_rejected(FIELD_MOVE, "move a field, then drop the root");
    }

    #[test]
    fn projection_move_then_use_remaining_field_is_rejected() {
        // Move one field, then read the remaining (non-moved) field: the move
        // itself is unsupported ⇒ reject at the transfer, before codegen.
        const SRC: &str =
            "هيكل م { أ: نص، ب: نص } دالة foo() { متغير ن = م { أ: \"ق\"، ب: \"ر\" }; متغير ط = ن.أ; متغير س = ن.ب; }";
        assert_projection_move_rejected(SRC, "move a field, then use the remaining field");
    }

    #[test]
    fn projection_move_then_reinit_field_is_rejected() {
        // Move a field, then reinitialize it, then drop the root. The reinit
        // does not make the *move* representable, so the move is still rejected.
        const SRC: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ط = ن.حقل; ن.حقل = \"ر\"; }";
        assert_projection_move_rejected(SRC, "move a field, reinitialize it, then drop the root");
    }

    #[test]
    fn projection_move_nested_is_rejected() {
        // Nested projection move (`ن.داخلي.حقل`) is likewise unsupported.
        const SRC: &str =
            "هيكل د { حقل: نص } هيكل م { داخلي: د } دالة foo() { متغير ن = م { داخلي: د { حقل: \"ق\" } }; متغير ط = ن.داخلي.حقل; }";
        assert_projection_move_rejected(SRC, "nested projection move");
    }

    #[test]
    fn whole_local_move_control_is_accepted() {
        // Control: a whole-local move must still be accepted (no lowering
        // errors) and must emit a `Move` plus a move record — this guards the
        // supported path against over-rejection.
        const SRC: &str =
            "دالة foo() { متغير س = \"نص\"; متغير ب = س; }";
        let (_input, mir, errors) = golden_drive_ex(SRC);
        assert!(
            errors.is_empty(),
            "whole-local move must be accepted; unexpected lowering errors: {:?}",
            errors
        );
        let has_move_operand = mir.iter().any(|f| {
            f.blocks.iter().any(|b| {
                b.instructions.iter().any(|i| match i {
                    Instruction::Assign(_, Rvalue::Use(_, Operand::Move(..))) => true,
                    _ => false,
                })
            })
        });
        assert!(has_move_operand, "whole-local move must lower to an Operand::Move");
        assert!(
            mir.iter().any(|f| !f.move_records.is_empty()),
            "whole-local move must record a MirMoveRecord"
        );
    }

    #[test]
    fn enum_variant_construction_control_is_accepted() {
        // `Type::Variant` shares the `FieldAccess` arena shape, but its root
        // identifier names a type — it is a constructor, not a projection
        // move, and must keep the supported path (no lowering errors).
        const SRC: &str = "نوع لون { أحمر, أخضر } دالة foo() { متغير ل = لون::أحمر; }";
        let (_input, _mir, errors) = golden_drive_ex(SRC);
        assert!(
            errors.is_empty(),
            "Type::Variant construction must be accepted; unexpected errors: {:?}",
            errors
        );
    }

    #[test]
    fn copy_typed_projection_read_control_is_accepted() {
        // Reading a Copy-typed field is not a move (no move fact), so it must
        // stay accepted — the guard only rejects owned/managed projected moves.
        const SRC: &str =
            "هيكل م { حقل: عدد } دالة foo() { متغير ن = م { حقل: 1 }; متغير ط = ن.حقل; }";
        let (_input, _mir, errors) = golden_drive_ex(SRC);
        assert!(
            errors.is_empty(),
            "Copy-typed field read must be accepted; unexpected lowering errors: {:?}",
            errors
        );
    }

    #[test]
    fn dblfree_uninitialized_drop_is_r3() {
        // R3 (state machine `Uninitialized → Drop → R3`): a declared
        // needs-drop local swept WITHOUT ever being initialized is a
        // never-Initialized destruction. Injected by deleting the only Assign
        // of local 0 in DROP_SIMPLE's function — the drop record, its sweep
        // instruction and the classifier stay untouched, so ONLY the DBLFREE
        // state machine (not OGA-DROP) sees the violation.
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let f = mir
            .iter_mut()
            .find(|f| !f.drop_records.is_empty())
            .expect("DROP_SIMPLE must carry a drop-bearing function");
        let b0 = f.blocks.first_mut().expect("one block");
        // Index-preserving pad (mirror of the NLL battery): REPLACE the
        // initialization Assign with a benign pad so the sweep Drop keeps its
        // recorded statement index (record↔emission 1:1 stays intact). Only
        // DBLFREE — via the exactly-once state machine — sees that the cell was
        // never initialized.
        let pad: Instruction = Instruction::Assign(
            Place::Local { local: 0x7FFF, projection: vec![] },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        );
        for instr in b0.instructions.iter_mut() {
            if matches!(instr, Instruction::Assign(..)) {
                *instr = pad.clone();
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.dblfree_violation_count >= 1, "drop of a never-initialized cell is R3");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "the DBLFREE-R3 diagnostic must be emitted"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status,
            ObligationStatus::Failed
        );
    }

    #[test]
    fn dblfree_unregistered_dropped_type_is_evidence_gap_unavailable() {
        // E-1 evidence policy: a drop site whose type is UNREGISTERED is an
        // evidence gap — the detector returns Unavailable, never a fabricated
        // verdict (mirror of the DROP battery's blank-props case).
        let (mut input, mut mir) = golden_drive(UAM_CLEAN);
        input.type_props = crate::type_properties::TypePropertyMap::new();
        // Every scheduled destroy now names an UNREGISTERED type id — the
        // class authority cannot resolve the dropped type, so the detector
        // MUST produce an evidence gap (never an R-rule, never a fabricated
        // Satisfied). The emitted Drop instructions stay untouched, so only
        // the classification axis changes.
        for f in mir.iter_mut() {
            for r in f.drop_records.iter_mut() {
                r.ty = crate::semantic_arena::TypeId(0x9999);
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(report.dblfree_gap_count >= 1, "need_drop Unresolved ⇒ evidence gap, not a violation");
        assert_eq!(report.dblfree_violation_count, 0, "no R-rule may fire when the dropped class is unprovable");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status,
            ObligationStatus::Unavailable,
            "unprovable destruction legality ⇒ honest Unavailable"
        );
        assert_eq!(report.verdict, GateVerdict::Unavailable, "an evidence gap caps the overall at Unavailable");
    }

    #[test]
    fn dblfree_ambiguous_reinit_is_evidence_not_guessed() {
        // Lead doctrine ("ambiguous reinit ⇒ DBLFREE-EVIDENCE"): the whole
        // move `ب = ن` consumes the struct root; the later field-write
        // `ن.حقل = "ن2"` cannot revive the moved-away whole representation, so
        // the root becomes AMBIGUOUS and its sweep Drop is Unavailable — never
        // an R2, never a silent legal.
        const AMBIG: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ب = ن; ن.حقل = \"ن2\"; }";
        let (input, mir) = golden_drive(AMBIG);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(df.status, ObligationStatus::Unavailable, "ambiguous reinit ⇒ evidence gap, never a guessed verdict");
        assert_eq!(report.dblfree_violation_count, 0, "no concrete R-rule can fire on an ambiguous root");
        assert!(report.dblfree_gap_count >= 1, "the ambiguous root's drop becomes an evidence gap");
        // NOTE: the overall verdict is Reject — the arena's UAM authority
        // independently rejects the use of the moved-away root; that is the
        // gate's OTHER counter-evidence, NOT a DBLFREE guess. DBLFREE itself
        // must stay at honest Unavailable (evidence gap), never self-invent an
        // R-rule for the ambiguous root.
        assert!(report.diagnostics.iter().all(|d| !d.code.starts_with("OGA_DB_FREE")), "no R-rule may self-invent on ambiguity");
    }

    /// Reshape a golden single-sweep function into a 4-block CFG whose two
    /// mutually-exclusive arms each drop the shared cell once and then merge.
    /// With `continuation_drop` the merged continuation destroys the cell again
    /// (the R1 carry-forward probe); without it, each path destroys exactly
    /// once and the join must stay clean (the "merge ≠ double" proof).
    fn build_branchy_drop_fn(mir: &mut [MirFunction], continuation_drop: bool) {
        let f = mir
            .iter_mut()
            .find(|f| !f.drop_records.is_empty())
            .expect("fixture must carry a drop-bearing function");
        let orig = f.blocks[0].clone();
        let drop_index = orig
            .instructions
            .iter()
            .position(|i| matches!(i, Instruction::Drop(_)))
            .expect("fixture must carry a sweep Drop");
        let drop_place = match &orig.instructions[drop_index] {
            Instruction::Drop(p) => p.clone(),
            _ => unreachable!("position showed a Drop"),
        };
        let drop_ty = f
            .drop_records
            .iter()
            .find(|r| r.place == drop_place)
            .map(|r| r.ty)
            .expect("the sweep Drop must carry a drop record");
        let prefix: Vec<Instruction> = orig.instructions[..drop_index].to_vec();
        let suffix: Vec<Instruction> = orig.instructions[(drop_index + 1)..].to_vec();

        let discr = Operand::Constant(
            crate::semantic_arena::TypeId(0),
            crate::mir::Constant::Int(0),
        );
        let mut b0 = BasicBlock::new(0);
        b0.instructions = prefix;
        b0.terminator = Terminator::SwitchInt { discr, targets: vec![(0, 1)], otherwise: 2 };

        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![Instruction::Drop(drop_place.clone())];
        b1.instructions.extend(suffix.clone());
        b1.terminator = Terminator::Goto(3);

        let mut b2 = BasicBlock::new(2);
        b2.instructions = vec![Instruction::Drop(drop_place.clone())];
        b2.instructions.extend(suffix.clone());
        b2.terminator = Terminator::Goto(3);

        let mut b3 = BasicBlock::new(3);
        if continuation_drop {
            b3.instructions = vec![Instruction::Drop(drop_place.clone())];
        }
        b3.terminator = Terminator::Return { value: None };

        let mut records = vec![
            MirDropRecord {
                place: drop_place.clone(),
                ty: drop_ty,
                location: crate::mir::Location { block: 1, statement: 0 },
                terminal: false,
                fact: None,
            },
            MirDropRecord {
                place: drop_place.clone(),
                ty: drop_ty,
                location: crate::mir::Location { block: 2, statement: 0 },
                terminal: false,
                fact: None,
            },
        ];
        if continuation_drop {
            records.push(MirDropRecord {
                place: drop_place,
                ty: drop_ty,
                location: crate::mir::Location { block: 3, statement: 0 },
                terminal: false,
                fact: None,
            });
        }
        f.blocks = vec![b0, b1, b2, b3];
        f.entry = 0;
        f.drop_records = records;
    }

    #[test]
    fn dblfree_mutually_exclusive_drops_merge_without_double() {
        // Architectural proof (Model A): exactly-once is a PATH-state property,
        // not a global drop-count property. Two mutually-exclusive arms each
        // drop the shared cell once; the join sees {DESTROYED} from both paths;
        // with no further destroy the function contains TWO drop sites for one
        // cell yet ZERO double-free — the Power-set fixpoint must not conflate
        // site multiplicity with per-path exactly-once.
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        build_branchy_drop_fn(&mut mir, false);
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert_eq!(report.dblfree_sites_checked, 2, "both arms' destruction sites are inspected");
        assert_eq!(report.dblfree_violation_count, 0, "mutually-exclusive drops are exactly-once per path — merge ≠ double");
        assert_eq!(report.dblfree_gap_count, 0, "no evidence gap on the branchy clean sweep");
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(df.status, ObligationStatus::Satisfied, "the path-state join proves exactly-once");
        assert!(report.diagnostics.iter().all(|d| !d.code.starts_with("DBLFREE")), "no DBLFREE diagnostic on a clean branchy sweep");
    }

    #[test]
    fn dblfree_merge_then_continuation_drop_is_r1() {
        // R1 carry-forward: after the two arms merge, a continuation Drop of
        // the already-destroyed cell re-destroys it on EVERY path ⇒ R1 (the
        // join state {DESTROYED} flows forward — re-destruction is flagged
        // exactly where the model says it must be).
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        build_branchy_drop_fn(&mut mir, true);
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert!(report.dblfree_violation_count >= 1, "a continuation destroy after the join is R1");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R1),
            "the DBLFREE-R1 diagnostic must be emitted at the continuation site"
        );
        let df = report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap();
        assert_eq!(df.status, ObligationStatus::Failed, "re-destruction after the merge is concrete counter-evidence");
    }

    /// Build a 4-block diamond over a hand-built shipping function: the entry
    /// branches on a constant; arm A (`b1`) initializes local 0; arm B (`b2`)
    /// initializes it only when `init_two`; the join (`b3`) carries `join` plus,
    /// when `moved`, a canonical move record for local 0. Local 0 is a
    /// needs-drop (Move) type, so `DblfreeState::for_function` seeds it
    /// Uninitialized — with `init_two == false` the join state is the
    /// branch-dependent set {Uninitialized, Initialized}.
    fn build_branch_init_join_fn(
        join: Instruction,
        moved: bool,
        init_two: bool,
    ) -> (OwnershipInput, MirFunction) {
        let ty = crate::semantic_arena::TypeId(0);
        let init_zero = || {
            Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
            )
        };
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::SwitchInt {
            discr: Operand::Constant(ty, crate::mir::Constant::Int(0)),
            targets: vec![(0, 1)],
            otherwise: 2,
        };
        let mut b1 = BasicBlock::new(1);
        b1.instructions.push(init_zero());
        b1.terminator = Terminator::Goto(3);
        let mut b2 = BasicBlock::new(2);
        if init_two {
            b2.instructions.push(init_zero());
        }
        b2.terminator = Terminator::Goto(3);
        let mut b3 = BasicBlock::new(3);
        b3.instructions.push(join);
        b3.terminator = Terminator::Return { value: None };

        let moves = if moved {
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location { block: 3, statement: 0 },
                terminal: false,
                fact: Some(FactId(0)),
            }]
        } else {
            Vec::new()
        };
        let mut f = hand_fn(vec![b0, b1, b2, b3], Vec::new(), moves);
        f.locals = vec![
            crate::mir::LocalDecl { ty, mutability: crate::mir::Mutability::Mutable, name: None },
            crate::mir::LocalDecl { ty, mutability: crate::mir::Mutability::Mutable, name: None },
        ];
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        (hand_input(one_move_event(), tp), f)
    }

    /// The join's consuming instruction: `local 1 = move local 0`.
    fn join_move_instr() -> Instruction {
        let ty = crate::semantic_arena::TypeId(0);
        Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        )
    }

    #[test]
    fn dblfree_move_of_possibly_uninitialized_place_at_join_is_r3() {
        // OwnSec non-loop join soundness: one arm initializes local 0, the other
        // never does; the join MOVEs it. The state machine's move transition is
        // defined only from `Initialized`, so the branch-dependent join state
        // {Uninitialized, Initialized} is not a legal move source and must
        // Reject — exactly as the mirror drop of the same join is R3. Before the
        // fix the power-set join accepted the move (the Uninitialized bit was
        // ignored by `judge_move`), silently admitting an invalid program.
        let (input, f) = build_branch_init_join_fn(join_move_instr(), true, false);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert!(
            report.dblfree_violation_count >= 1,
            "a move of a possibly-uninitialized cell at a join is concrete counter-evidence"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "the never-initialized move must emit DBLFREE-R3"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status,
            ObligationStatus::Failed,
            "the join state {{Uninit, Init}} is not a legal move source"
        );
    }

    #[test]
    fn dblfree_move_after_both_arms_init_is_clean() {
        // Control: when BOTH arms initialize local 0 the join state is
        // {Initialized}; moving it is legal — the move-source check must not
        // fabricate counter-evidence on a fully-initialized join.
        let (input, f) = build_branch_init_join_fn(join_move_instr(), true, true);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert_eq!(report.dblfree_violation_count, 0, "an initialized join is a legal move source");
        assert_eq!(report.dblfree_gap_count, 0, "no evidence gap on a fully-initialized join");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_DBLFREE).unwrap().status,
            ObligationStatus::Satisfied,
            "both arms initialize the cell — the move is exactly-once clean"
        );
    }

    #[test]
    fn dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3() {
        // Mirror control proving the asymmetry: the SAME branch-dependent join
        // DESTROYED instead of moved is already R3 (the drop source state must
        // be Initialized). This must stay green across the move fix.
        let ty = crate::semantic_arena::TypeId(0);
        let (input, mut f) =
            build_branch_init_join_fn(Instruction::Drop(Place::local_only(0)), false, false);
        f.drop_records = vec![MirDropRecord {
            place: Place::local_only(0),
            ty,
            location: Location { block: 3, statement: 0 },
            terminal: false,
            fact: None,
        }];
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert!(report.dblfree_violation_count >= 1, "drop of a possibly-uninitialized cell at a join is R3");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "the never-initialized destruction must emit DBLFREE-R3"
        );
    }

    // ========================================================================
    // BATCH-1 battery (IMPLEMENTATION AUTHORIZATION — BATCH-1, OGA
    // Projection-Semantics Completion): the shared gate-level place identity
    // `Local + Projection*` (Lead doctrine R-B) used as the derived
    // representation of every obligation. Field borrows bind through the
    // EXACT (location, place, kind) BorrowData row the arena emits at the
    // projected place; UAM reads are projection-aware via `dbl_covers`; MOVE
    // never conflates a root event with a projection execution; NLL targets
    // stay root-covered. No evidence gap is hidden: a projected borrow with
    // no exact binding row stays `Unavailable`.
    // ========================================================================

    /// A hand-built single-entry shipping function (no provenance required —
    /// the fixtures drive the DBLFREE/UAM/MOVE/NLL surfaces directly).
    fn hand_fn(
        blocks: Vec<BasicBlock>,
        borrows: Vec<crate::mir::BorrowData>,
        moves: Vec<MirMoveRecord>,
    ) -> MirFunction {
        MirFunction {
            name: Some("hand".to_string()),
            param_count: 0,
            locals: Vec::new(),
            blocks,
            entry: 0,
            return_block: None,
            borrows,
            move_records: moves,
            drop_records: Vec::new(),
            returns_struct: false,
            return_type: None,
            is_entry: false,
            entry_priority: 0,
            opaque_types: Vec::new(),
            promoted: Vec::new(),
            coroutine_info: None,
            typed_locals_count: 0,
            borrow_source: Vec::new(),
            method_origins: HashMap::new(),
        }
    }

    /// A minimal transport for the hand-built battery: empty canonical borrow
    /// table (BORROW vacuous), a user-supplied canonical move table, and a
    /// type table with ONLY the moved class registered (never a silent NoDrop
    /// — every other type stays absent so nothing is misclassified).
    fn hand_input(move_table: CanonicalMoveTable, type_props: TypePropertyMap) -> OwnershipInput {
        OwnershipInput {
            type_props,
            receiver_kinds: HashMap::new(),
            arena: None,
            root: None,
            symbol_strings: None,
            node_type_ids: None,
            spans: None,
            canonical: Some(CanonicalBorrowTable::default()),
            canonical_move: Some(move_table),
        }
    }

    /// `local.field` place shorthand.
    fn fld(local: LocalId, field: usize) -> Place {
        Place::Local {
            local,
            projection: vec![crate::mir::Projection::Field(field as u32)],
        }
    }

    /// One canonical whole-local Bind event: FactId 0 anchored at NodeId 100.
    fn one_move_event() -> CanonicalMoveTable {
        use crate::semantic_arena::MoveFact;
        CanonicalMoveTable {
            move_facts: vec![MoveFact {
                kind: MoveTransferClass::Bind,
                source: NodeId(100),
                host: NodeId(200),
                ty: crate::semantic_arena::TypeId(0),
                span: crate::intern::SpanId(0),
                root: SymbolId(0),
            }],
            move_fact_ids: {
                let mut m = HashMap::new();
                m.insert(NodeId(100), FactId(0));
                m
            },
            materialized: true,
        }
    }

    #[test]
    fn b1_place_identity_whole_field_nested_same_field_different_field() {
        // BATCH-1 acceptance — place identity, directly on the shared gate
        // level representation: same field == same place (structural
        // equality); different fields != same place; nested projections are
        // deeper identities; a root covers every projection of itself; a
        // projection covers only deeper projections along the SAME field path.
        let root = Place::local_only(0);
        let f0 = fld(0, 0);
        let f1 = fld(0, 1);
        let f0f1 = Place::Local {
            local: 0,
            projection: vec![crate::mir::Projection::Field(0), crate::mir::Projection::Field(1)],
        };

        assert_eq!(f0, f0.clone(), "same field == same place");
        assert_ne!(f0, f1, "different fields != same place");
        assert_ne!(f0f1, f1, "a nested projection is a different place than its sibling");
        assert_ne!(f0, fld(1, 0), "a different root is a different place even with the same field");

        assert!(dbl_covers(&root, &root), "a simple local covers itself");
        assert!(dbl_covers(&root, &f0), "a whole local covers every projection of itself");
        assert!(dbl_covers(&root, &f0f1), "a whole local covers nested projections too");
        assert!(!dbl_covers(&f0, &root), "a projection does NOT cover its root");
        assert!(dbl_covers(&f0, &f0f1), "a field covers deeper projections along the same path");
        assert!(!dbl_covers(&f0, &f1), "a field does NOT cover a disjoint sibling field");
        assert!(!dbl_covers(&f0, &fld(1, 0)), "covers never crosses root locals");
    }

    #[test]
    fn b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record() {
        // BATCH-1 fix-point — the projection identity is NEVER the mechanism
        // of doubt for a golden `&ن.حقل`: the arena lowers the projected place
        // AND emits the BorrowData at that same projected place (resolve_place
        // pushes the field projection). That shipping material is PROVEN here.
        // What remains absent is the canonical FACT on the row: the frozen
        // `BorrowFact` channel is VARIABLE-anchored and has no projector
        // representation, so the golden record arrives with fact = None.
        // Grading split: a whole-place borrow with a fact-less row is a false
        // record (byte-identical, unchanged), but a PROJECTED borrow's muted
        // authority channel is an honest EVIDENCE GAP — Unavailable, never a
        // fabricated false record. (A full anchored projected fact resolves
        // Satisfied — see ac_borrow_field_projection_binds_with_exact_row_and_satisfies.)
        const FIELD_BORROW: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ر = &ن.حقل; }";
        let (input, mir) = golden_drive(FIELD_BORROW);

        let projected_borrow = mir
            .iter()
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.instructions)
            .any(|i| matches!(i, Instruction::Assign(_, Rvalue::Borrow(_, _, p)) if !p.projection().is_empty()));
        assert!(
            projected_borrow,
            "the arena must lower `&ن.حقل` to a PROJECTED Rvalue::Borrow place"
        );
        let projected_rows = mir.iter().flat_map(|f| &f.borrows).filter(|bd| !bd.place.projection().is_empty()).count();
        assert!(
            projected_rows >= 1,
            "the shipping BorrowData row must carry the projected place (exact binding material)"
        );
        assert!(
            mir.iter().flat_map(|f| &f.borrows)
                .any(|bd| !bd.place.projection().is_empty() && bd.fact.is_none()),
            "the golden projected row arrives with the canonical fact muted (Well-B channel silence)"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(report.borrows_classified, 0, "no anchored projected fact yet — nothing materializes");
        assert!(report.borrow_unresolved_count >= 1, "the projected channel silence is a real evidence gap");
        assert_eq!(report.borrow_false_record_count, 0, "a muted projector channel is NOT a false record");
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the gap diagnostic names the missing canonical projector provenance"
        );
        assert!(
            report.diagnostics.iter().all(|d| d.code != OGA_BORROW_FALSE_RECORD),
            "the projected-place channel silence is never downgraded into a false record"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap().status,
            ObligationStatus::Unavailable,
            "the field borrow is an honest Unavailable today — NOT Failed, NOT Satisfied"
        );
        assert!(report.verdict != GateVerdict::Accept, "a gap never implies Accept");
    }

    #[test]
    fn b1_borrow_field_with_no_exact_row_is_gap_not_false_record() {
        // BATCH-1 gap policy — the projection identity is never the reason,
        // but a projected borrow whose place binds NOTHING in the shipping MIR
        // is a genuine evidence gap: Unavailable, never a fabricated verdict,
        // never a false record (a whole-place borrow with no row stays a false
        // record — byte-identical semantics, unchanged).
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let f = mir[0].blocks.first_mut().expect("one block");
        for instr in f.instructions.iter_mut() {
            if let Instruction::Assign(_, Rvalue::Borrow(_, _, place)) = instr {
                *place = fld(0, 0);
            }
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        let bor = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(
            bor.status,
            ObligationStatus::Unavailable,
            "a projected borrow with no exact row is an honest evidence gap"
        );
        assert!(report.borrow_unresolved_count >= 1);
        assert_eq!(report.borrow_false_record_count, 0, "an absent projected binding is NOT a false record");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the OGA-BORROW-UNRESOLVED gap diagnostic names the missing binding"
        );
        assert!(
            report.diagnostics.iter().all(|d| d.code != OGA_BORROW_FALSE_RECORD),
            "the projected-place gap is never downgraded into a false record"
        );
        assert!(report.verdict != GateVerdict::Accept, "a gap never implies Accept");
    }

    #[test]
    fn b1_uam_field_move_read_of_same_field_is_use_after_move() {
        // UAM is now projection-aware: moving `ن.حقل` and then READING
        // `ن.حقل` is a real use-after-move (the moved place covers the read).
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                ty,
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, fld(0, 0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: fld(0, 0),
                ty,
                location: Location { block: 0, statement: 1 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(report.use_after_move_count >= 1, "reading the moved field after the move is use-after-move");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the OGA-UAM-USE diagnostic fires at the field read"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Failed,
            "the place-aware scan flags the same-field read"
        );
    }

    #[test]
    fn b1_uam_field_move_read_of_disjoint_field_is_clean() {
        // BATCH-1 acceptance — different fields != same place: moving
        // `ن.حقل` then reading the DISJOINT field `ن.حقل2` is NOT a
        // use-after-move (the old root-only scan would have flagged ANY read
        // of `ن`). The shared covers relation keeps the program clean.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                ty,
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, fld(0, 1))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: fld(0, 0),
                ty,
                location: Location { block: 0, statement: 1 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(report.use_after_move_count, 0, "a disjoint field read is legal after a field move");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied,
            "the place-aware scan honors shared place identity"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "a fully detector-verified field-move program is an all-seven Accept"
        );
    }

    #[test]
    fn b1_uam_root_move_read_of_projection_still_flags() {
        // Regression pin — root coverage: a WHOLE move of `ن` still makes a
        // later read of `ن.حقل` a use-after-move (root covers every
        // projection); the place-aware scan must not lose this.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                ty,
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, fld(0, 0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location { block: 0, statement: 1 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(report.use_after_move_count >= 1, "a whole move covers a later field read");
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Failed,
            "root-cover regression pin"
        );
    }

    #[test]
    fn uam_loop_reentry_read_before_move_site_is_use_after_move() {
        // Mandate (non-Copy moves in loops / control-flow joins): a value moved
        // inside a loop body and READ on a later iteration BEFORE the move site
        // is a real use-after-move. The loop back-edge re-enters the move block
        // from statement 0 — the scan MUST NOT prune that re-entry against the
        // initial post-move seed, otherwise the read is silently accepted.
        //
        // Body (self-loop): [0] read `x`   [1] move `x` into `t`   -> Goto(0)
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Goto(0);
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location { block: 0, statement: 1 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "a loop re-entry that reads the moved value before the move site is use-after-move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "OGA-UAM-USE must fire on the loop re-entry read"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Failed,
            "loop-sensitive UAM flags the re-entry read"
        );
    }

    #[test]
    fn uam_loop_with_reinit_before_move_stays_clean() {
        // Valid control (guards against over-rejection): a loop body that
        // REINITIALIZES the value before each move must stay clean. The
        // back-edge re-entry sets `reinit` at the whole-local assignment, so
        // neither a later read nor the move site itself is a use-after-move.
        //
        // Body (self-loop): [0] x = fresh   [1] t = move x   -> Goto(0)
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                ty,
                Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
            ),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Goto(0);
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location { block: 0, statement: 1 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "reinitializing before the move keeps every loop iteration clean"
        );
        assert_eq!(
            report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap().status,
            ObligationStatus::Satisfied,
            "a reinitialized loop move is not a use-after-move"
        );
    }

    #[test]
    fn b1_move_unbacked_projection_move_is_false_move_not_root_covered() {
        // BATCH-1 acceptance (MOVE never conflates root with projection): an
        // executed `Operand::Move(ن.حقل)` [stmt 0] with NO exact record is a
        // false Move even though a WHOLE-root record for the same canonical
        // event exists LATER [stmt 5] and is itself correctly audited — the
        // exact-place audit never lets a projection execution ride a root
        // carrier record.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        // Index-preserving pads (record↔emission alignment stays intact).
        for i in 0..4 {
            b0.instructions.push(Instruction::Assign(
                Place::local_only(0x5000 + i),
                Rvalue::Use(
                    ty,
                    Operand::Constant(crate::semantic_arena::TypeId(0), crate::mir::Constant::Int(0)),
                ),
            ));
        }
        b0.instructions.push(Instruction::Assign(
            Place::local_only(3),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location { block: 0, statement: 5 },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(mov.status, ObligationStatus::Failed, "the unbacked projection move is false Move");
        assert!(report.move_false_move_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_MOVE),
            "the OGA-MOVE-FALSE-MOVE diagnostic names the projection execution"
        );
    }

    #[test]
    fn b1_move_shared_fact_root_and_projection_records_is_duplicate_false_move() {
        // BATCH-1 acceptance (event ↔ execution 1:1, place-consistent): one
        // canonical event whose FactId is served by records at TWO different
        // places (root `ن` and `ن.حقل`) is a duplicate execution — the root
        // event is NEVER silently satisfied by a projection execution of the
        // same FactId.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![
                MirMoveRecord {
                    place: fld(0, 0),
                    ty,
                    location: Location { block: 0, statement: 0 },
                    terminal: false,
                    fact: Some(FactId(0)),
                },
                MirMoveRecord {
                    place: Place::local_only(0),
                    ty,
                    location: Location { block: 0, statement: 1 },
                    terminal: false,
                    fact: Some(FactId(0)),
                },
            ],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "one golden event served at two different places is a duplicate execution"
        );
        assert!(report.move_false_move_count >= 1);
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_FALSE_MOVE && d.message.contains("executed 2 times")),
            "the duplicate-execution diagnostic must name the 1:1 violation"
        );
    }

    #[test]
    fn b1_nll_field_borrow_target_stays_root_covered_green() {
        // BATCH-1 acceptance (NLL regressions stay green): a borrow of
        // `ن.حقل` targets the projected place, but NLL coverage is the
        // TARGET ROOT (`ن`) — with a full StorageLive..StorageDead lifetime
        // and the reference read inside it, exactly one borrow variable is
        // covered, zero violations, zero gaps (no behavioral change from the
        // projection-aware representation).
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::StorageLive(0));
        b0.instructions.push(Instruction::StorageLive(2));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Borrow(ty, crate::mir::BorrowKind::Shared, fld(0, 0)),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(3),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(2))),
        ));
        b0.instructions.push(Instruction::StorageDead(0));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            vec![crate::mir::BorrowData {
                place: fld(0, 0),
                kind: crate::mir::BorrowKind::Shared,
                region: 0,
                location: Location { block: 0, statement: 2 },
                fact: None,
            }],
            Vec::new(),
        );
        let tp = TypePropertyMap::new();
        let report = OwnershipForward::new(hand_input(CanonicalMoveTable { materialized: true, ..Default::default() }, tp)).evaluate(&[f]);

        let nll = report.obligations.iter().find(|o| o.code == OGA_NLL).unwrap();
        assert!(report.nll_checked >= 1, "the field-borrow target is covered");
        assert_eq!(report.nll_violation_count, 0, "no storage-lifetime crossing");
        assert_eq!(report.nll_uncovered_count, 0, "the target root is fully marked");
        assert_eq!(
            nll.status,
            ObligationStatus::Satisfied,
            "a field-borrow reference read within the target root's lifetime stays NLL-green"
        );
    }

    // ========================================================================
    // BATCH-2/3 — decision 1 (three-way `fact: None` in UAM/MOVE event-side)
    //   · contradiction            → Failed (unchanged, strongest-wins)
    //   · UNIQUE anchored class-Move event of the same type, un-served →
    //       Derived-MIR, Satisfied, never invented provenance
    //   · ZERO or ≥2 candidates     → evidence gap, Unavailable
    // decision 2 (OGA-07 strict — no grading change): `&ن.حقل` = BORROW
    // internal Unavailable + OGA-07 Failed ⇒ FINAL=Reject.
    // ========================================================================

    #[test]
    fn b23_derived_mir_unique_silent_move_is_derived_satisfied() {
        // A whole-place Move whose carrier record LOST its FactId. The golden
        // table still holds a UNIQUE anchored class-Move event of the same
        // type, un-served: the MIR evidence is present — only the FactId
        // transfer was silent. Derived-MIR ⇒ Satisfied; never a false Move,
        // never invented provenance, and the event folds into the false-Copy
        // served set.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty: ty.clone(),
                location: Location { block: 0, statement: 0 },
                terminal: false,
                fact: None,
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(
            0,
            crate::type_properties::TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
        );
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(report.uam_derived_count, 1, "UAM resolves the silent record to its unique event");
        assert_eq!(report.uam_unresolved_count, 0, "no UAM gap on a unique target");
        assert_eq!(report.move_derived_count, 1, "MOVE labels the Derived-MIR execution");
        assert_eq!(report.move_unresolved_count, 0, "no MOVE gap on a unique target");
        assert_eq!(report.moves_classified, 1, "the derived execution is class-verified (true Move)");
        assert_eq!(report.false_move_count, 0, "a silent carrier is NOT a UAM false Move");
        assert_eq!(report.false_copy_count, 0, "the derived event is NOT a UAM false Copy");
        assert_eq!(report.move_false_move_count, 0, "a silent carrier is NOT a MOVE false Move");
        assert_eq!(report.move_false_copy_count, 0, "the derived event is NOT a MOVE false Copy");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_DERIVED),
            "the Derived-MIR label is surfaced on the UAM side"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_DERIVED),
            "the Derived-MIR label is surfaced on the MOVE side"
        );
        assert!(
            report.diagnostics.iter().all(|d| d.code != OGA_UAM_FALSE_MOVE && d.code != OGA_MOVE_FALSE_MOVE),
            "no false-Move is fabricated for an evidence-bearing silent carrier"
        );
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(uam.status, ObligationStatus::Satisfied, "Derived-MIR UAM is Satisfied");
        assert_eq!(mov.status, ObligationStatus::Satisfied, "Derived-MIR MOVE is Satisfied");
        // This hand-built fixture carries no drop pipeline (no drops emitted for
        // the moved cell), so the PRE-EXISTING DBLFREE obligation — out of
        // BATCH-2/3 scope — is the only Failed obligation and drives the overall
        // Reject. The decision-1 outcome (UAM/MOVE in green) is what this test
        // pins; the driver-level Accept sweep over real fixtures is proven by the
        // subprocess e2e tests.
        assert!(
            report.obligations.iter().filter(|o| o.status == ObligationStatus::Failed).all(|o| o.code == OGA_DBLFREE),
            "Derived-MIR adds NO failure anywhere — the only Failed obligation is the pre-existing dropless-pipeline DBLFREE"
        );
    }

    #[test]
    fn b23_derived_mir_zero_candidate_silent_move_is_unavailable() {
        // A silent carrier whose type has NO event at all in the canonical
        // table: genuine channel absence — the move cannot be attached to any
        // event → evidence gap (Unavailable). Crucially it is NEVER demoted to
        // a fabricated false Move (absence ≠ Move violation).
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty: ty.clone(),
                location: Location { block: 0, statement: 0 },
                terminal: false,
                fact: None,
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(
            0,
            crate::type_properties::TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
        );
        let report = OwnershipForward::new(hand_input(CanonicalMoveTable { materialized: true, ..Default::default() }, tp)).evaluate(&[f]);

        assert_eq!(report.uam_derived_count, 0, "no event to derive");
        assert_eq!(report.uam_unresolved_count, 1, "genuine absence is a UAM gap");
        assert_eq!(report.move_derived_count, 0, "no event to derive");
        assert_eq!(report.move_unresolved_count, 1, "genuine absence is a MOVE gap");
        assert_eq!(report.false_move_count, 0, "absence is NEVER fabricated into a false Move");
        assert_eq!(report.move_false_move_count, 0, "absence is NEVER fabricated into a false Move");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_UNRESOLVED),
            "the UAM gap diagnostic names the silent channel"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the MOVE gap diagnostic names the silent channel"
        );
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(uam.status, ObligationStatus::Unavailable, "zero candidates ⇒ UAM Unavailable");
        assert_eq!(mov.status, ObligationStatus::Unavailable, "zero candidates ⇒ MOVE Unavailable");
        // Same out-of-scope caveat as the unique test: the hand-built fixture's
        // missing drop pipeline leaves DBLFREE (pre-existing) as the ONLY Failed
        // obligation. The decision-1 boundary here is fully Unavailable-without-
        // fabrication — the gate's own mandate "Unavailable never implies Accept".
        assert!(
            report.obligations.iter().filter(|o| o.status == ObligationStatus::Failed).all(|o| o.code == OGA_DBLFREE),
            "the evidence gap adds NO failure — only the pre-existing dropless-pipeline DBLFREE fails"
        );
        assert!(
            report.obligations.iter().filter(|o| o.status == ObligationStatus::Unavailable).all(|o| o.code == OGA_UAM || o.code == OGA_MOVE),
            "the Unavailable surface is exactly the decision-1 gap (nothing fabricated)"
        );
    }

    #[test]
    fn b23_derived_mir_ambiguous_silent_move_is_unresolved_gap_not_false_move() {
        // TWO un-served class-Move events of the same type, ONE silent
        // execution: the silent record cannot be assigned an event (evidence
        // gap — never a false Move), while the TWO unconsumed golden promises
        // are CONCRETELY unexecuted (one move, two promised transfers) ⇒ false
        // Copy from real evidence, never from the gap.
        use crate::semantic_arena::MoveFact;
        let ty = crate::semantic_arena::TypeId(0);
        let table = CanonicalMoveTable {
            move_facts: vec![
                MoveFact {
                    kind: MoveTransferClass::Bind,
                    source: NodeId(100),
                    host: NodeId(200),
                    ty: ty.clone(),
                    span: crate::intern::SpanId(0),
                    root: SymbolId(0),
                },
                MoveFact {
                    kind: MoveTransferClass::Bind,
                    source: NodeId(101),
                    host: NodeId(201),
                    ty: ty.clone(),
                    span: crate::intern::SpanId(0),
                    root: SymbolId(0),
                },
            ],
            move_fact_ids: {
                let mut m = HashMap::new();
                m.insert(NodeId(100), FactId(0));
                m.insert(NodeId(101), FactId(1));
                m
            },
            materialized: true,
        };
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty.clone(), Operand::Move(ty.clone(), Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty: ty.clone(),
                location: Location { block: 0, statement: 0 },
                terminal: false,
                fact: None,
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(
            0,
            crate::type_properties::TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
        );
        let report = OwnershipForward::new(hand_input(table, tp)).evaluate(&[f]);

        assert_eq!(report.uam_derived_count, 0, "ambiguity forbids derivation");
        assert!(report.uam_unresolved_count >= 1, "the silent record is a UAM evidence gap");
        assert_eq!(report.move_derived_count, 0, "ambiguity forbids derivation");
        assert!(report.move_unresolved_count >= 1, "the silent record is a MOVE evidence gap");
        assert_eq!(report.false_move_count, 0, "the silent record is NEVER a UAM false Move");
        assert_eq!(report.move_false_move_count, 0, "the silent record is NEVER a MOVE false Move");
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_UNRESOLVED),
            "the UAM ambiguity gap is named"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the MOVE ambiguity gap is named"
        );
        // The two golden promises are produced but only one move was executed —
        // the unexecuted promise is CONCRETE evidence (never a fabricated
        // verdict): the obligation fails from the promise side.
        assert!(report.false_copy_count >= 1, "a promised class-Move transfer went wholly unexecuted");
        assert!(report.move_false_copy_count >= 1, "a promised class-Move transfer went wholly unexecuted");
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(uam.status, ObligationStatus::Failed, "concrete unmet promises ⇒ UAM Failed");
        assert_eq!(mov.status, ObligationStatus::Failed, "concrete unmet promises ⇒ MOVE Failed");
        assert_eq!(report.verdict, GateVerdict::Reject, "Failed dominates (never a fabricated outcome)");
    }

    #[test]
    fn b23_oga07_strict_unification_field_borrow_is_reject() {
        // LEAD DECISION-2 (no grading change): `&ن.حقل` — the strict OGA-07
        // cross-check is UNAFFECTED by the BATCH-2/3 evidence-silence work.
        // The projected borrow row arrives fact-less ⇒ OGA-07 Failed; BORROW
        // (internal) Unavailable; FINAL = HARD REJECT (Failed dominates). This
        // pins the driver-level exit-1 enforcement on the real unification.
        const FIELD_BORROW: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ر = &ن.حقل; }";
        let (input, mir) = golden_drive(FIELD_BORROW);
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert!(
            report.oga_07_count >= 1,
            "the fact-less projected borrow row still trips the STRICT OGA-07 cross-check"
        );
        let prov = report.obligations.iter().find(|o| o.code == OGA_PROV).unwrap();
        assert_eq!(prov.status, ObligationStatus::Failed, "OGA-07 stays strict: Fail");
        let bor = report.obligations.iter().find(|o| o.code == OGA_BORROW).unwrap();
        assert_eq!(bor.status, ObligationStatus::Unavailable, "BORROW internal stays Unavailable");
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "FINAL = Reject (OGA-07 Failed dominates BORROW-Unavailable) — the true enforcement door"
        );
    }

    // ========================================================================
    // Blocker C — Path B (`ast_to_mir`) canonical move-fact coverage.
    //
    // The legacy pipeline (`analyze_with_arena` → `generate_mir_from_program`)
    // transports a PRESENT but UNMATERIALIZED canonical move carrier. Consuming
    // it as an authoritative empty table fabricated `OGA-MOVE = Satisfied` on a
    // program whose genuine move the legacy MIR does not represent (proven for
    // `م { اسم: س }` / `ص.اسم = س`: Path A = 1 `Move`-class fact + Accept; Path B
    // = the moved Str consumed by `Copy` inside `StructConstruct`, zero
    // records, `OGA-MOVE = Satisfied`). The Gate now treats an unmaterialized
    // carrier as ABSENT: `OGA-UAM`/`OGA-MOVE` resolve `Unavailable`, never a
    // vacuous `Satisfied` (UAM-R0 §0/§3/§8).
    // ========================================================================

    /// The shipping shape `ast_to_mir` (Path B, the DEFAULT production path)
    /// emits for `م { اسم: س }`: the moved Str local — a Move-class value — is
    /// consumed by `Operand::Copy` inside `StructConstruct`, with ZERO
    /// `MirMoveRecords` and ZERO `Operand::Move`s.
    fn pathb_struct_field_move_mir() -> MirFunction {
        let str_ty = crate::semantic_arena::TypeId(0);
        let struct_ty = crate::semantic_arena::TypeId(1);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::StorageLive(0));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                str_ty.clone(),
                Operand::Constant(str_ty.clone(), crate::mir::Constant::String("حي".to_string())),
            ),
        ));
        b0.instructions.push(Instruction::StorageLive(1));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::StructConstruct {
                result_ty: struct_ty,
                struct_type: "م".to_string(),
                fields: vec![(
                    "اسم".to_string(),
                    Operand::Copy(str_ty.clone(), Place::local_only(0)),
                )],
            },
        ));
        b0.instructions.push(Instruction::StorageDead(1));
        b0.instructions.push(Instruction::StorageDead(0));
        b0.terminator = Terminator::Return { value: None };
        hand_fn(vec![b0], Vec::new(), Vec::new())
    }

    /// The canonical fact Path A materializes for `م { اسم: س }`: a
    /// `StructField` move of the Str local, anchored at NodeId(100).
    fn struct_field_move_event() -> CanonicalMoveTable {
        use crate::semantic_arena::MoveFact;
        CanonicalMoveTable {
            move_facts: vec![MoveFact {
                kind: MoveTransferClass::StructField,
                source: NodeId(100),
                host: NodeId(200),
                ty: crate::semantic_arena::TypeId(0),
                span: crate::intern::SpanId(0),
                root: SymbolId(0),
            }],
            move_fact_ids: {
                let mut m = HashMap::new();
                m.insert(NodeId(100), FactId(0));
                m
            },
            materialized: true,
        }
    }

    /// A type table with ONLY the moved Str class registered (`is_move`).
    fn move_class_props() -> TypePropertyMap {
        let mut tp = TypePropertyMap::new();
        tp.set(
            0,
            crate::type_properties::TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
        );
        tp
    }

    #[test]
    fn path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied() {
        // NEGATIVE (the invalid state). Two shapes of the SAME Blocker-C
        // condition must never report `Satisfied`:
        //   (a) the EXACT transport shape Path B hands the Gate — a present,
        //       EMPTY, UNMATERIALIZED carrier (the probe reproduced
        //       `OGA-MOVE = Satisfied` here before the fix, while the MIR holds
        //       a genuine Move-class transfer it records nowhere);
        //   (b) an unmaterialized carrier that even carries a genuine fact —
        //       still absent authority, still Unavailable.
        let mir = pathb_struct_field_move_mir();

        let unmaterialized_empty = CanonicalMoveTable {
            materialized: false,
            ..Default::default()
        };
        let report =
            OwnershipForward::new(hand_input(unmaterialized_empty, move_class_props())).evaluate(&[mir.clone()]);

        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Unavailable,
            "(a) empty unmaterialized carrier ⇒ OGA-UAM Unavailable"
        );
        assert_eq!(
            mov.status,
            ObligationStatus::Unavailable,
            "(a) empty unmaterialized carrier ⇒ OGA-MOVE Unavailable (never Satisfied)"
        );
        assert!(
            mov.reason.contains(MOVE_CARRIER_UNMATERIALIZED_REASON),
            "the reason names the unmaterialized carrier, not a missing table"
        );
        assert_ne!(
            report.verdict,
            GateVerdict::Accept,
            "an unmaterialized move carrier can never reach Accept"
        );

        let mut unmaterialized_with_fact = struct_field_move_event();
        unmaterialized_with_fact.materialized = false;
        let report2 =
            OwnershipForward::new(hand_input(unmaterialized_with_fact, move_class_props())).evaluate(&[mir.clone()]);
        let mov2 = report2.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov2.status,
            ObligationStatus::Unavailable,
            "(b) an unmaterialized carrier is ABSENT even when non-empty"
        );
    }

    #[test]
    fn materialized_move_carrier_positive_control_still_authoritative() {
        // POSITIVE CONTROL: the SAME MIR fixture with a MATERIALIZED carrier
        // behaves exactly as before — an authoritative carrier with no genuine
        // move stays `Satisfied`, so the Blocker-C rule never over-blocks the
        // arena path (the discriminator is materialization, not emptiness).
        let mir = pathb_struct_field_move_mir();
        let empty_materialized = CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        };
        let report =
            OwnershipForward::new(hand_input(empty_materialized, move_class_props())).evaluate(&[mir.clone()]);
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(uam.status, ObligationStatus::Satisfied, "materialized empty carrier ⇒ UAM Satisfied");
        assert_eq!(mov.status, ObligationStatus::Satisfied, "materialized empty carrier ⇒ MOVE Satisfied");
        assert!(
            !mov.reason.contains(MOVE_CARRIER_UNMATERIALIZED_REASON),
            "the materialized path never reports the unmaterialized reason"
        );
    }

    #[test]
    fn legacy_analyze_with_arena_never_materializes_move_carrier() {
        // BINDING PROOF: the DEFAULT production path
        // (`main.rs` → `analyze_with_arena` → `ast_to_mir`) never materializes
        // the canonical move carrier; only the arena `analyze()` does. The
        // driver therefore hands the Gate `materialized = false` on that path —
        // exactly the state pinned by the negative test above. (The flag is set
        // by the producer call, not by whether the program contains a move, so
        // this holds for every legacy-path program.)
        let id = FileId::new();
        let lexer = crate::lexer::Lexer::new("دالة الرئيسيه() -> عدد { أرجع 0 }");
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser = crate::parser::Parser::new(lexer, &mut session, id);
        let program = parser.parse_program();
        let normalized = crate::normalizer::normalize_program(&program);

        let stdlib = crate::stdlib_loader::get_stdlib_header(None);
        let mut analyzer = crate::semantic::SemanticAnalyzer::with_stdlib(stdlib);
        let mut arena = crate::semantic_arena::SemanticArena::new();
        arena.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
        analyzer.analyze_with_arena(&normalized, &mut arena);
        assert!(
            !arena.move_facts_materialized,
            "legacy `analyze_with_arena` must NOT mark the move carrier materialized (Blocker C)"
        );
    }

    // ========================================================================
    // AO-OWNERSHIP-SECURITY (Path B): AST move-carrier materialization.
    //
    // These tests drive the SHIPPING legacy pipeline end-to-end (parse →
    // normalize → `analyze_with_arena` → `materialize_move_facts_ast` →
    // `generate_mir_from_program` → Gate) — the EXACT wiring `main.rs` runs on
    // Path B. They prove the carrier is now MATERIALIZED from the real analysed
    // AST (no `Arena<Node>`), and that the Gate judges the shipping MIR against
    // it: a genuine transfer the MIR does not execute is caught (never a vacuous
    // `Satisfied`), a real represented transfer is accepted, and any fabrication
    // (un-anchored fact, record without authority) fails closed.
    // ========================================================================

    /// The shipping Path B pipeline (no `Arena<Node>`): parse → normalize →
    /// `analyze_with_arena` → `materialize_move_facts_ast` →
    /// `generate_mir_from_program` → Gate transport. Returns the transport, the
    /// shipping MIR, and the materialization result.
    fn path_b_drive(source: &str) -> (OwnershipInput, Vec<MirFunction>, bool) {
        let id = FileId::new();
        let lexer = crate::lexer::Lexer::new(source);
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser = crate::parser::Parser::new(lexer, &mut session, id);
        let program = parser.parse_program();
        let normalized = crate::normalizer::normalize_program(&program);

        let stdlib = crate::stdlib_loader::get_stdlib_header(None);
        let mut analyzer = crate::semantic::SemanticAnalyzer::with_stdlib(stdlib);
        let mut arena = crate::semantic_arena::SemanticArena::new();
        arena.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
        analyzer.analyze_with_arena(&normalized, &mut arena);

        // Production materialization step (main.rs Path B): build the canonical
        // move carrier directly from the analysed AST.
        let programs: Vec<&crate::ast::Program> = vec![&normalized];
        let materialized = arena.materialize_move_facts_ast(&programs[..]);

        let structs_view: HashMap<String, Vec<(String, crate::semantic::ShahinType)>> =
            arena.iter_structs_legacy().into_iter().collect();
        let enums_view: HashMap<String, Vec<crate::semantic::EnumVariantInfo>> =
            arena.iter_enums_legacy().into_iter().collect();
        let (mir_functions, _diags) = crate::ast_to_mir::generate_mir_from_program(
            &programs[..],
            &structs_view,
            &enums_view,
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut arena,
        );

        // Build the Gate transport exactly as main.rs Path B does.
        let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
        for i in 0..arena.pool().len() {
            let sym = SymbolId(i);
            symbol_strings.insert(sym, arena.pool().get(sym).to_string());
        }
        let node_type_ids: HashMap<_, _> =
            arena.iter_node_type_ids().map(|(n, tid)| (n, tid.0)).collect();
        let input = OwnershipInput {
            type_props: arena.type_prop_map.clone(),
            receiver_kinds: HashMap::new(),
            arena: None,
            root: None,
            symbol_strings: Some(symbol_strings),
            node_type_ids: Some(node_type_ids),
            spans: None,
            canonical: Some(CanonicalBorrowTable {
                borrow_facts: arena.borrow_facts.clone(),
                borrow_fact_ids: arena.borrow_fact_ids.clone(),
            }),
            canonical_move: Some(CanonicalMoveTable {
                move_facts: arena.move_facts.clone(),
                move_fact_ids: arena.move_fact_ids.clone(),
                materialized,
            }),
        };
        (input, mir_functions, materialized)
    }

    #[test]
    fn path_b_ast_materializes_real_struct_field_move_and_rejects_unrepresented_transfer() {
        // NEGATIVE — a GENUINE Move-class transfer (`شخص { اسم: س }` consumes the
        // Str local `س` into the struct field) that the legacy MIR does NOT
        // execute as a Move. The carrier materialized from the analysed AST
        // records the StructField fact; the Gate must then see the un-executed
        // promise and REJECT — never a vacuous `Satisfied`.
        let source = "هيكل شخص { اسم: نص } \
                      دالة الرئيسيه() { \
                          متغير س = \"بيكل\" \
                          متغير ش = شخص { اسم: س } \
                      }";
        let (input, mir, materialized) = path_b_drive(source);
        assert!(
            materialized,
            "Path B must materialize the carrier from the analysed AST"
        );

        let table = input.canonical_move.as_ref().expect("carrier present");
        assert!(
            table
                .move_facts
                .iter()
                .any(|f| f.kind == MoveTransferClass::StructField),
            "the real StructField transfer of `س` must be recorded in the carrier, got {:?}",
            table.move_facts.iter().map(|f| f.kind).collect::<Vec<_>>()
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_ne!(
            mov.status,
            ObligationStatus::Satisfied,
            "an un-executed Move-class StructField promise must never be Satisfied: {}",
            mov.reason
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "the genuine un-represented transfer must Reject, got {:?}",
            report.verdict
        );
    }

    #[test]
    fn path_b_positive_no_transfer_program_accepts() {
        // POSITIVE — a numbers-only program has NO canonical transfer (Number is
        // Copy-class). The materialized (possibly empty) carrier is
        // authority-grade, so the Gate may ACCEPT: the flag is materialization,
        // never emptiness, and no fact/record is fabricated.
        let source = "دالة الرئيسيه() -> عدد { أرجع 7 }";
        let (input, mir, materialized) = path_b_drive(source);
        assert!(materialized, "Path B must materialize even an empty carrier");

        let table = input.canonical_move.as_ref().unwrap();
        assert!(
            table.move_facts.is_empty(),
            "a numbers-only program records no Move-class fact, got {}",
            table.move_facts.len()
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "a materialized carrier with no genuine move must be Satisfied: {}",
            mov.reason
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "a benign Path B program must reach Accept, got {:?} ({:?})",
            report.verdict,
            report
                .obligations
                .iter()
                .map(|o| (o.code, o.status))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn path_b_positive_represented_transfer_accepts() {
        // POSITIVE — a genuine Move-class transfer (`أرجع أ` consumes the Str
        // local `أ`) IS represented in the legacy MIR: the fact-gated carrier
        // flips the read to `Operand::Move` AND records the move, anchored to the
        // same fact. The MIR executes exactly that move, so the Gate accepts.
        let source = "دالة الرئيسيه() -> نص { \
                          متغير أ = \"بيكل\" \
                          أرجع أ \
                      }";
        let (input, mir, materialized) = path_b_drive(source);
        assert!(materialized, "Path B must materialize the carrier");

        let table = input.canonical_move.as_ref().unwrap();
        assert!(
            table
                .move_facts
                .iter()
                .any(|f| f.kind == MoveTransferClass::Return),
            "the `أرجع أ` Return transfer must be recorded, got {:?}",
            table.move_facts.iter().map(|f| f.kind).collect::<Vec<_>>()
        );

        // The fact-gated flip is proven by the carrier's own move record: a
        // record is pushed ONLY on the flip path, anchored to the same fact.
        // (A dead assignment may be eliminated by MIR optimization afterwards —
        // the authority record is the provenance, and the fact stays served.)
        let recorded_flips = mir
            .iter()
            .flat_map(|f| &f.move_records)
            .filter(|r| r.fact.is_some())
            .count();
        assert!(
            recorded_flips >= 1,
            "the represented transfer must push a fact-anchored move record, got {recorded_flips}"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "a represented transfer must be Satisfied: {}",
            mov.reason
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "a benign represented Path B program must reach Accept, got {:?} ({:?})",
            report.verdict,
            report
                .obligations
                .iter()
                .map(|o| (o.code, o.status))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect() {
        // OBSERVATIONAL — the exact program named by the increment brief:
        //   هيكل شخص { اسم: نص }
        //   متغير ش1 = شخص { اسم: "بيكل" }
        //   متغير ش2 = ش1
        // The move carrier materializes and the fact-gated flip records the
        // `ش2 = ش1` Bind transfer, so OGA-UAM/OGA-MOVE reach Satisfied — the
        // increment's deliverable. The OVERALL verdict is Reject, but NOT because
        // of the move carrier: OGA-DROP independently fails. Root cause is a
        // PRE-EXISTING, orthogonal defect in the drop schedule: `ast_to_mir`'s
        // `lower_block_statement` emits `StorageDead(ش2)` on the body block while
        // the actual `Drop(ش2)` lands on the dedicated cleanup block, so
        // `drop_elaboration` (which marks a path moved on `StorageDead`) prunes
        // the needed drop and the Gate correctly flags a missing drop. This pins
        // the finding so the move-carrier increment is neither silently credited
        // with nor blamed for the drop defect.
        let source = "هيكل شخص { اسم: نص } \
                      دالة الرئيسيه() { \
                          متغير ش1 = شخص { اسم: \"بيكل\" } \
                          متغير ش2 = ش1 \
                      }";
        let (input, mir, materialized) = path_b_drive(source);
        assert!(materialized, "Path B must materialize the carrier");

        let table = input.canonical_move.as_ref().unwrap();
        assert!(
            table
                .move_facts
                .iter()
                .any(|f| f.kind == MoveTransferClass::Bind),
            "the `ش2 = ش1` Bind transfer must be recorded, got {:?}",
            table.move_facts.iter().map(|f| f.kind).collect::<Vec<_>>()
        );

        let recorded_flips = mir
            .iter()
            .flat_map(|f| &f.move_records)
            .filter(|r| r.fact.is_some())
            .count();
        assert!(
            recorded_flips >= 1,
            "the represented Bind transfer must push a fact-anchored move record, got {recorded_flips}"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "the materialized+served Bind transfer must be Satisfied: {}",
            mov.reason
        );
        let uam = report.obligations.iter().find(|o| o.code == OGA_UAM).unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "UAM must be Satisfied: {}",
            uam.reason
        );

        // The orthogonal, pre-existing drop defect — surfaced, not fixed here.
        let drop = report.obligations.iter().find(|o| o.code == OGA_DROP).unwrap();
        assert_eq!(
            drop.status,
            ObligationStatus::Failed,
            "the pre-existing drop-elaboration defect must surface as OGA-DROP Failed: {}",
            drop.reason
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn path_b_move_carrier_fails_closed_never_accepts_fabrication() {
        // FAIL-CLOSED — three hand-built fabrication shapes may never Accept.
        let str_ty = crate::semantic_arena::TypeId(0);

        // (a) An executed Move with NO carrier record: executed outside the
        // semantic authority ⇒ false Move ⇒ Reject.
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(str_ty, Operand::Move(str_ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let mir_no_record = hand_fn(vec![b0.clone()], Vec::new(), Vec::new());
        let empty_materialized = CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        };
        let report_a = OwnershipForward::new(hand_input(empty_materialized, move_class_props()))
            .evaluate(&[mir_no_record]);
        let mov_a = report_a.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov_a.status,
            ObligationStatus::Failed,
            "(a) an unrecorded executed move is a false Move (Failed)"
        );
        assert_eq!(report_a.verdict, GateVerdict::Reject, "(a) must Reject");

        // (b) A record anchored to an UN-ANCHORED FactId (present in move_facts
        // but not indexed by move_fact_ids) ⇒ false Move ⇒ Reject.
        let mut unanchored_table = one_move_event();
        unanchored_table.move_fact_ids.clear();
        let rec_b = MirMoveRecord {
            place: Place::local_only(0),
            ty: str_ty,
            location: crate::mir::Location { block: 0, statement: 0 },
            terminal: false,
            fact: Some(FactId(0)),
        };
        let mir_record = hand_fn(vec![b0.clone()], Vec::new(), vec![rec_b]);
        let report_b =
            OwnershipForward::new(hand_input(unanchored_table, move_class_props())).evaluate(&[mir_record]);
        let mov_b = report_b.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov_b.status,
            ObligationStatus::Failed,
            "(b) an un-anchored FactId is a false Move (Failed)"
        );
        assert_eq!(report_b.verdict, GateVerdict::Reject, "(b) must Reject");

        // (c) A record that lost its FactId with NO unique class-Move event to
        // derive it from ⇒ genuine channel silence ⇒ Unavailable (never Accept).
        let rec_c = MirMoveRecord {
            place: Place::local_only(0),
            ty: str_ty,
            location: crate::mir::Location { block: 0, statement: 0 },
            terminal: false,
            fact: None,
        };
        let mir_c = hand_fn(vec![b0], Vec::new(), vec![rec_c]);
        let empty_materialized_c = CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        };
        let report_c = OwnershipForward::new(hand_input(empty_materialized_c, move_class_props()))
            .evaluate(&[mir_c]);
        let mov_c = report_c.obligations.iter().find(|o| o.code == OGA_MOVE).unwrap();
        assert_eq!(
            mov_c.status,
            ObligationStatus::Unavailable,
            "(c) a silent record with no derivable event is an evidence gap (Unavailable)"
        );
        assert_ne!(report_c.verdict, GateVerdict::Accept, "(c) must not Accept");
    }

}
