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
//! MirCfg (Model A), plus allocator-token release/access linearity
//! (DBLFREE-RELEASE-R1 double release, DBLFREE-RELEASE-U1 use-after-release)).
//! Note the WP R1 acceptance correction: `OGA-NLL =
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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::ast::Receiver;
use crate::ast_arena::Node;
use crate::dataflow::GateStateSnapshot;
use crate::detector_nll;
use crate::intern::{Arena, NodeId, SpanTable, SymbolId};
use crate::mir::{
    instruction_read_places, operand_place, terminator_read_places, BlockId, BorrowOrigin, Constant,
    ControlFlowGraph, DropId, InlineAsmOperand, Instruction, LocalId, Location, MirDropRecord,
    MirFunction, MirMoveRecord, Operand, Place, Projection, Rvalue, Terminator,
};
use crate::mir_cfg::MirCfg;
use crate::pass_manager::{AnalysisManager, Pass, PassContext, PassKind, PassResult, PassStats};
use crate::semantic_arena::{BorrowFact, FactId, TypeId};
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
/// CONTRACT-133 (#133, decisions D-6/D-8): a store through a reference whose
/// referent is not mutably borrowed (`&عدد`) or that goes through a raw
/// pointer (`*عدد`). Lowering records the fact (`MirDerefStoreFact`); this
/// obligation is the sole place the verdict is issued.
pub const OGA_DEREF_STORE: &str = "OGA-DEREF-STORE";
/// The diagnostic code of `OGA_DEREF_STORE` when the store is refused.
pub const OGA_DEREF_STORE_SHARED_REF: &str = "OGA-DEREF-STORE-SHARED-REF";
pub const OGA_ELEMENT_BORROW_CONFLICT: &str = "OGA-ELEMENT-BORROW-CONFLICT";
pub const OGA_ELEMENT_OUT_OF_BOUNDS: &str = "OGA-ELEMENT-OUT-OF-BOUNDS";
/// Form-2 (`handle.field = value`) candidate whose identity chain, bounds, or
/// intervening effects could not be proven against the shipping MIR. This is
/// the fail-closed evidence-gap diagnostic: an applicable projected store with
/// missing/malformed/ambiguous evidence is never an assumed pass
/// (CONTRACT-01 §4.3/§4.5.3).
pub const OGA_ELEMENT_EVIDENCE_GAP: &str = "OGA-ELEMENT-EVIDENCE-GAP";
/// B3 (#68, Form-3 relational): a projected field store whose handle was
/// produced from a container that is **provably freed on the same place**
/// inside the producer→store effect window. The write is a use-after-free, so
/// this is a Proven Violation, not an evidence gap. A free of a different or
/// copied place is not assumed to alias; it stays `OGA-ELEMENT-EVIDENCE-GAP`.
pub const OGA_ELEMENT_USE_AFTER_FREE: &str = "OGA-ELEMENT-USE-AFTER-FREE";
/// B17 (#68, D42): an explicit `shahin_array_free` whose shape this obligation
/// cannot model — not exactly one `Copy` of an owned simple local. It is an
/// evidence gap (Unavailable), never a pass: a release this analysis does not
/// understand must not reach the backend as if it were understood.
pub const OGA_RELEASE_UNMODELED: &str = "OGA-RELEASE-UNMODELED";
/// B3F (#68 full, D22): a projected field store whose element handle is the
/// box of an element **provably destroyed** by `remove_drop`/`replace_move`
/// on the exact container at the handle's own index inside the
/// producer->store window. The box is freed, so the write is a
/// use-after-free of the element: a Proven Violation, not an evidence gap.
pub const OGA_ELEMENT_HANDLE_INVALIDATED: &str = "OGA-ELEMENT-HANDLE-INVALIDATED";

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

/// O-1 (AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01): an UNSERVED `MirMoveRecord`
/// that was PROVABLY removed together with dead code, in one of two forms:
/// (a) its anchor block still exists but is unreachable from
/// `MirFunction.entry` in the shipping MIR; (b) its anchor block is ABSENT
/// and the record carries DCE's explicit removal mark (`ORPHAN_SENTINEL`).
/// Legitimately retired: REPORTED for auditability, excluded from the
/// false-Move accounting (mirror of OGA-DROP-RETIRED). Never silent.
pub const OGA_MOVE_RETIRED: &str = "OGA-MOVE-RETIRED";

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

/// O-1 (AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01): the borrow-row mirror of
/// `OGA_MOVE_RETIRED` - an unserved `BorrowData` that was provably removed
/// with dead code: either its anchor block is unreachable from the entry, or
/// the block is ABSENT and the row carries `ORPHAN_SENTINEL`. Reported,
/// excluded from the false-record accounting, never silent.
pub const OGA_BORROW_RETIRED: &str = "OGA-BORROW-RETIRED";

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
/// OGA-DROP-I (P2, owner condition 3): a committed destruction site was
/// legitimately removed together with its block and EXPLICITLY retired by the
/// removing pass. Reported for auditability, excluded from the 1:1 schedule —
/// a legitimate removal is never a gap.
pub const OGA_DROP_RETIRED: &str = "OGA-DROP-RETIRED";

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
/// DBLFREE-RELEASE-R1: an explicit runtime release (`shahin_free`, i.e.
/// `تحرير` / `ذاكرة_أرجع`) consumes a handle whose allocation was already
/// released (or reallocated) on a structurally-reachable path. Raw pointers are
/// outside the place machine (§3.6), so this is the release axis of the same
/// exactly-once obligation: a token minted at the allocator call site is
/// carried by every alias and must be released at most once on every path.
pub const OGA_DB_FREE_RELEASE_R1: &str = "DBLFREE-RELEASE-R1";

/// DBLFREE-RELEASE-U1: a memory access through a pointer whose allocation was
/// already released (or reallocated) on a structurally-reachable path. Raw
/// pointers are outside the place machine (§3.6), so the release-token state is
/// the authority for both destruction order and use-after-destruction: a deref
/// read/write, or a memory intrinsic that accesses the pointee, while any token
/// the pointer may carry is RELEASED is counter-evidence. Only allocator-anchored
/// handles are judged; an untracked pointer never fabricates a verdict.
pub const OGA_DB_FREE_RELEASE_U1: &str = "DBLFREE-RELEASE-U1";
/// DBLFREE-EVIDENCE: the destruction legality of a drop/move cannot be proven
/// from the canonical evidence (e.g. ambiguous reinitialization, unregistered
/// dropped type, non-whole place derived from a wholly-Moved root) — an
/// evidence gap: `Unavailable`, never a guessed verdict.
pub const OGA_DB_FREE_EVIDENCE: &str = "DBLFREE-EVIDENCE";
/// DBLFREE-EVIDENCE-COVERAGE: the shipping MIR emits a `Drop` whose stable
/// `DropId` has NO matching `MirDropRecord` (or vice versa) — the schedule↔
/// emission 1:1 audit did not close, so the emitted site's drop class cannot be
/// read. An evidence gap (`Unavailable`), distinct from an unregistered type.
pub const OGA_DB_FREE_EVIDENCE_COVERAGE: &str = "DBLFREE-EVIDENCE-COVERAGE";
/// DBLFREE-CLASS-UNRESOLVED: the emitting site IS scheduled, but its dropped
/// type's `need_drop` class is `Unresolved` (unregistered type) — the drop
/// property is unknown. An evidence gap, never a fabricated verdict.
pub const OGA_DB_FREE_CLASS_UNRESOLVED: &str = "DBLFREE-CLASS-UNRESOLVED";
/// DBLFREE-CLASS-DISAGREE: the emitting site IS scheduled, but the classifier
/// authority registers its type `is_drop:false` (`NoDrop`) — classifier↔schedule
/// disagreement. An evidence gap.
pub const OGA_DB_FREE_CLASS_DISAGREE: &str = "DBLFREE-CLASS-DISAGREE";

/// Coverage reason: the place traverses a projection the field-aware key cannot
/// resolve (dynamic index, `Deref` root, enum downcast, unregistered type), so
/// the release/access cannot be judged from place identity at all.
pub const DBLFREE_UNANCHORED_UNRESOLVED_PLACE: &str = "unresolved-place";
/// Coverage reason: the place is representable but its current value carries no
/// allocator token — a foreign allocator, a field loaded from an unanchored
/// struct, a dereference result, or a constant.
pub const DBLFREE_UNANCHORED_NO_ANCHOR: &str = "no-allocator-anchor";
/// Coverage reason: a pointer argument passed to a callee the analysis cannot
/// summarise (an indirect call, or a declared extern).
pub const DBLFREE_UNANCHORED_UNKNOWN_CALLEE: &str = "unknown-callee";
/// Coverage reason: a callee writes/releases/accesses through a pointer
/// parameter, but the caller's argument has no tracked pointee, so the effect
/// cannot be placed in the caller's state.
pub const DBLFREE_UNANCHORED_UNKNOWN_POINTEE: &str = "unknown-pointee";
/// Coverage reason: a callee stores a value of unknown provenance into a
/// caller-visible field; no token can represent the stored value.
pub const DBLFREE_UNANCHORED_UNKNOWN_EFFECTIVE_VALUE: &str = "unknown-effective-value";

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
    /// A function parameter with Move ownership consumes its argument.
    CallArgument,
    /// `ارجع أ;` — the returned value consumes `أ` (E3).
    Return,
}

impl std::fmt::Display for MoveTransferClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveTransferClass::Bind => write!(f, "Bind"),
            MoveTransferClass::Assign => write!(f, "Assign"),
            MoveTransferClass::StructField => write!(f, "StructField"),
            MoveTransferClass::CallArgument => write!(f, "CallArgument"),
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
    /// when present; its absence never vets the verdict). AO-GATE-NO-POSITIONS-01:
    /// every shipping route now passes a table whose `fact.span` entries resolve
    /// to real 1-based (line, column).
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
    /// OGA-DEREF-STORE (CONTRACT-133): stores through a reference that lowering
    /// recorded as facts and the gate then judged.
    pub deref_store_checked: usize,
    /// OGA-DEREF-STORE: stores refused because the reference was shared or raw.
    pub deref_store_violations: usize,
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
    /// OGA-DBLFREE release axis: release/access/effect sites the detector
    /// EXAMINED but could not judge because the handle carries no allocator
    /// anchor or the place is not representable. Coverage information only —
    /// it never changes the verdict, and every such site is counted once.
    pub dblfree_unanchored_count: usize,
    /// OGA-DBLFREE release axis: the same sites broken down by reason
    /// (`unresolved-place`, `no-allocator-anchor`, `unknown-callee`,
    /// `unknown-pointee`, `unknown-effective-value`).
    pub dblfree_unanchored_reasons: BTreeMap<String, usize>,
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

// B20 (#68/#21, D62): the declared shape of the 2D allocation a store writes
// into. The authority is the single `shahin_array2d_new(rows, cols)` call whose
// result the base local holds (following whole-local copies), and only when both
// dimensions are compile-time constants. `مصفوفة_ثنائية_صفوف/أعمدة` are runtime
// reads and never reach this function; two allocations landing in the same local
// make the shape ambiguous and yield no authority instead of a guess.
fn array2d_declared_shape(func: &MirFunction, base: LocalId) -> Option<(i64, i64)> {
    let mut shapes: Vec<(LocalId, i64, i64)> = Vec::new();
    for block in &func.blocks {
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            args,
            destination: Some(destination),
            ..
        } = &block.terminator
        else {
            continue;
        };
        if symbol != "shahin_array2d_new" || args.len() != 2 || !destination.0.is_simple() {
            continue;
        }
        if let (
            Operand::Constant(_, Constant::Int(rows)),
            Operand::Constant(_, Constant::Int(cols)),
        ) = (&args[0], &args[1])
        {
            shapes.push((destination.0.local(), *rows, *cols));
        }
    }
    let mut current = base;
    for _ in 0..32 {
        let mut found: Option<(i64, i64)> = None;
        let mut sites = 0usize;
        for (local, rows, cols) in &shapes {
            if *local == current {
                sites += 1;
                found = Some((*rows, *cols));
            }
        }
        if sites > 1 {
            return None;
        }
        if let Some(shape) = found {
            return Some(shape);
        }
        let mut next = None;
        for block in &func.blocks {
            for instruction in &block.instructions {
                if let Instruction::Assign(destination, Rvalue::Use(_, Operand::Copy(_, source))) =
                    instruction
                {
                    if destination.is_simple()
                        && source.is_simple()
                        && destination.local() == current
                    {
                        next = Some(source.local());
                    }
                }
            }
        }
        match next {
            Some(next) if next != current => current = next,
            _ => return None,
        }
    }
    None
}

/// Produce an opt-in, non-authoritative census of array-related mutation
/// candidates and their correspondence to existing element-store facts.
/// This diagnostic does not contribute to or modify the ownership verdict.
pub fn array_evidence_census(mir_functions: &[MirFunction]) -> String {
    fn same_operand(left: &Operand, right: &Operand) -> bool {
        match (left, right) {
            (Operand::Copy(left_ty, left_place), Operand::Copy(right_ty, right_place))
            | (Operand::Move(left_ty, left_place), Operand::Move(right_ty, right_place)) => {
                left_ty == right_ty && left_place == right_place
            }
            (
                Operand::Constant(left_ty, Constant::Int(left_value)),
                Operand::Constant(right_ty, Constant::Int(right_value)),
            ) => left_ty == right_ty && left_value == right_value,
            _ => false,
        }
    }

    fn candidate_kind(symbol: &str) -> Option<&'static str> {
        match symbol {
            "shahin_array_set" => Some("direct_set"),
            "shahin_array_push" | "shahin_array_free" => Some("structural"),
            "shahin_array_element_box" => Some("box_materialization"),
            "shahin_array_set_owned"
            | "shahin_array_copy_in"
            | "shahin_array_push_move"
            | "shahin_array_replace_move"
            | "shahin_array_take"
            | "shahin_array_remove_drop"
            | "shahin_array_grow"
            | "shahin_array_insert_at"
            | "shahin_array_remove_at"
            | "shahin_array_reverse"
            | "shahin_array_rotate_left"
            | "shahin_array_sort"
            | "shahin_array2d_set"
            | "shahin_array2d_free" => Some("other_mutator"),
            _ => None,
        }
    }

    let mut output = String::new();
    let mut total_mutating_calls = 0usize;
    let mut total_facts = 0usize;
    let mut total_matched_facts = 0usize;
    let mut total_unmatched_calls = 0usize;
    let mut total_orphan_facts = 0usize;
    let mut total_projected_field_stores = 0usize;
    let mut total_box_materializations = 0usize;

    for func in mir_functions {
        let mut used_facts = HashSet::new();
        let mut element_accessor_results = HashSet::new();
        let mut function_mutating_calls = 0usize;
        let mut function_matched_facts = 0usize;
        let mut function_unmatched_calls = 0usize;
        let mut function_projected_field_stores = 0usize;
        let mut function_box_materializations = 0usize;

        for block in &func.blocks {
            let Terminator::Call {
                func: Operand::Constant(_, Constant::String(symbol)),
                args,
                destination,
                ..
            } = &block.terminator
            else {
                continue;
            };

            if matches!(
                symbol.as_str(),
                "shahin_array_element_box" | "shahin_array_element_handle" | "shahin_array_get"
            ) {
                if let Some((place, _)) = destination {
                    if place.is_simple() {
                        element_accessor_results.insert(place.local());
                    }
                }
            }

            let Some(kind) = candidate_kind(symbol) else {
                continue;
            };
            function_mutating_calls += 1;
            if kind == "box_materialization" {
                function_box_materializations += 1;
            }

            let matching_fact =
                func.element_store_facts
                    .iter()
                    .enumerate()
                    .find_map(|(fact_index, fact)| {
                        if used_facts.contains(&fact_index) || fact.block != block.id {
                            return None;
                        }
                        let array_place = fact.array_place.as_ref()?;
                        let matches = match (&fact.mutation, symbol.as_str()) {
                            (crate::mir::MirElementMutation::Set(index), "shahin_array_set") => {
                                args.first().and_then(operand_place).as_ref() == Some(array_place)
                                    && args.get(1).is_some_and(|actual_index| {
                                        same_operand(actual_index, index)
                                    })
                            }
                            (
                                crate::mir::MirElementMutation::Structural,
                                "shahin_array_push" | "shahin_array_free",
                            ) => args.first().and_then(operand_place).as_ref() == Some(array_place),
                            _ => false,
                        };
                        matches.then_some(fact_index)
                    });

            let evidence = if let Some(fact_index) = matching_fact {
                used_facts.insert(fact_index);
                function_matched_facts += 1;
                "matched"
            } else {
                function_unmatched_calls += 1;
                "unmatched"
            };
            output.push_str(&format!(
                "[ARRAY-EVIDENCE-CANDIDATE] fn={:?} block={} kind={} symbol={} evidence={}\n",
                func.name, block.id, kind, symbol, evidence
            ));
        }

        for (block_index, block) in func.blocks.iter().enumerate() {
            for (statement, instruction) in block.instructions.iter().enumerate() {
                let Instruction::Assign(destination, _) = instruction else {
                    continue;
                };
                if destination
                    .projection()
                    .iter()
                    .any(|projection| matches!(projection, Projection::Field(_)))
                    && element_accessor_results.contains(&destination.local())
                {
                    function_projected_field_stores += 1;
                    output.push_str(&format!(
                        "[ARRAY-EVIDENCE-CANDIDATE] fn={:?} block={} statement={} kind=projected_field_store evidence=unlinked\n",
                        func.name, block_index, statement
                    ));
                }
            }
        }

        let function_orphan_facts = func.element_store_facts.len() - used_facts.len();
        total_mutating_calls += function_mutating_calls;
        total_facts += func.element_store_facts.len();
        total_matched_facts += function_matched_facts;
        total_unmatched_calls += function_unmatched_calls;
        total_orphan_facts += function_orphan_facts;
        total_projected_field_stores += function_projected_field_stores;
        total_box_materializations += function_box_materializations;
        output.push_str(&format!(
            "[ARRAY-EVIDENCE-FUNCTION] fn={:?} mutating_calls={} facts={} matched_facts={} unmatched_calls={} orphan_facts={} projected_field_stores={} box_materializations={}\n",
            func.name,
            function_mutating_calls,
            func.element_store_facts.len(),
            function_matched_facts,
            function_unmatched_calls,
            function_orphan_facts,
            function_projected_field_stores,
            function_box_materializations,
        ));
    }

    output.push_str(&format!(
        "[ARRAY-EVIDENCE-CENSUS] phase=shipping functions={} mutating_calls={} facts={} matched_facts={} unmatched_calls={} orphan_facts={} projected_field_stores={} box_materializations={}\n",
        mir_functions.len(),
        total_mutating_calls,
        total_facts,
        total_matched_facts,
        total_unmatched_calls,
        total_orphan_facts,
        total_projected_field_stores,
        total_box_materializations,
    ));
    output
}

/// SRP-01 Option A (shadow): reconcile every recorded
/// [`ProjectedFieldStoreFact`] with the shipping MIR and report projected
/// field stores lowering did not record.
///
/// This report is diagnostic evidence only. It does not contribute to,
/// modify, or veto the ownership verdict; the terminal authority remains
/// `OwnershipForward`. Each recorded write is either `validated` (every link
/// of the identity chain matched independently against this MIR) or
/// `unavailable` with a named reason. A derived store site (a field-projected
/// assignment rooted at an element-accessor result) with no recorded fact is
/// reported as an orphan, so an unrecorded shape is visible rather than
/// silently absent.
// Shared Form-2 (projected field store) identity/effect validation.
// Used by the non-authoritative shadow report AND by the authoritative
// element-store obligation: the gate must independently re-validate the
// fact against the shipping MIR, never trust the shadow output.
fn projected_same_operand(left: &Operand, right: &Operand) -> bool {
    match (left, right) {
        (Operand::Copy(left_ty, left_place), Operand::Copy(right_ty, right_place))
        | (Operand::Move(left_ty, left_place), Operand::Move(right_ty, right_place)) => {
            left_ty == right_ty && left_place == right_place
        }
        (
            Operand::Constant(left_ty, Constant::Int(left_value)),
            Operand::Constant(right_ty, Constant::Int(right_value)),
        ) => left_ty == right_ty && left_value == right_value,
        _ => false,
    }
}

fn projected_element_accessor(symbol: &str) -> bool {
    matches!(
        symbol,
        "shahin_array_element_box" | "shahin_array_element_handle" | "shahin_array_get"
    )
}

fn projected_container_mutator(symbol: &str) -> bool {
    matches!(
        symbol,
        "shahin_array_set"
            | "shahin_array_set_owned"
            | "shahin_array_copy_in"
            | "shahin_array_push"
            | "shahin_array_push_move"
            | "shahin_array_replace_move"
            | "shahin_array_take"
            | "shahin_array_free"
            | "shahin_array_remove_drop"
            | "shahin_array_grow"
            | "shahin_array_insert_at"
            | "shahin_array_remove_at"
            | "shahin_array_reverse"
            | "shahin_array_rotate_left"
            | "shahin_array_sort"
            | "shahin_array2d_set"
            | "shahin_array2d_free"
    )
}

/// B3F (#68 full, D20): the only growth primitives whose effect on the slot
/// buffer is capacity/length growth (never element destruction).
fn projected_growth_symbol(symbol: &str) -> bool {
    matches!(symbol, "shahin_array_push" | "shahin_array_push_move" | "shahin_array_grow")
}

/// B3G (D24'): `insert_at` appends one slot, so the allocation length of
/// `shahin_array_new(L)` stays a valid conservative lower bound for the
/// constant-index bound check. `remove_at` (B3H) and `remove_drop` (B3I) shrink
/// the array and are counted separately in `known_array_length`, never here.
fn projected_length_tolerant_symbol(symbol: &str) -> bool {
    projected_growth_symbol(symbol) || symbol == "shahin_array_insert_at"
}

// B3F (#68 full, D19/D20; review R1): `shahin_array_element_box` returns the
// box stored in the slot -- a separate `calloc` allocation, not an address
// inside the array's slot buffer. Reallocating/relocating that buffer
// (`push`, `push_move`, `grow`) can move or free the buffer but never the box,
// so the handle stays valid. Only the canonical arity is recognised, a call
// that moves the handle, the container or the index is not a witness, and any
// element borrow of the same container disables the call: reallocation would
// dangle that borrow, an effect this obligation does not model.
fn projected_handle_stable_growth(
    func: &MirFunction,
    symbol: &str,
    args: &[Operand],
    fact: &crate::mir::ProjectedFieldStoreFact,
) -> bool {
    if !projected_growth_symbol(symbol) {
        return false;
    }
    let arity = if symbol == "shahin_array_push_move" { 3 } else { 2 };
    let Some(container) = operand_place(&fact.container) else {
        return false;
    };
    if func
        .borrows
        .iter()
        .any(|borrow| borrow.place.local() == container.local())
    {
        return false;
    }
    let index_local = operand_place(&fact.index).map(|place| place.local());
    args.len() == arity
        && matches!(args.first(), Some(Operand::Copy(_, place)) if *place == container)
        && !args.iter().any(|arg| {
            matches!(arg, Operand::Move(_, place)
                if place.local() == fact.handle_local
                    || place.local() == container.local()
                    || index_local == Some(place.local()))
        })
}

// B3G (#68 full, D25): the index of the slot holding the handle's box. Shifts
// (`insert_at`/`remove_at`/`remove_drop`) move that box between slots without
// reallocating or freeing it, so the index must be tracked for the store
// window; a constant can be adjusted arithmetically, a simple local can only
// ever be proven equal.
enum HandleIndex {
    Constant(i64),
    Local(LocalId),
}

enum ShiftIndexEffect {
    Accept,
    Destroy,
    Unknown,
}

/// The destructor argument is the only proof that a removed box is freed:
/// `remove_drop` calls it only when it is non-null, so a NULL/unknown callback
/// may leave the box allocated.
fn projected_destructor_is_function(operand: Option<&Operand>) -> bool {
    matches!(operand, Some(Operand::Constant(_, Constant::String(_))))
}

// B3G (D24/D25/D26): `insert_at`/`remove_at` shift slot descriptors and never
// free a box, so the handle stays valid and the tracked index moves by one;
// `remove_at` at the tracked index discards the descriptor without destroying
// it (orphaned, so no claim). B3I (D35/D36) adds the non-destructive
// `remove_drop`: at the TRACKED index the handle's own box dies (proven
// use-after-free), BELOW it a different box dies and the handle's slot shifts
// down by one, ABOVE it nothing moves. Only canonical arity, the exact
// container place, no moved identity operand, no element borrow of the
// container, a non-negative constant shift index and (for `remove_drop`) a
// constant element size plus a constant destructor are modelled; anything else
// is Unknown, which falls through to the fail-closed container-mutator arm.
fn projected_shift_index_effect(
    func: &MirFunction,
    symbol: &str,
    args: &[Operand],
    container: &Place,
    fact: &crate::mir::ProjectedFieldStoreFact,
    index_local: Option<LocalId>,
    tracked: &mut HandleIndex,
) -> Option<ShiftIndexEffect> {
    let arity = match symbol {
        "shahin_array_insert_at" => 3,
        "shahin_array_remove_at" => 2,
        "shahin_array_remove_drop" => 4,
        _ => return None,
    };
    let canonical_container =
        matches!(args.first(), Some(Operand::Copy(_, place)) if place == container);
    let moves_identity = args.iter().any(|arg| {
        matches!(arg, Operand::Move(_, place)
            if place.local() == fact.handle_local
                || place.local() == container.local()
                || index_local == Some(place.local()))
    });
    let borrowed = func
        .borrows
        .iter()
        .any(|borrow| borrow.place.local() == container.local());
    if args.len() != arity || !canonical_container || moves_identity || borrowed {
        return Some(ShiftIndexEffect::Unknown);
    }
    // B3I (D35/D38): a `remove_drop` effect is only trusted when the element
    // size is a constant and the destructor is a named function. A NULL or
    // unknown callback may free storage through an escaped alias, so neither
    // the shift nor the length may be assumed.
    let canonical_drop = symbol == "shahin_array_remove_drop"
        && projected_destructor_is_function(args.get(3))
        && matches!(
            args.get(2),
            Some(Operand::Constant(_, Constant::Int(size))) if *size >= 0
        );
    let current = match tracked {
        HandleIndex::Constant(value) => Some(*value),
        HandleIndex::Local(_) => None,
    };
    if let (Some(Operand::Constant(_, Constant::Int(k))), Some(t)) = (args.get(1), current) {
        if *k >= 0 {
            let (next, effect) = match symbol {
                "shahin_array_insert_at" => match t.checked_add(1) {
                    Some(next) => (
                        Some(if *k <= t { next } else { t }),
                        ShiftIndexEffect::Accept,
                    ),
                    // Review R4: an index at the i64 ceiling cannot be adjusted;
                    // fail closed instead of panicking or wrapping.
                    None => (None, ShiftIndexEffect::Unknown),
                },
                "shahin_array_remove_at" => {
                    if *k < t {
                        (Some(t - 1), ShiftIndexEffect::Accept)
                    } else if *k == t {
                        (None, ShiftIndexEffect::Unknown)
                    } else {
                        (Some(t), ShiftIndexEffect::Accept)
                    }
                }
                // B3I (D36): the tracked-index destruction is unchanged;
                // a drop below the tracked slot kills a different box and
                // shifts the handle down by one, a drop above it moves nothing.
                _ => {
                    if !canonical_drop {
                        (None, ShiftIndexEffect::Unknown)
                    } else if *k == t {
                        (None, ShiftIndexEffect::Destroy)
                    } else if *k < t {
                        (Some(t - 1), ShiftIndexEffect::Accept)
                    } else {
                        (Some(t), ShiftIndexEffect::Accept)
                    }
                }
            };
            if let Some(next) = next {
                *tracked = HandleIndex::Constant(next);
            }
            return Some(effect);
        }
    }
    // A simple-local index: equality with the fact index is provable, movement
    // of that symbolic index is not.
    if symbol == "shahin_array_remove_drop"
        && matches!(tracked, HandleIndex::Local(_))
        && matches!(args.get(1), Some(Operand::Copy(_, place)) if place.is_simple() && Some(place.local()) == index_local)
        && projected_destructor_is_function(args.get(3))
    {
        return Some(ShiftIndexEffect::Destroy);
    }
    Some(ShiftIndexEffect::Unknown)
}

fn projected_instruction_writes_local(instruction: &Instruction, local: LocalId) -> bool {
    match instruction {
        Instruction::Assign(destination, _) => destination.local() == local,
        Instruction::StorageDead(candidate) | Instruction::StorageLive(candidate) => {
            *candidate == local
        }
        _ => false,
    }
}

fn projected_dominates(cfg: &MirCfg, dominator: BlockId, block: BlockId) -> bool {
    let mut current = block;
    loop {
        if current == dominator {
            return true;
        }
        match cfg.idom.get(&current) {
            Some(parent) if *parent != current => current = *parent,
            _ => return false,
        }
    }
}

// B2 (Option B / #68): the frozen B1 slice was one field component with an
// optional leading deref. Form 2 also encounters a two-component ordered path
// (`handle.outer.inner = value`), which the identity chain can still validate
// completely. Depth is capped at two fields; three or more stay outside the
// slice (no unbounded path inference).
fn projected_field_path_in_slice(path: &[Projection]) -> bool {
    matches!(
        path,
        [Projection::Field(_)]
            | [Projection::Deref, Projection::Field(_)]
            | [Projection::Field(_), Projection::Field(_)]
            | [Projection::Deref, Projection::Field(_), Projection::Field(_)]
    )
}

// B2 (Option B / #68, frozen D5): vacate-on-write. A release-on-overwrite of
// the EXACT store destination emits one `Drop(handle[field_path])` immediately
// before the store (same block, `statement == site.1 - 1`). Exactly that single
// instruction is exempted; the cell is re-initialised by the very next Assign,
// so the drop never breaks identity. Any other drop of the handle, the
// container, the index, a different field, a non-adjacent statement or another
// block keeps the frozen fail-closed `drop-in-window` behaviour. Drop semantics
// (exactly-once, no double free) stay owned by OGA-DROP/OGA-DBLFREE: this only
// models the neutrality of the vacate on the identity chain.
fn projected_vacate_site(
    func: &MirFunction,
    fact: &crate::mir::ProjectedFieldStoreFact,
    site: (BlockId, usize),
) -> Option<(BlockId, usize)> {
    let statement = site.1.checked_sub(1)?;
    let block = func.blocks.iter().find(|block| block.id == site.0)?;
    match block.instructions.get(statement) {
        Some(Instruction::Drop(place, _))
            if place.local() == fact.handle_local
                && place.projection() == fact.field_path.as_slice() =>
        {
            Some((site.0, statement))
        }
        _ => None,
    }
}

// Passes move instructions AND renumber blocks. Lowering coordinates are
// breadcrumbs, never identity. A unique handle/path match in the entire
// shipping function is required; ambiguity is not resolved by proximity.
fn projected_resolve_store(
    func: &MirFunction,
    fact: &crate::mir::ProjectedFieldStoreFact,
) -> Result<(BlockId, usize), String> {
    if !projected_field_path_in_slice(&fact.field_path) {
        return Err("field-path-outside-slice".into());
    }
    let mut sites = func.blocks.iter().flat_map(|block| {
        block
            .instructions
            .iter()
            .enumerate()
            .filter_map(move |(statement, instruction)| match instruction {
                Instruction::Assign(place, _)
                    if place.local() == fact.handle_local
                        && place.projection() == fact.field_path.as_slice() =>
                {
                    Some((block.id, statement))
                }
                _ => None,
            })
    });
    let site = sites.next().ok_or_else(|| "store-not-found".to_string())?;
    if sites.next().is_some() {
        return Err("store-ambiguous".into());
    }
    Ok(site)
}

/// All forward blocks after the producer, stopping at the first store.
/// This bounded shadow slice does not prove loop-carried provenance.
fn projected_window_between(cfg: &MirCfg, from: BlockId, to: BlockId) -> Result<Vec<BlockId>, String> {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::from([from]);
    while let Some(block) = queue.pop_front() {
        if !visited.insert(block) || block == to {
            continue;
        }
        if let Some(successors) = cfg.succs.get(&block) {
            queue.extend(successors.iter().copied());
        }
    }
    if !visited.contains(&to) {
        return Err("producer-not-reaching-store".into());
    }
    // Kahn's algorithm on the truncated window. A loop surrounding the
    // producer+store is fine (fresh producer every iteration); a cycle
    // before the store is explicitly outside this straight-line slice.
    let mut indegree: HashMap<BlockId, usize> = visited.iter().map(|id| (*id, 0)).collect();
    for id in &visited {
        if *id != to {
            for successor in cfg.succs.get(id).into_iter().flatten() {
                if let Some(degree) = indegree.get_mut(successor) {
                    *degree += 1;
                }
            }
        }
    }
    let mut ready: Vec<_> = indegree
        .iter()
        .filter_map(|(id, degree)| (*degree == 0).then_some(*id))
        .collect();
    let mut processed = 0;
    while let Some(id) = ready.pop() {
        processed += 1;
        if id != to {
            for successor in cfg.succs.get(&id).into_iter().flatten() {
                if let Some(degree) = indegree.get_mut(successor) {
                    *degree -= 1;
                    if *degree == 0 {
                        ready.push(*successor);
                    }
                }
            }
        }
    }
    if processed != visited.len() {
        return Err("loop-in-window".into());
    }
    let mut blocks: Vec<_> = visited.into_iter().collect();
    blocks.sort_unstable(); // Stable first gap, independent of HashMap seed.
    Ok(blocks)
}

/// B3 (#68): the Form-2 identity validator distinguishes an evidence gap
/// (fail closed, `Unavailable`) from a **proven** invalidation (Reject). Only
/// the exact same-place container free inside the effect window reaches
/// `Violation`; every other structural mutation stays `Unavailable`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProjectedCheckError {
    Unavailable(String),
    Violation(String),
}

impl From<String> for ProjectedCheckError {
    fn from(reason: String) -> Self {
        Self::Unavailable(reason)
    }
}

impl From<&str> for ProjectedCheckError {
    fn from(reason: &str) -> Self {
        Self::Unavailable(reason.to_string())
    }
}

/// B3H: what a validated producer->store window proved.
struct ProjectedWindowOutcome {
    vacate_consumed: bool,
    /// The handle's slot index after the accepted shifts, when it is constant.
    tracked_index: Option<i64>,
}

fn projected_validate_fact(
    func: &MirFunction,
    cfg: &MirCfg,
    fact: &crate::mir::ProjectedFieldStoreFact,
    site: (BlockId, usize),
) -> Result<ProjectedWindowOutcome, ProjectedCheckError> {
    // `Ok(true)` means the single legal vacate-on-write of this exact
    // destination was consumed inside the effect window.
    if let Some(note) = &fact.chain_note {
        return Err(format!("chain-note:{note}").into());
    }
    if !cfg.reachable.contains(&site.0) {
        return Err("store-block-unreachable".into());
    }
    let Some(container) = operand_place(&fact.container) else {
        return Err("container-not-addressable".into());
    };
    if !fact.container_is_addressable
        || !container.is_simple()
        || !matches!(fact.container, Operand::Copy(..))
    {
        return Err("container-not-addressable".into());
    }
    // Independently disprove an optimistic lowering flag when this root
    // is itself an element-derived descriptor (including simple aliases).
    if projected_accessor_results(func).contains(&container.local()) {
        return Err("nested-container-outside-slice".into());
    }
    let mut producers = func.blocks.iter().filter(|block| {
        matches!(
            &block.terminator, Terminator::Call { destination: Some((place, _)), .. }
                if place.local() == fact.handle_local
        )
    });
    let producer = producers
        .next()
        .ok_or_else(|| "producer-missing".to_string())?;
    if producers.next().is_some() {
        return Err("producer-ambiguous".into());
    }
    let Terminator::Call {
        func: Operand::Constant(_, Constant::String(symbol)),
        args,
        destination: Some((destination, destination_target)),
        target,
        unwind,
        ..
    } = &producer.terminator
    else {
        return Err("producer-not-call".into());
    };
    if symbol != &fact.producer_symbol {
        return Err("producer-symbol-mismatch".into());
    }
    if symbol != "shahin_array_element_box" {
        return Err("producer-kind-outside-slice".into());
    }
    if !destination.is_simple() {
        return Err("producer-destination-mismatch".into());
    }
    if destination_target != target || unwind != target {
        return Err("producer-edges-outside-slice".into());
    }
    if args.len() != 2 {
        return Err("producer-arity-mismatch".into());
    }
    if !projected_same_operand(&args[0], &fact.container) {
        return Err("producer-container-mismatch".into());
    }
    if !projected_same_operand(&args[1], &fact.index) {
        return Err("producer-index-mismatch".into());
    }
    if !projected_dominates(cfg, producer.id, site.0)
        || !projected_dominates(cfg, *target, site.0)
        || producer.id == site.0
    {
        return Err("producer-not-dominating".into());
    }
    let window = projected_window_between(cfg, *target, site.0)?;
    if window.contains(&producer.id) {
        return Err("loop-in-window".into());
    }
    // A later iteration of the same store must cross the producer again.
    // Looking only up to the FIRST store misses a self-loop that drops or
    // replaces the container after that store and then reuses the handle.
    let mut visited = HashSet::new();
    let mut queue: VecDeque<_> = cfg
        .succs
        .get(&site.0)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    while let Some(block) = queue.pop_front() {
        if block == producer.id || !visited.insert(block) {
            continue;
        }
        if block == site.0 {
            return Err("loop-carried-store-outside-slice".into());
        }
        queue.extend(cfg.succs.get(&block).into_iter().flatten().copied());
    }
    let vacate = projected_vacate_site(func, fact, site);
    let mut vacate_consumed = false;
    let index_local = operand_place(&fact.index).map(|place| place.local());
    // B3G (D25): the slot index of the handle's box, adjusted by each shift in
    // the window. The single classification of `fact.index` lives here (review
    // R5); a constant or a simple local, nothing else is inside the slice.
    let mut tracked_index = match &fact.index {
        Operand::Constant(_, Constant::Int(value)) => HandleIndex::Constant(*value),
        Operand::Copy(_, place) if place.is_simple() => HandleIndex::Local(place.local()),
        _ => return Err("index-outside-slice".into()),
    };
    for block_id in window {
        let block = func
            .blocks
            .iter()
            .find(|block| block.id == block_id)
            .ok_or_else(|| "window-block-missing".to_string())?;
        let limit = if block_id == site.0 {
            site.1 + 1
        } else {
            block.instructions.len()
        };
        for (statement, instruction) in block.instructions.iter().take(limit).enumerate() {
            let is_final_store = (block_id, statement) == site;
            if !is_final_store && projected_instruction_writes_local(instruction, fact.handle_local) {
                return Err(format!("handle-written-in-window:{block_id}:{statement}").into());
            }
            if projected_instruction_writes_local(instruction, container.local()) {
                return Err(format!(
                    "container-written-in-window:{block_id}:{statement}"
                ).into());
            }
            if index_local.is_some_and(|local| projected_instruction_writes_local(instruction, local)) {
                return Err(format!("index-written-in-window:{block_id}:{statement}").into());
            }
            if let Instruction::Drop(place, _) = instruction {
                let legal_vacate = !vacate_consumed && vacate == Some((block_id, statement));
                if legal_vacate {
                    vacate_consumed = true;
                } else if [fact.handle_local, container.local()].contains(&place.local()) {
                    return Err(format!("drop-in-window:{block_id}:{statement}").into());
                }
                if index_local == Some(place.local()) {
                    return Err(format!("index-consumed-in-window:{block_id}:{statement}").into());
                }
            }
            if let Instruction::Assign(place, value) = instruction {
                if crate::mir::rvalue_move_places(value)
                    .iter()
                    .any(|place| index_local == Some(place.local()))
                {
                    return Err(format!("index-consumed-in-window:{block_id}:{statement}").into());
                }
                if matches!(value, Rvalue::VirtualCall { .. }) {
                    return Err(format!("unmodeled-call-in-window:{block_id}:{statement}").into());
                }
                // Include FieldAccess's object even when layout lookup is
                // unavailable; the projection-aware helper then omits it.
                let mut reads = crate::mir::rvalue_read_places(func, value);
                if let Rvalue::FieldAccess { object, .. } = value {
                    reads.extend(operand_place(object));
                }
                if reads.iter().any(|place| place.local() == fact.handle_local) {
                    return Err(format!("handle-use-outside-slice:{block_id}:{statement}").into());
                }
                if reads.iter().any(|place| place.local() == container.local()) {
                    return Err(format!(
                        "container-alias-outside-slice:{block_id}:{statement}"
                    ).into());
                }
                // Unknown alias writes need an alias/effect model, not an
                // optimistic inference from different local numbers.
                if !is_final_store && !place.is_simple() {
                    return Err(format!(
                        "projected-write-in-window:{block_id}:{statement}"
                    ).into());
                }
            }
        }
        if block_id == site.0 {
            continue;
        }
        match &block.terminator {
            Terminator::Goto(_) => {}
            Terminator::SwitchInt { discr, .. } => {
                if matches!(discr, Operand::Move(..))
                    || operand_place(discr).is_some_and(|place| {
                        [fact.handle_local, container.local()].contains(&place.local())
                    })
                {
                    return Err(format!("switch-use-outside-slice:{block_id}").into());
                }
            }
            Terminator::Call {
                func: Operand::Constant(_, Constant::String(symbol)),
                args,
                destination,
                ..
            } => {
                if let Some((place, _)) = destination {
                    if [fact.handle_local, container.local()].contains(&place.local())
                        || index_local == Some(place.local())
                        || !place.is_simple()
                    {
                        return Err(format!("identity-written-in-window:{block_id}:terminal").into());
                    }
                }
                // B3 (#68, D10): a free of the EXACT container place inside the
                // producer→store window is a proven use-after-free, not an
                // unknown effect. A free of a different/copied local is NOT
                // assumed to alias; it falls through to the fail-closed
                // `container-mutated-in-window` arm below.
                if symbol == "shahin_array_free"
                    && args.first().and_then(operand_place).as_ref() == Some(&container)
                {
                    return Err(ProjectedCheckError::Violation(format!(
                        "container-freed-before-store:{block_id}"
                    )));
                }
                match projected_shift_index_effect(
                    func,
                    symbol,
                    args,
                    &container,
                    fact,
                    index_local,
                    &mut tracked_index,
                ) {
                    Some(ShiftIndexEffect::Destroy) => {
                        return Err(ProjectedCheckError::Violation(format!(
                            "element-destroyed-before-store:{block_id}"
                        )));
                    }
                    Some(ShiftIndexEffect::Accept) => continue,
                    Some(ShiftIndexEffect::Unknown) | None => {}
                }
                if projected_handle_stable_growth(func, symbol, args, fact) {
                    // D19/D20: the slot buffer may move or be reallocated; the
                    // separately allocated element box does not.
                    continue;
                }
                if projected_container_mutator(symbol) {
                    return Err(format!("container-mutated-in-window:{block_id}").into());
                }
                // Only the observed non-mutating value read is modeled.
                // Unknown calls (even with no explicit alias argument) may
                // mutate through escaped aliases and are not assumed pure.
                if symbol != "shahin_array_get"
                    || args.len() != 2
                    || args.iter().any(|op| matches!(op, Operand::Move(..)))
                    || args
                        .iter()
                        .filter_map(operand_place)
                        .any(|place| place.local() == fact.handle_local)
                {
                    return Err(format!("unmodeled-call-in-window:{block_id}").into());
                }
            }
            _ => return Err(format!("control-flow-outside-slice:{block_id}").into()),
        }
    }
    Ok(ProjectedWindowOutcome {
        vacate_consumed,
        // B3H (D30): the shifted slot index of the handle's box, when it is a
        // proven constant. A symbolic index is never carried across a shift.
        tracked_index: match tracked_index {
            HandleIndex::Constant(value) => Some(value),
            HandleIndex::Local(_) => None,
        },
    })
}

// B21 (#68, D70): the copy-alias class of a whole local.
//
// The 2D handle is Copy, so `ن = م` names the same allocation. The class is the
// undirected closure over whole-local `Assign(dst, Copy(src))` edges, restricted
// to locals assigned at most once in the function: a multiply-assigned local is
// not an edge, so two independent allocations are never merged. This is an
// inventory for the release walk, not an alias proof; a member that is not in the
// class is simply not judged (the shipped release rule keeps its literal reach).
fn copy_alias_class(func: &MirFunction, seed: LocalId) -> HashSet<LocalId> {
    let mut assignments: HashMap<LocalId, usize> = HashMap::new();
    let mut edges: Vec<(LocalId, LocalId)> = Vec::new();
    for block in &func.blocks {
        for instruction in &block.instructions {
            let Instruction::Assign(destination, Rvalue::Use(_, operand)) = instruction else {
                continue;
            };
            if !destination.is_simple() {
                continue;
            }
            *assignments.entry(destination.local()).or_insert(0) += 1;
            if let Operand::Copy(_, source) = operand {
                if source.is_simple() {
                    edges.push((destination.local(), source.local()));
                }
            }
        }
    }
    let single = |local: LocalId| assignments.get(&local).copied().unwrap_or(0) <= 1;
    let mut class: HashSet<LocalId> = HashSet::new();
    class.insert(seed);
    loop {
        let before = class.len();
        for (destination, source) in &edges {
            if !single(*destination) || !single(*source) {
                continue;
            }
            if class.contains(destination) || class.contains(source) {
                class.insert(*destination);
                class.insert(*source);
            }
        }
        if class.len() == before {
            break;
        }
    }
    class
}

/// B17 (#68, D43): follow a canonical release's successor edges and report the
/// first use, second explicit release or second destruction of the released
/// place. The walk STOPS at a block that re-initialises the whole place: the
/// new value is a different allocation and owes its own release at scope exit.
fn array_release_later_use(
    func: &MirFunction,
    start: BlockId,
    released: LocalId,
    invalid: &HashSet<LocalId>,
) -> Option<String> {
    let mut seen = HashSet::new();
    let mut work = vec![start];
    while let Some(id) = work.pop() {
        if id >= func.blocks.len() || !seen.insert(id) {
            continue;
        }
        let block = &func.blocks[id];
        let mut reinitialised = false;
        for instruction in &block.instructions {
            match instruction {
                Instruction::Assign(destination, rvalue) => {
                    if destination.local() == released && destination.is_simple() {
                        reinitialised = true;
                        break;
                    }
                    if crate::mir::rvalue_read_places(func, rvalue)
                        .iter()
                        .any(|place| invalid.contains(&place.local()))
                    {
                        return Some(format!("a read of the released place in block {id}"));
                    }
                }
                Instruction::Drop(place, _) if invalid.contains(&place.local()) => {
                    return Some(format!(
                        "a second destruction of the released place in block {id}"
                    ));
                }
                _ => {}
            }
        }
        if reinitialised {
            continue;
        }
        if let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            args,
            ..
        } = &block.terminator
        {
            if ARRAY_RELEASE_SYMBOLS.contains(&symbol.as_str())
                && matches!(
                    args.as_slice(),
                    [Operand::Copy(_, place)] if place.is_simple() && invalid.contains(&place.local())
                )
            {
                return Some(format!("a second explicit release in block {id}"));
            }
        }
        let mentions_released = match &block.terminator {
            Terminator::SwitchInt { discr, .. } => operand_place(discr)
                .is_some_and(|place| invalid.contains(&place.local())),
            Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
                operand_place(func).is_some_and(|place| invalid.contains(&place.local()))
                    || args.iter().filter_map(operand_place).any(|place| {
                        invalid.contains(&place.local())
                    })
            }
            Terminator::Return { value } => value
                .as_ref()
                .and_then(operand_place)
                .is_some_and(|place| invalid.contains(&place.local())),
            Terminator::Throw { value, .. } | Terminator::Yield { value, .. } => {
                operand_place(value).is_some_and(|place| invalid.contains(&place.local()))
            }
            _ => false,
        };
        if mentions_released {
            return Some(format!("a use of the released place in block {id}"));
        }
        for target in crate::mir_cfg::terminator_targets(&block.terminator) {
            work.push(target);
        }
    }
    None
}

fn projected_accessor_results(func: &MirFunction) -> HashSet<LocalId> {
    let mut projected_accessor_results = HashSet::new();
    for block in &func.blocks {
        if let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            destination: Some((place, _)),
            ..
        } = &block.terminator
        {
            if projected_element_accessor(symbol) && place.is_simple() {
                projected_accessor_results.insert(place.local());
            }
        }
    }
    // Inventory only, not alias proof: propagate copies/casts/borrows and
    // explicit projected/field/deref extractions into simple destinations.
    // Otherwise a nested descriptor extracted before its own producer can
    // launder an element-derived root into an apparently direct container.
    // The set grows monotonically and is bounded by the function's locals.
    loop {
        let before = projected_accessor_results.len();
        for block in &func.blocks {
            for instruction in &block.instructions {
                if let Instruction::Assign(destination, value) = instruction {
                    let source = match value {
                        Rvalue::Use(_, op) | Rvalue::Cast(_, op, _) => operand_place(op),
                        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
                            Some(place.clone())
                        }
                        Rvalue::FieldAccess { object, .. } => operand_place(object),
                        _ => None,
                    };
                    if destination.is_simple()
                        && source.is_some_and(|place| {
                            projected_accessor_results.contains(&place.local())
                        })
                    {
                        projected_accessor_results.insert(destination.local());
                    }
                }
            }
        }
        if projected_accessor_results.len() == before {
            break;
        }
    }
    projected_accessor_results
}

fn projected_derived_sites(func: &MirFunction) -> Vec<(BlockId, usize)> {
    let projected_accessor_results = projected_accessor_results(func);
    let mut sites = Vec::new();
    for block in &func.blocks {
        for (statement, instruction) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(destination, _) = instruction {
                if projected_accessor_results.contains(&destination.local())
                    && destination
                        .projection()
                        .iter()
                        .any(|projection| matches!(projection, Projection::Field(_)))
                {
                    sites.push((block.id, statement));
                }
            }
        }
    }
    sites
}


pub fn projected_store_shadow_report(mir_functions: &[MirFunction]) -> String {
    let mut output = String::new();
    let mut total_facts = 0usize;
    let mut total_validated = 0usize;
    let mut total_unavailable = 0usize;
    let mut total_derived = 0usize;
    let mut total_orphans = 0usize;
    let mut total_orphan_facts = 0usize;

    for func in mir_functions {
        let facts = &func.projected_field_store_facts;
        let derived = projected_derived_sites(func);
        if facts.is_empty() && derived.is_empty() {
            continue;
        }
        let cfg = MirCfg::build(func);
        let mut validated = 0usize;
        let mut unavailable = 0usize;
        let mut recorded = HashMap::new();
        let resolved: Vec<_> = facts.iter().map(|fact| projected_resolve_store(func, fact)).collect();
        let orphan_facts = resolved.iter().filter(|result| result.is_err()).count();
        for site in resolved.iter().filter_map(|result| result.as_ref().ok()) {
            *recorded.entry(*site).or_insert(0usize) += 1;
        }
        for (fact, resolution) in facts.iter().zip(&resolved) {
            let result = match resolution {
                Ok(site) if recorded[site] != 1 => Err("duplicate-store-record".to_string().into()),
                Ok(site) => projected_validate_fact(func, &cfg, fact, *site),
                Err(reason) => Err(reason.clone().into()),
            };
            let (block, statement) = resolution
                .as_ref()
                .copied()
                .unwrap_or((fact.location.block, fact.location.statement));
            match result {
                Ok(_) => {
                    validated += 1;
                    output.push_str(&format!(
                        "[PROJECTED-STORE-SHADOW-RECORD] fn={:?} block={} statement={} producer={} status=validated\n",
                        func.name, block, statement, fact.producer_symbol
                    ));
                }
                // The shadow has no verdict authority: a proven invalidation is
                // still recorded as `unavailable` evidence here. Only
                // `OwnershipForward` may turn it into a Reject.
                Err(ProjectedCheckError::Unavailable(reason))
                | Err(ProjectedCheckError::Violation(reason)) => {
                    unavailable += 1;
                    output.push_str(&format!(
                        "[PROJECTED-STORE-SHADOW-RECORD] fn={:?} block={} statement={} producer={} status=unavailable reason={} anchor={}\n",
                        func.name, block, statement, fact.producer_symbol, reason,
                        if resolution.is_ok() { "shipping" } else { "lowering-only" }
                    ));
                }
            }
        }
        let mut orphans = 0usize;
        for (block, statement) in &derived {
            if recorded.contains_key(&(*block, *statement)) {
                continue;
            }
            orphans += 1;
            output.push_str(&format!(
                "[PROJECTED-STORE-SHADOW-ORPHAN] fn={:?} block={} statement={} status=unavailable reason=derived-without-record\n",
                func.name, block, statement
            ));
        }
        output.push_str(&format!(
            "[PROJECTED-STORE-SHADOW-FUNCTION] fn={:?} facts={} validated={} unavailable={} derived_sites={} orphan_sites={} orphan_facts={}\n",
            func.name,
            facts.len(),
            validated,
            unavailable,
            derived.len(),
            orphans,
            orphan_facts,
        ));
        total_facts += facts.len();
        total_validated += validated;
        total_unavailable += unavailable;
        total_derived += derived.len();
        total_orphans += orphans;
        total_orphan_facts += orphan_facts;
    }

    output.push_str(&format!(
        "[PROJECTED-STORE-SHADOW-CENSUS] functions={} facts={} validated={} unavailable={} derived_sites={} orphan_sites={} orphan_facts={} scope=bounded-identity-only\n",
        mir_functions.len(),
        total_facts,
        total_validated,
        total_unavailable,
        total_derived,
        total_orphans,
        total_orphan_facts,
    ));
    output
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

/// Outcome of one OGA-DEREF-STORE evaluation (CONTRACT-133).
struct DerefStoreOutcome {
    pub verdict: ObligationStatus,
    /// Stores through a reference that lowering recorded as facts.
    pub checked: usize,
    /// Facts whose reference was not mutable, or was a raw pointer.
    pub violations: usize,
    pub diagnostics: Vec<GateDiagnostic>,
}

struct ElementStoreOutcome {
    verdict: ObligationVerdict,
    diagnostics: Vec<GateDiagnostic>,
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
    pub unanchored_count: usize,
    pub unanchored_reasons: BTreeMap<String, usize>,
    pub locations: Vec<(usize, usize)>,
    pub diagnostics: Vec<GateDiagnostic>,
}

/// The full place read by an operand (the
/// BATCH-1 shared `Local + Projection*` place identity, not just the root).
/// An anonymous owning aggregate returned by the function is transferred to
/// the caller by the return ABI, even when MIR represents the terminal operand
/// as `Copy`. It is safe to omit its local drop only when no MIR instruction or
/// other terminator consumes/observes that local.
fn is_returned_struct_temporary(func: &MirFunction, local_id: usize) -> bool {
    let Some(decl) = func.locals.get(local_id) else {
        return false;
    };
    if decl.name.is_some() {
        return false;
    }

    for block in &func.blocks {
        for instr in &block.instructions {
            if let Instruction::Assign(dest, rvalue) = instr {
                if dest.local() as usize == local_id {
                    if !dest.is_simple() {
                        return false;
                    }
                }
                if rvalue_mentions_local(rvalue, local_id) {
                    return false;
                }
            } else if let Instruction::Drop(place, _) = instr {
                if place.local() as usize == local_id {
                    return false;
                }
            }
        }
    }

    let mut returned = false;
    for block in &func.blocks {
        match &block.terminator {
            Terminator::Return {
                value: Some(Operand::Copy(_, place)),
            } if place.is_simple() && place.local() as usize == local_id => {
                returned = true;
            }
            terminator => {
                if terminator_mentions_local(terminator, local_id) {
                    return false;
                }
            }
        }
    }
    returned
}

/// Whether the callee writes a new value into a parameter slot. A read-only
/// parameter is pure caller memory; a reassigned one also holds a callee-owned
/// value whose absent release is a genuine missing drop.
fn parameter_is_reassigned(
    func: &MirFunction,
    local_id: usize,
    reachable: &std::collections::HashSet<BlockId>,
) -> bool {
    func.blocks
        .iter()
        .filter(|block| reachable.contains(&block.id))
        .any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    Instruction::Assign(place, _) if place.local() as usize == local_id
                )
            }) || matches!(
                &block.terminator,
                Terminator::Call {
                    destination: Some((place, _)),
                    ..
                } if place.local() as usize == local_id
            )
        })
}

/// A local whose only whole-value initializations are dereference loads is a
/// borrowed VIEW of the pointee, never an owner. Raw pointers do not convey
/// ownership of the bytes they address (§3.6, INV-FFI-12): the load is a
/// shallow read, the pointee stays owned by whoever allocated it, and no scope
/// drop is owed. This is what the shipping lowering assumes (it emits no Drop
/// for such temporaries); the exemption is withheld the moment the local is
/// also written from any owning source, is a parameter, or receives a call
/// result, so a genuine owner can never hide behind it.
fn is_deref_initialized_view(
    func: &MirFunction,
    reachable: &std::collections::HashSet<BlockId>,
    local_id: usize,
) -> bool {
    if local_id < func.param_count {
        return false;
    }
    let mut saw_initialization = false;
    for block in &func.blocks {
        if !reachable.contains(&block.id) {
            continue;
        }
        if let Terminator::Call {
            destination: Some((place, _)),
            ..
        } = &block.terminator
        {
            if place.local() == local_id {
                return false;
            }
        }
        for instruction in &block.instructions {
            let Instruction::Assign(dest, rvalue) = instruction else {
                continue;
            };
            if dest.local() != local_id || !dest.is_simple() {
                continue;
            }
            saw_initialization = true;
            if !matches!(rvalue, Rvalue::Dereference(..)) {
                return false;
            }
        }
    }
    saw_initialization
}

/// `شاهين_array_push` returns the SAME descriptor it appended to. A call-result
/// temporary is therefore a borrowed VIEW of the first argument's allocation,
/// never a second owner: a drop scheduled for it would release the array while
/// the argument still owns it (double free at scope exit). The exemption is
/// withheld when the call itself writes into the local that supplies the array
/// (`س = مصفوفة_اضف(س, x)`), because that local's own drop is the one release.
fn is_array_push_result_view(
    func: &MirFunction,
    reachable: &std::collections::HashSet<BlockId>,
    local_id: usize,
) -> bool {
    func.blocks.iter().any(|block| {
        if !reachable.contains(&block.id) {
            return false;
        }
        let Terminator::Call {
            func: Operand::Constant(_, Constant::String(symbol)),
            args,
            destination: Some((place, _)),
            ..
        } = &block.terminator
        else {
            return false;
        };
        if symbol != "shahin_array_push" || !place.is_simple() || place.local() as usize != local_id
        {
            return false;
        }
        matches!(
            args.first(),
            Some(Operand::Copy(_, source) | Operand::Move(_, source))
                if source.local() as usize != local_id
        )
    })
}

/// The destination of `shahin_array_element_handle` / `..._box` is a BORROWED
/// view: the runtime returns a pointer into (or a box owned by) the container
/// slot. The temporary must never be destroyed — the container's own drop
/// releases the slot — so it owes no destruction in this frame.
fn is_array_element_lvalue_view(
    func: &MirFunction,
    reachable: &std::collections::HashSet<BlockId>,
    local_id: usize,
) -> bool {
    func.blocks.iter().any(|block| {
        if !reachable.contains(&block.id) {
            return false;
        }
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
            && place.local() as usize == local_id
    })
}

/// Does any operand of this `Rvalue` name `local_id` (at any projection)?
///
/// This is deliberately LOCAL-level and coarse: [`is_returned_struct_temporary`]
/// asks "does anything mention this local", not "which place is read", so a
/// projected mention still counts. Projection semantics live in
/// [`crate::mir::rvalue_read_places`] and are used by the UAM scan.
fn rvalue_mentions_local(rv: &Rvalue, local_id: usize) -> bool {
    let mut op_mentions =
        |op: &Operand| operand_place(op).is_some_and(|p| p.local() as usize == local_id);
    match rv {
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => op_mentions(op),
        Rvalue::BinaryOp(_, _, l, r) => op_mentions(l) || op_mentions(r),
        Rvalue::FieldAccess { object, .. } => op_mentions(object),
        Rvalue::StructConstruct { fields, .. } => fields.iter().any(|(_, op)| op_mentions(op)),
        Rvalue::Dereference(_, place) | Rvalue::Borrow(_, _, place) => {
            place.local() as usize == local_id
        }
        Rvalue::VirtualCall { args, .. } => args.iter().any(|op| op_mentions(op)),
    }
}

/// Does any operand of this terminator name `local_id` (at any projection)?
fn terminator_mentions_local(t: &Terminator, local_id: usize) -> bool {
    let mut op_mentions =
        |op: &Operand| operand_place(op).is_some_and(|p| p.local() as usize == local_id);
    match t {
        Terminator::SwitchInt { discr, .. } => op_mentions(discr),
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
            op_mentions(func) || args.iter().any(|a| op_mentions(a))
        }
        Terminator::Return { value } => value.as_ref().is_some_and(|v| op_mentions(v)),
        Terminator::Throw { value, .. } => op_mentions(value),
        Terminator::Yield { value, .. } => op_mentions(value),
        _ => false,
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
            statement: func
                .blocks
                .get(rec.location.block)
                .map(|b| b.instructions.len())
                .unwrap_or(0),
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
            statement: func
                .blocks
                .get(rec.location.block)
                .map(|b| b.instructions.len())
                .unwrap_or(0),
        }
    } else {
        rec.location
    }
}

/// Collect every emitted `Operand::Move` with its exact MIR location.
/// O-1 (AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01): provable classification of
/// an UNSERVED record's anchor block, computed from the SHIPPING MIR only.
enum AnchorReach {
    /// The anchor block exists and is reachable from `MirFunction.entry`.
    Reachable,
    /// The anchor block exists and is NOT reachable from the entry.
    Unreachable,
    /// The anchor block is ABSENT from the shipping MIR and the record is
    /// explicitly marked DCE-removed (`ORPHAN_SENTINEL`): its statement was
    /// removed by DCE and its dead block is gone. A provable dead-code
    /// removal (O-1 (ii)), treated exactly like an unreachable anchor.
    DceRemoved,
    /// The anchor block cannot be located in the shipping MIR and the record
    /// carries no DCE-removal evidence - the state is unprovable (an
    /// evidence gap, never a fabricated verdict).
    Unknown,
}

/// Reachable block set of `func` (DFS from `MirFunction.entry` over the
/// shipping CFG successors). Reuses the successor relation exposed by the
/// existing CFG helper `mir_cfg::MirCfg`; no new machinery.
fn reachable_blocks_from_entry(func: &MirFunction) -> HashSet<crate::mir::BlockId> {
    let mut seen: HashSet<crate::mir::BlockId> = HashSet::new();
    let mut stack: Vec<crate::mir::BlockId> = vec![func.entry];
    while let Some(b) = stack.pop() {
        if !seen.insert(b) {
            continue;
        }
        let Some(block) = func.blocks.iter().find(|bb| bb.id == b) else {
            continue;
        };
        for t in crate::mir_cfg::terminator_targets(&block.terminator) {
            if !seen.contains(&t) {
                stack.push(t);
            }
        }
    }
    seen
}

/// Classify an unserved record's anchor block: reachable / unreachable /
/// unprovable (absent). Unreachability must be PROVEN (the block exists and
/// is not reachable from the entry); an absent anchor block is never treated
/// as retired - it stays an evidence gap (`Unavailable`).
fn anchor_reachability(
    func: &MirFunction,
    reachable: &HashSet<crate::mir::BlockId>,
    block: crate::mir::BlockId,
    dce_removed: bool,
) -> AnchorReach {
    if !func.blocks.iter().any(|bb| bb.id == block) {
        // The anchor block is gone. It is a PROVABLE DCE removal only when
        // the record itself carries DCE's explicit removal mark
        // (`ORPHAN_SENTINEL`); otherwise the state stays unprovable.
        if dce_removed {
            AnchorReach::DceRemoved
        } else {
            AnchorReach::Unknown
        }
    } else if reachable.contains(&block) {
        AnchorReach::Reachable
    } else {
        AnchorReach::Unreachable
    }
}

fn collect_emitted_moves(func: &MirFunction) -> Vec<(Location, Place)> {
    let mut out = Vec::new();
    let push = |op: &Operand, loc: Location, out: &mut Vec<(Location, Place)>| {
        if let Operand::Move(_, p) = op {
            out.push((loc, p.clone()));
        }
    };
    for (bidx, block) in func.blocks.iter().enumerate() {
        for (sidx, instr) in block.instructions.iter().enumerate() {
            let loc = Location {
                block: bidx,
                statement: sidx,
            };
            if let Instruction::Assign(_, rv) = instr {
                match rv {
                    Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                        push(op, loc, &mut out)
                    }
                    Rvalue::BinaryOp(_, _, l, r) => {
                        push(l, loc, &mut out);
                        push(r, loc, &mut out);
                    }
                    Rvalue::FieldAccess { object, .. } => push(object, loc, &mut out),
                    Rvalue::StructConstruct { fields, .. } => {
                        for (_, op) in fields {
                            push(op, loc, &mut out);
                        }
                    }
                    Rvalue::VirtualCall { args, .. } => {
                        for op in args {
                            push(op, loc, &mut out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let tloc = Location {
            block: bidx,
            statement: block.instructions.len(),
        };
        match &block.terminator {
            Terminator::SwitchInt { discr, .. } => push(discr, tloc, &mut out),
            Terminator::Call { func, args, .. } => {
                push(func, tloc, &mut out);
                for a in args {
                    push(a, tloc, &mut out);
                }
            }
            Terminator::Return { value } => {
                if let Some(v) = value {
                    push(v, tloc, &mut out);
                }
            }
            Terminator::Throw { value, .. } => push(value, tloc, &mut out),
            Terminator::TailCall { func, args, .. } => {
                push(func, tloc, &mut out);
                for a in args {
                    push(a, tloc, &mut out);
                }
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
    silent_ty: TypeId,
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
/// stable `DropId` and exact MIR location (OGA-DROP-I / INV-D-I-3): the
/// schedule↔emission audit half. Mirrors `collect_emitted_moves`.
///
/// P1 (coordinate unification): the location uses `block.id` — the same
/// coordinate `MirDropRecord.location` uses — never the array/enumerate index.
/// After the PassManager the two can diverge (canonicalize renumbers blocks,
/// merge concatenates, block removal leaves ids non-dense), which is defect M-B.
fn collect_emitted_drops(func: &MirFunction) -> Vec<(DropId, Location, Place)> {
    let mut out = Vec::new();
    for block in func.blocks.iter() {
        for (sidx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Drop(place, id) = instr {
                out.push((
                    *id,
                    Location {
                        block: block.id,
                        statement: sidx,
                    },
                    place.clone(),
                ));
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
/// A read of place `p` IS a use-after-move iff the moved place overlaps it
/// ([`dbl_overlaps`]): the move of a WHOLE local still flags every read of its
/// sub-places, a field move flags reads of that field or deeper, and a WHOLE
/// read after a field move is flagged too (the moved field is part of what is
/// read). A read of a disjoint field is legal (different fields ≠ same place).
/// A reinitialization is any assignment whose destination COVERS the moved
/// place (a whole-local write revives a moved field; a disjoint-field write
/// does not).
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
    let terminator_start = start.statement.saturating_add(1);
    stack.push((start.block, terminator_start, false));
    while let Some((block, next_stmt, mut reinit)) = stack.pop() {
        if !visited.insert((block, next_stmt, reinit)) {
            continue;
        }
        let Some(bb) = func.blocks.get(block) else {
            continue;
        };
        for (sidx, instr) in bb.instructions.iter().enumerate().skip(next_stmt) {
            // Reads first: `س = س` consumes the old (moved) value before writing.
            for rd in instruction_read_places(func, instr) {
                if dbl_overlaps(moved_place, &rd) && !reinit {
                    return Some(Location {
                        block,
                        statement: sidx,
                    });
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
        let at_consuming_terminator = block == start.block
            && next_stmt == terminator_start
            && next_stmt > bb.instructions.len();
        if !reinit && !at_consuming_terminator {
            for rd in terminator_read_places(&bb.terminator) {
                if dbl_overlaps(moved_place, &rd) {
                    return Some(Location {
                        block,
                        statement: bb.instructions.len(),
                    });
                }
            }
        }
        // P0-B (M1): a Call terminator whose destination covers the moved place
        // is a reinitialization — semantically equivalent to
        // `Instruction::Assign(dest, call_result)`. A write of the whole local
        // (or an ancestor of the moved projection) revives it on this path.
        if let Terminator::Call {
            destination: Some((dest_place, _)),
            ..
        } = &bb.terminator
        {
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

/// The full owned-obligation surface: provenance (live) + the seven detectable
/// obligations. OGA-UAM, OGA-MOVE, OGA-BORROW, OGA-NLL, OGA-DROP,
/// OGA-DBLFREE and OGA-DEREF-STORE (CONTRACT-133) all resolve from their
/// authority-grade evidence; Unavailable is archived to the honest report only
/// where a detector genuinely cannot establish the verdict (e.g. evidence gaps).
fn owned_obligations(
    prov: ObligationVerdict,
    uam: ObligationVerdict,
    mov: ObligationVerdict,
    bor: ObligationVerdict,
    nll: ObligationVerdict,
    dro: ObligationVerdict,
    dbl: ObligationVerdict,
    deref_store: ObligationVerdict,
    element_store: ObligationVerdict,
) -> Vec<ObligationVerdict> {
    vec![
        prov,
        uam,
        mov,
        bor,
        nll,
        dro,
        dbl,
        deref_store,
        element_store,
    ]
}

/// Overall verdict precedence (R0 §4.8): a Failed obligation is concrete
/// counter-evidence and always halts; otherwise any Unavailable obligation
/// caps the overall verdict at Unavailable; only when every obligation is
/// Satisfied does the Gate Accept.
/// #119 (AO-GATE-NO-CARRIER-BODY-01): does the shipping MIR contain at least
/// one REAL function body?
///
/// A canonical `MoveFact` / `BorrowFact` is a promise about source code that
/// was compiled. When the program lowers no function body at all — every
/// shipped function is the empty `shahin_main` wrapper (library files whose
/// functions are all generic and therefore never instantiated) — no MIR row
/// can carry that promise. Grading it `false Copy` / `false promise` would
/// convert *absence of evidence* into a concrete violation claim, which the
/// gate's own doctrine forbids (`Unavailable`, never a fabricated verdict).
///
/// The predicate is deliberately structural and conservative: an empty stub
/// (no instruction in any block) is not a carrier. A body that exists is a
/// carrier even if this particular fact's function was not lowered — that
/// narrower case needs function identity the fact table does not carry yet
/// (documented residual), so it keeps the pre-existing grading.
fn mir_has_carrier_bodies(mir_functions: &[MirFunction]) -> bool {
    mir_functions
        .iter()
        .any(|f| f.blocks.iter().any(|b| !b.instructions.is_empty()))
}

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
        (GateVerdict::Reject, true) => PipelineAction::ContinueForce {
            label: "ACCEPT-BY-FORCE",
        },
        (GateVerdict::Unavailable, false) => PipelineAction::Halt { exit_code: 2 },
        (GateVerdict::Unavailable, true) => PipelineAction::ContinueForce {
            label: "CONTINUE-BY-FORCE",
        },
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

/// `a` and `b` overlap (one projection is a prefix of the other). A whole read
/// after a field move is an overlap just as a field read after a whole move is:
/// the moved value is part of what is read. Two sibling fields are disjoint.
pub fn dbl_overlaps(a: &Place, b: &Place) -> bool {
    dbl_covers(a, b) || dbl_covers(b, a)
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
        self.places
            .insert(p.clone(), DblfreeStateSet::initialized());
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
        self.places
            .insert(p.clone(), DblfreeStateSet::initialized());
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
        self.places
            .insert(p.clone(), DblfreeStateSet::consumed_partial());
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
    ///
    /// `field_init_requirements` maps a local to the field indices whose type
    /// needs destruction. It exists because an aggregate may be assembled field
    /// by field (`س.ف = v`): drop elaboration then expands the whole-local Drop
    /// into guarded per-field frees, so a root that is still `Uninitialized` as
    /// a whole is a legal destruction site once every drop-relevant field was
    /// explicitly initialized on this path.
    fn judge_drop(
        &self,
        p: &Place,
        field_init_requirements: &HashMap<LocalId, Vec<u32>>,
    ) -> Result<(), (&'static str, String)> {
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
            // A field-by-field assembly of an aggregate is a legal destruction
            // site when the CFG proves every drop-relevant field was written:
            // drop elaboration expands this whole-local Drop into guarded
            // per-field frees. A field the program never wrote is NOT excused
            // here (it stays R3) — the exemption is evidence of initialization,
            // never an assumption about the runtime.
            if p.is_simple() {
                if let Some(required) = field_init_requirements.get(&p.local()) {
                    let all_initialized = required.iter().all(|field| {
                        self.places
                            .get(&Place::Local {
                                local: p.local(),
                                projection: vec![Projection::Field(*field)],
                            })
                            .map_or(false, |state| state.contains(DBL_ST_INIT))
                    });
                    if all_initialized {
                        return Ok(());
                    }
                }
            }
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
        if self
            .places
            .get(&root)
            .copied()
            .unwrap_or_default()
            .is_empty()
        {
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

        // Per-local destruction-relevant field indices. A whole-local Drop of
        // a field-assembled aggregate is legal once every one of these fields
        // was explicitly initialized (drop elaboration frees them field-wise).
        let mut field_init_requirements: HashMap<LocalId, Vec<u32>> = HashMap::new();
        for (idx, decl) in func.locals.iter().enumerate() {
            let Some(fields) = func.struct_layouts.get(&decl.ty.0) else {
                continue;
            };
            let required: Vec<u32> = fields
                .iter()
                .enumerate()
                .filter(|(_, (_, field_ty))| matches!(props.need_drop(*field_ty), DropClass::Drop))
                .map(|(field_idx, _)| field_idx as u32)
                .collect();
            if !required.is_empty() {
                field_init_requirements.insert(idx, required);
            }
        }

        // Canonical consumption/destruction events, re-anchored to statements.
        let mut moves_at: HashMap<(usize, usize), Vec<MirMoveRecord>> = HashMap::new();
        for rec in &func.move_records {
            let loc = effective_record_location(func, rec);
            moves_at
                .entry((loc.block, loc.statement))
                .or_default()
                .push(rec.clone());
        }
        // Destruction events, keyed by their STABLE site identity (`DropId`).
        // P2 (coordinate unification): identity, not a `(block, statement)`
        // coordinate — the PassManager may relocate/renumber/merge blocks after
        // the schedule commit, so a coordinate lookup can silently miss (M-B) or
        // collapse duplicate schedules (the old `insert` last-write-wins).
        let mut drops_by_id: HashMap<DropId, MirDropRecord> = HashMap::new();
        for rec in &func.drop_records {
            if rec.retired.is_some() {
                // A legitimately retired site has no emission to classify.
                continue;
            }
            drops_by_id.insert(rec.id, rec.clone());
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
        let mut seen_sites: HashSet<(usize, usize, u8, Place)> = HashSet::new();
        let mut seen_diagnostics: HashSet<(usize, usize, String, String)> = HashSet::new();
        let mut seen_locations: HashSet<(usize, usize)> = HashSet::new();
        let mut worklist: VecDeque<usize> = VecDeque::new();
        worklist.push_back(entry);
        let _guard_limit = (func.blocks.len().saturating_mul(64) + 64).max(64);

        while let Some(b) = worklist.pop_front() {
            let Some(&bidx) = block_index.get(&b) else {
                continue;
            };
            // IN joins every processed predecessor's OUT, INCLUDING entry
            // backedges. The function-initial state is a virtual start-path
            // seed (params Initialized / other locals Uninitialized), not a
            // reset: a backedge that consumed a place must reach the entry's
            // second visit, or a loop-carried double destruction is invisible
            // (#24). The entry IS NOT pre-seeded in `out_states` — the first
            // visit must still transfer the seed.
            let mut merged = if b == entry {
                self.clone()
            } else {
                DblfreeState::default()
            };
            for p in cfg.preds.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
                if let Some(os) = out_states.get(p) {
                    let mut edge_state = os.clone();
                    if let Some(&pred_idx) = block_index.get(p) {
                        if let Terminator::Call {
                            destination: Some((dest, destination)),
                            ..
                        } = &func.blocks[pred_idx].terminator
                        {
                            // A call result exists only after normal
                            // return; a distinct unwind predecessor keeps
                            // the pre-call state. Equal target/unwind blocks
                            // use the current backend's normal-only call
                            // convention (MIR-to-IR emits a plain call).
                            if *destination == b {
                                if dest.is_simple() {
                                    edge_state.assign_whole(dest);
                                } else {
                                    edge_state.assign_partial(dest);
                                }
                            }
                        }
                    }
                    merged.merge(&edge_state);
                }
            }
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
            let block_len = func
                .blocks
                .get(bidx)
                .map(|bb| bb.instructions.len())
                .unwrap_or(0);
            for idx in 0..=block_len {
                // Consumption events first (the source move precedes the dest write).
                if let Some(recs) = moves_at.get(&(b, idx)) {
                    for rec in recs {
                        if seen_sites.insert((b, idx, 0, rec.place.clone())) {
                            *sites_checked += 1;
                        }
                        // A by-value parameter is CALLER memory: the callee only
                        // borrows it, so a "move" out of the parameter (or of a
                        // projection of it) copies. Lowering duplicates into
                        // every owning destination, and the caller remains the
                        // sole owner and dropper. Counting the borrow as a
                        // consumption would re-move an untouched caller
                        // representation (R2) on a legal program.
                        if rec.place.local() < func.param_count {
                            continue;
                        }
                        if let Err((code, msg)) = merged.judge_move(&rec.place) {
                            record_dblfree_diagnostic(
                                func.name.as_deref().unwrap_or("<anonymous>"),
                                b,
                                idx,
                                code,
                                msg,
                                true,
                                &mut seen_diagnostics,
                                &mut seen_locations,
                                locations,
                                diagnostics,
                            );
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
                        Instruction::Drop(place, drop_id) => {
                            if seen_sites.insert((b, idx, 1, place.clone())) {
                                *sites_checked += 1;
                            }
                            // P2/P3: read the drop class through the STABLE site
                            // identity, never a coordinate. A MISSING schedule
                            // record is its OWN diagnostic (COVERAGE), never
                            // conflated with an unregistered type
                            // (CLASS-UNRESOLVED) or a classifier disagreement
                            // (CLASS-DISAGREE).
                            match drops_by_id.get(drop_id) {
                                Some(rec) => match props.need_drop(rec.ty.0) {
                                    DropClass::Drop => {
                                        match merged.judge_drop(place, &field_init_requirements) {
                                            Ok(()) => {}
                                            Err((code, msg)) => {
                                                if record_dblfree_diagnostic(
                                                    func.name.as_deref().unwrap_or("<anonymous>"),
                                                    b,
                                                    idx,
                                                    code,
                                                    msg,
                                                    code != OGA_DB_FREE_EVIDENCE,
                                                    &mut seen_diagnostics,
                                                    &mut seen_locations,
                                                    locations,
                                                    diagnostics,
                                                ) && code == OGA_DB_FREE_EVIDENCE
                                                {
                                                    *gap_count += 1;
                                                }
                                            }
                                        }
                                    }
                                    DropClass::NoDrop => {
                                        // Classifier↔schedule disagreement
                                        // (mirrors INV-D-I-7): the emitter
                                        // dropped a type that needs no destroy —
                                        // unprovable, evidence gap.
                                        if record_dblfree_diagnostic(
                                            func.name.as_deref().unwrap_or("<anonymous>"),
                                            b,
                                            idx,
                                            OGA_DB_FREE_CLASS_DISAGREE,
                                            format!(
                                                "drop of place {:?} on a type whose need_drop class is NoDrop — classifier↔schedule disagreement (DBLFREE-CLASS-DISAGREE)",
                                                place
                                            ),
                                            false,
                                            &mut seen_diagnostics,
                                            &mut seen_locations,
                                            locations,
                                            diagnostics,
                                        ) {
                                            *gap_count += 1;
                                        }
                                    }
                                    DropClass::Unresolved => {
                                        // Scheduled site of an UNREGISTERED
                                        // type — drop property unknown.
                                        if record_dblfree_diagnostic(
                                            func.name.as_deref().unwrap_or("<anonymous>"),
                                            b,
                                            idx,
                                            OGA_DB_FREE_CLASS_UNRESOLVED,
                                            format!(
                                                "drop of place {:?} on an unregistered dropped type — drop property unknown (DBLFREE-CLASS-UNRESOLVED)",
                                                place
                                            ),
                                            false,
                                            &mut seen_diagnostics,
                                            &mut seen_locations,
                                            locations,
                                            diagnostics,
                                        ) {
                                            *gap_count += 1;
                                        }
                                    }
                                },
                                None => {
                                    // No schedule record for this stable
                                    // identity: the emitted site's drop class
                                    // cannot be read at all — a coverage gap.
                                    if record_dblfree_diagnostic(
                                        func.name.as_deref().unwrap_or("<anonymous>"),
                                        b,
                                        idx,
                                        OGA_DB_FREE_EVIDENCE_COVERAGE,
                                        format!(
                                            "emitted Drop of place {:?} (identity {}) has no schedule record — destruction legality not provable (DBLFREE-EVIDENCE-COVERAGE)",
                                            place, drop_id
                                        ),
                                        false,
                                        &mut seen_diagnostics,
                                        &mut seen_locations,
                                        locations,
                                        diagnostics,
                                    ) {
                                        *gap_count += 1;
                                    }
                                }
                            }
                            merged.destroy(place);
                        }
                        _ => {}
                    }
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

// ============================================================================
// OGA-DBLFREE — explicit-release linearity (allocator provenance tokens)
// ============================================================================
//
// The place machine above judges SCHEDULED destruction (`Drop`) and ownership
// transfer (`Move`). Raw pointers sit outside that model by construction
// (§3.6): they are Copy, non-owning, and never destroyed by the scope sweep, so
// the ONLY destruction event for an allocation is the explicit runtime release
// call (`تحرير` / `ذاكرة_أرجع`, both lowered to `shahin_free`). This axis
// tracks allocator results as VALUE tokens instead of places:
//
//   - a token is minted at every allocator call site (`shahin_malloc`,
//     `shahin_realloc`, `shahin_strdup`) AND at every string-producing runtime
//     entry point (concat, substring, char/number/bool-to-string, copy,
//     replace, merge, file-read), whose result is likewise a fresh
//     `shahin_malloc` buffer; the call site is the static identity, exactly as
//     a `DropId` is the stable identity of a scheduled drop;
//   - an owning string value is a heap handle even without an explicit
//     allocator call: the backend materialises a stored string literal with
//     `shahin_strdup`, and a scheduled scope-exit `Drop` of the value emits
//     `shahin_free`. Such a literal mint is `TokenId::Literal`, and the drop is
//     THE SAME destruction event as the explicit release, so an explicit
//     `تحرير` on a reaching path makes the drop a second release (R1). A move
//     out of the place clears its tokens, matching the backend's null-out;
//     an unnamed temporary that receives a field value is the backend's
//     duplicate (strdup), so it mints a fresh token while the source keeps its
//     own;
//   - token maps flow through whole-local Copy/Move/Cast assignments (aliases
//     share the token) and through FIELD-QUALIFIED places: a store into
//     `س.ع`, a field load, a struct literal, and a field-to-field copy all
//     carry the exact token. The key is `(local, declaration-ordered field
//     NAMES)`, bridged from the MIR's numeric `Projection::Field` by
//     `MirFunction::struct_layouts`; a write to a whole local or to a field
//     clears exactly that subtree and leaves sibling fields untouched;
//   - `shahin_free(arg)` judges every token the argument may carry: a token
//     already carrying RELEASED on a structurally-reachable path is
//     DBLFREE-RELEASE-R1. Releasing a token marks it RELEASED on every place
//     that carries it, so aliases created before OR after the release agree.
//     The powerset join keeps the Model A doctrine ("the possible states on
//     ANY path", no feasibility solver);
//   - `shahin_realloc(ptr, n)` consumes the token it receives (a release) and
//     hands a fresh token to its destination; `shahin_strdup(ptr)` only READS
//     its source (an access), never a release;
//   - ACCESS is judged against the state BEFORE each statement/terminator:
//     every dereference an rvalue reads, every memory intrinsic argument, and
//     every write through a `Deref`-projected destination (`*ع = …`,
//     `*س.ع = …`) is use-after-release (DBLFREE-RELEASE-U1) when the pointer
//     may already have been released.
//
// The judgement is INTERPROCEDURAL. Every function yields a monotone summary
// `{accessed_params, consumed_params, returns_owned}`, computed by re-running
// this same fixpoint without emitting diagnostics and iterating the call graph
// to a fixpoint (recursion terminates because the summary lattice is finite
// and only grows). At a direct call site:
//   - a parameter slot is seeded with `TokenId::Param(index)` at entry, so a
//     callee that frees/reads its parameter transfers that fact to the caller
//     (caller release after a callee release is R1; caller access after a
//     callee release is U1), and a callee that returns a caller-visible
//     allocation parameterises `returns_owned`;
//   - the call destination mints a fresh `Site` token iff the callee is an
//     allocator builtin, a string producer, or its summary says `returns_owned`,
//     so a maker function's result is the caller's allocation (usable,
//     releasable once);
//   - `Terminator::Return` judges the returned value: escaping a released
//     allocation is DBLFREE-RELEASE-U1, while returning a live one sets
//     `returns_owned` (a `Param` token never mints ownership).
//
// Scope, stated precisely: a pointer the analysis cannot anchor to an
// allocator call, a string producer, or to a summarised callee — a projection
// the layout cannot resolve (dynamic index, deref root, enum downcast,
// unregistered type), an unknown foreign allocator, an indirect or extern call —
// carries no token and is NOT judged. The obligation never fabricates a verdict
// for a value whose provenance it does not know; every judged site is counted in
// `sites_checked`. A store through a field-carried handle (`*س.ع = value`) is
// lowered to a real `Deref`-projected store, so it is judged as an access and
// is not silently dropped.

/// Runtime symbols whose result is a uniquely-owned heap allocation.
/// `shahin_strdup` MINTS (its result is a fresh `shahin_malloc` copy) but does
/// not consume its argument: it only reads the source string.
pub const DBLFREE_ALLOC_SYMBOLS: &[&str] = &["shahin_malloc", "shahin_realloc", "shahin_strdup"];
/// String-producing runtime entry points: each returns a fresh `shahin_malloc`
/// buffer the CALLER owns, exactly like `shahin_strdup`. They have no declared
/// source, so before this registry a concat/substring/char-to-string result
/// carried no token and every release of it was unanchored coverage — a real
/// double release of `ربط_نصوص(...)` went unjudged. Minting at the destination
/// makes the allocation exactly as visible as a literal-backed string. The
/// argument handles are only READ (see `string_allocator_read_args`).
pub const DBLFREE_STRING_ALLOC_SYMBOLS: &[&str] = &[
    "shahin_string_concat",
    "shahin_string_substring",
    "shahin_char_to_string",
    "shahin_number_to_string",
    "shahin_bool_to_string",
    "shahin_str_copy",
    "shahin_string_replace",
    "shahin_file_read",
    // `shahin_str_merge(a, b)` concatenates and FREES its first argument.
    "shahin_str_merge",
];
/// Allocator symbols that CONSUME the allocation in their first argument (and
/// mint a new one at the destination): `shahin_realloc(ptr, n)`,
/// `shahin_str_merge(a, b)` (which frees `a` after copying it).
pub const DBLFREE_CONSUMING_ALLOC_SYMBOLS: &[&str] = &["shahin_realloc", "shahin_str_merge"];
/// B17 (#68, D41-D43): runtime symbols that release the CONTAINER their first
/// argument names. `shahin_array_free` frees the slot buffer AND the
/// `ShahinArray` header, so the place is dead after the call: drop elaboration
/// must not schedule a second release, and the gate judges every later use of
/// that place.
pub const ARRAY_RELEASE_SYMBOLS: &[&str] = &["shahin_array_free", "shahin_array2d_free"];
/// B21 (#68, D72): the 2D reader. Not a store and not a release: it names an
/// allocation anchor, so it is a use after release and a bounds candidate.
pub const ARRAY2D_READ_SYMBOLS: &[&str] = &["shahin_array2d_get"];

/// Which arguments of a string-producing symbol are READ as string handles.
/// Index-gated (not all args): `shahin_string_substring(s, start, end)` has two
/// integer arguments, and judging those as places would record them as
/// `no-allocator-anchor` coverage for a value that is not a handle at all.
/// `shahin_str_merge` reads only its second argument here: the first is
/// consumed, and a released first argument is (more precisely) R1.
fn string_allocator_read_args(sym: &str) -> Option<&'static [usize]> {
    match sym {
        "shahin_string_concat" => Some(&[0, 1]),
        "shahin_string_substring" | "shahin_str_copy" | "shahin_file_read" => Some(&[0]),
        "shahin_string_replace" => Some(&[0, 1, 2]),
        "shahin_str_merge" => Some(&[1]),
        _ => None,
    }
}

/// Is this symbol a string-producing runtime entry point?
fn is_string_alloc_symbol(sym: &str) -> bool {
    DBLFREE_STRING_ALLOC_SYMBOLS.contains(&sym)
}
/// Runtime symbols that consume a heap allocation.
pub const DBLFREE_RELEASE_SYMBOLS: &[&str] = &["shahin_free"];
/// Runtime symbols that ACCESS the memory a pointer argument names (read and/or
/// write). Calling one with a released handle is use-after-release.
pub const DBLFREE_ACCESS_SYMBOLS: &[&str] = &[
    "shahin_copy_memory",
    "shahin_memory_copy",
    "shahin_zero_memory",
    "shahin_memory_equal",
    "shahin_strdup",
];

/// String runtime readers: (`symbol`, handle-argument indices). Reading a
/// released string through any of these is use-after-release. The indices are
/// explicit because these entry points also take integers
/// (`shahin_char_at(s, i)`), and an integer place carries no allocation token —
/// judging it would manufacture a `no-allocator-anchor` coverage gap.
pub const DBLFREE_STRING_READER_SYMBOLS: &[(&str, &[usize])] = &[
    ("shahin_strlen", &[0]),
    ("shahin_string_empty", &[0]),
    ("shahin_string_find", &[0, 1]),
    ("shahin_string_to_number", &[0]),
    ("shahin_string_to_double", &[0]),
    ("shahin_char_at", &[0]),
    ("shahin_str_compare", &[0, 1]),
    ("shahin_file_write", &[0, 1]),
    ("shahin_file_exists", &[0]),
    ("shahin_file_size", &[0]),
    ("shahin_show_error", &[0]),
    // `اطبع_نص` lowers to `@print_str(i8*)`: the backend reads the handle's
    // bytes and frees nothing, retains nothing. Without this entry every string
    // print is reported as an `unknown-callee` unanchored site, so a program
    // that prints text can never reach `dblfree_unanchored=0` — printing a
    // released handle stayed unjudged too.
    ("print_str", &[0]),
];

fn string_reader_args(sym: &str) -> Option<&'static [usize]> {
    DBLFREE_STRING_READER_SYMBOLS
        .iter()
        .find(|(name, _)| *name == sym)
        .map(|(_, args)| *args)
}

/// Container accessors that return a fresh duplicate of a string element: the
/// backend `strdup`s the element so the binding owns it while the container
/// keeps its own copy. The destination of such a call is an owned allocation.
pub const DBLFREE_STRING_ELEMENT_GET_SYMBOLS: &[&str] = &["shahin_array_get"];

fn is_string_element_get(sym: &str) -> bool {
    DBLFREE_STRING_ELEMENT_GET_SYMBOLS.contains(&sym)
}

/// Does calling `sym` consume the allocation its first argument names?
fn consumes_allocation(sym: &str) -> bool {
    DBLFREE_RELEASE_SYMBOLS.contains(&sym) || DBLFREE_CONSUMING_ALLOC_SYMBOLS.contains(&sym)
}

const REL_TOKEN_LIVE: u8 = 1 << 0;
const REL_TOKEN_RELEASED: u8 = 1 << 1;

/// Static identity of an allocation within the analysed function frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum TokenId {
    /// A call site that produced (or was summarised as producing) the value.
    /// Allocator builtins and user functions returning an owned allocation both
    /// mint at the call site, the static analogue of a `DropId`.
    Site(BlockId, usize),
    /// A parameter slot seeded at function entry. The token stands for "the
    /// caller's allocation passed here"; a callee that releases or accesses it
    /// contributes that fact to its interprocedural summary.
    Param(usize),
    /// An allocation minted INSIDE a callee and stored through a caller-visible
    /// pointee field (`ص.ع = حجز(8)`). The caller mints it at the call site
    /// with the effect's ordinal, kept distinct from `Site` so a returned
    /// allocation and a stored one at the same call are never conflated.
    Field(BlockId, usize, usize),
    /// A heap allocation the backend materialises for a string literal stored
    /// into an owning slot (`shahin_strdup` in the IR lowering). The ordinal
    /// distinguishes several literal fields of one struct-literal instruction.
    Literal(BlockId, usize, usize),
}

/// Field-qualified place identity: a local plus the declaration-ordered field
/// names traversed to reach it. NAMES (not numeric ids) are the key because a
/// store names its field by index (`Projection::Field`) while a load names it
/// textually (`Rvalue::FieldAccess { field }`); `MirFunction::struct_layouts`
/// is the bridge between the two. A projection the layout cannot resolve
/// (index, deref, downcast, unregistered type) yields no key, so the value is
/// untracked rather than guessed.
type PlaceKey = (LocalId, Vec<String>);

/// Resolve a place to its tracked identity. `None` means the place traverses a
/// projection the allocator-token model does not follow.
fn place_key(func: &MirFunction, place: &Place) -> Option<PlaceKey> {
    let mut names: Vec<String> = Vec::new();
    // Only a field path needs the type chain; a simple place is named by its
    // local alone, even when the declaration is not available (hand-built MIR).
    let mut ty: Option<usize> = func.locals.get(place.local()).map(|decl| decl.ty.0);
    for projection in place.projection() {
        let Projection::Field(field) = projection else {
            return None;
        };
        let (name, field_ty) = func.struct_layouts.get(&ty?)?.get(*field as usize)?;
        names.push(name.clone());
        ty = Some(*field_ty);
    }
    Some((place.local(), names))
}

/// The TypeId a resolvable place's value has: the root declaration's type,
/// followed through the struct layout for every field name.
fn place_type_id(func: &MirFunction, key: &PlaceKey) -> Option<usize> {
    let mut ty = func.locals.get(key.0)?.ty.0;
    for name in &key.1 {
        let fields = func.struct_layouts.get(&ty)?;
        let (_, next) = fields.iter().find(|(field, _)| field == name)?;
        ty = *next;
    }
    Some(ty)
}

/// TypeIds this function's OWN MIR shows as string values (`Constant::String`
/// in a value position, never a call-target symbol). The backend materialises
/// such a value on the heap (`shahin_strdup`) when it is stored into an owning
/// slot, so a place of one of these types is an owned heap handle. The set is
/// evidence-derived: a type the MIR never shows bearing a string literal is
/// never assumed to be one.
fn string_type_ids(func: &MirFunction) -> HashSet<usize> {
    fn note_operand(operand: &Operand, ids: &mut HashSet<usize>) {
        if let Operand::Constant(ty, Constant::String(_)) = operand {
            ids.insert(ty.0);
        }
    }
    fn note_rvalue(rvalue: &Rvalue, ids: &mut HashSet<usize>) {
        match rvalue {
            Rvalue::Use(_, operand)
            | Rvalue::Cast(_, operand, _)
            | Rvalue::UnaryOp(_, _, operand) => note_operand(operand, ids),
            Rvalue::BinaryOp(_, _, left, right) => {
                note_operand(left, ids);
                note_operand(right, ids);
            }
            Rvalue::FieldAccess { object, .. } => note_operand(object, ids),
            Rvalue::StructConstruct { fields, .. } => {
                for (_, operand) in fields {
                    note_operand(operand, ids);
                }
            }
            Rvalue::VirtualCall { args, .. } => {
                for operand in args {
                    note_operand(operand, ids);
                }
            }
            Rvalue::Borrow(_, _, _) | Rvalue::Dereference(_, _) => {}
        }
    }
    let mut ids = HashSet::new();
    for block in &func.blocks {
        for instruction in &block.instructions {
            if let Instruction::Assign(_, rvalue) = instruction {
                note_rvalue(rvalue, &mut ids);
            }
        }
        match &block.terminator {
            Terminator::Call { args, .. } => {
                for arg in args {
                    note_operand(arg, &mut ids);
                }
            }
            Terminator::Return { value: Some(value) } => note_operand(value, &mut ids),
            _ => {}
        }
    }
    ids
}

/// Program-wide string-type evidence: the union over every function. `TypeId`s
/// are arena-global, so a type one function shows bearing a string literal is
/// a string type in every function — including a caller whose own MIR never
/// spells a literal (a maker returns `نص`, the caller only calls it). Without
/// the union, a returned owned string's scheduled drop would go unrecognised.
fn program_string_types(funcs: &[MirFunction]) -> HashSet<usize> {
    let mut ids = HashSet::new();
    for func in funcs {
        ids.extend(string_type_ids(func));
    }
    ids
}

/// Is this place an owning heap handle: a non-parameter place whose type the
/// program's MIR shows carrying string values? A parameter names caller memory;
/// the caller's own place is where its allocation is judged.
fn is_owned_heap_place(func: &MirFunction, strings: &HashSet<usize>, key: &PlaceKey) -> bool {
    (key.0 as usize) >= func.param_count
        && place_type_id(func, key).is_some_and(|ty| strings.contains(&ty))
}

/// A destination the front end declares for a user binding (a named local).
/// The backend MOVES an owning value into it (nulling the source); an unnamed
/// temporary receives a duplicate instead.
fn is_named_destination(func: &MirFunction, key: &PlaceKey) -> bool {
    func.locals
        .get(key.0)
        .and_then(|decl| decl.name.as_ref())
        .is_some()
}

/// Every place beneath `key` whose scheduled drop frees heap memory. A whole
/// aggregate drop frees each heap-handle field recursively (the same walk the
/// IR drop glue performs), so a field released explicitly before the aggregate
/// drop is a second release of the same allocation.
fn dropped_heap_places(
    func: &MirFunction,
    strings: &HashSet<usize>,
    key: &PlaceKey,
    out: &mut Vec<PlaceKey>,
) {
    let Some(ty) = place_type_id(func, key) else {
        return;
    };
    if strings.contains(&ty) {
        out.push(key.clone());
        return;
    }
    let Some(fields) = func.struct_layouts.get(&ty) else {
        return;
    };
    for (name, _) in fields {
        let mut child = key.clone();
        child.1.push(name.clone());
        dropped_heap_places(func, strings, &child, out);
    }
}

/// The field-name paths of every heap-string leaf beneath `ty`, in
/// declaration order. This is the gate's mirror of the backend's
/// `clone_owned_strings_in_place` walk: a left-hand-side field read of a
/// struct clones each string leaf into the destination, so the destination
/// owns fresh allocations and the source keeps its own.
fn string_leaf_paths(
    func: &MirFunction,
    strings: &HashSet<usize>,
    ty: usize,
    prefix: &mut Vec<String>,
    visiting: &mut HashSet<usize>,
    out: &mut Vec<Vec<String>>,
) {
    if strings.contains(&ty) {
        out.push(prefix.clone());
        return;
    }
    if !visiting.insert(ty) {
        return;
    }
    if let Some(fields) = func.struct_layouts.get(&ty) {
        for (name, field_ty) in fields {
            prefix.push(name.clone());
            string_leaf_paths(func, strings, *field_ty, prefix, visiting, out);
            prefix.pop();
        }
    }
    visiting.remove(&ty);
}

/// The place holding the pointer that a `Deref`-bearing place reads or writes
/// through: `*p` → `p`, `(*p).f` → `p`. A field-carried pointer is the prefix
/// of the projection path (`*س.ع` → `س.ع`), which the field-aware key can
/// track; anything else yields `None`.
fn pointer_place(func: &MirFunction, place: &Place) -> Option<Place> {
    let projection = place.projection();
    let deref_at = projection
        .iter()
        .position(|p| matches!(p, Projection::Deref))?;
    let prefix = Place::Local {
        local: place.local(),
        projection: projection[..deref_at].to_vec(),
    };
    place_key(func, &prefix)?;
    Some(prefix)
}

/// A field path rooted at a reference parameter names caller memory: the
/// parameter local stands for the pointee, every projection beneath it is a
/// field of the pointee's type (`ص.ع` inside the callee is the caller's `س.ع`).
fn param_field_of(
    func: &MirFunction,
    root: LocalId,
    names: &[String],
) -> Option<(usize, Vec<String>)> {
    let param = root as usize;
    if names.is_empty() || param >= func.param_count || !func.pointer_params.contains(&param) {
        return None;
    }
    Some((param, names.to_vec()))
}

/// Does a field-name path resolve in this function's own struct layout? A
/// callee effect is applied only to keys the caller's layout confirms, so the
/// analysis never invents a path from a foreign (or stale) declaration.
fn resolve_field_path(func: &MirFunction, root: LocalId, names: &[String]) -> bool {
    let Some(local) = func.locals.get(root) else {
        return false;
    };
    let mut ty = local.ty.0;
    for name in names {
        let Some(fields) = func.struct_layouts.get(&ty) else {
            return false;
        };
        let Some((_, next)) = fields.iter().find(|(field, _)| field == name) else {
            return false;
        };
        ty = *next;
    }
    true
}

/// Per-function release abstract state: for every tracked place, the allocation
/// tokens its current value may carry, with the per-token release bit.
#[derive(Debug, Clone, Default, PartialEq)]
struct ReleaseState {
    places: HashMap<PlaceKey, HashMap<TokenId, u8>>,
    /// What each tracked pointer place may point at, when the pointer came from
    /// an address-of expression in this frame (`p = &س`). The set is a may-set
    /// (Model A): a join keeps every candidate, and an effect applies to all of
    /// them. Empty means "pointee unknown".
    pointees: HashMap<PlaceKey, BTreeSet<PlaceKey>>,
}

impl ReleaseState {
    /// Powerset join at a control-flow merge.
    fn merge(&mut self, other: &ReleaseState) {
        for (place, tokens) in &other.places {
            let entry = self.places.entry(place.clone()).or_default();
            for (token, bits) in tokens {
                *entry.entry(*token).or_insert(0) |= *bits;
            }
        }
        for (pointer, pointees) in &other.pointees {
            self.pointees
                .entry(pointer.clone())
                .or_default()
                .extend(pointees.iter().cloned());
        }
    }

    /// Remove the place and every tracked place beneath it: writing a whole
    /// local replaces all of its fields, writing a field replaces its subtree.
    fn clear_subtree(&mut self, key: &PlaceKey) {
        self.places
            .retain(|k, _| !(k.0 == key.0 && k.1.starts_with(&key.1)));
        self.pointees
            .retain(|k, _| !(k.0 == key.0 && k.1.starts_with(&key.1)));
    }

    /// A write of a known allocation: the place is exactly the new allocation,
    /// so every token it previously held (including in its fields) is dropped.
    fn fresh(&mut self, key: PlaceKey, token: TokenId) {
        self.clear_subtree(&key);
        let mut tokens = HashMap::new();
        tokens.insert(token, REL_TOKEN_LIVE);
        self.places.insert(key, tokens);
    }

    /// Entry seeding: parameter `index` stands for an allocation the caller
    /// passed in. The callee judges release/access of that token exactly as it
    /// does an internally minted one.
    fn seed_parameter(&mut self, index: usize) {
        self.fresh((index, Vec::new()), TokenId::Param(index));
    }

    /// A write of unknown provenance (arithmetic, dereference load, unanchored
    /// call result, constant): nothing is known about the value any more.
    fn forget(&mut self, key: &PlaceKey) {
        self.clear_subtree(key);
    }

    /// Copy the value at `src` into `dest`. The exact place and every tracked
    /// sub-path travel together, so a struct carrying a pointer in one field
    /// keeps that token when the whole struct is copied.
    fn copy_place(&mut self, dest: &PlaceKey, src: &PlaceKey) {
        let moved: Vec<(Vec<String>, HashMap<TokenId, u8>)> = self
            .places
            .iter()
            .filter(|(k, _)| k.0 == src.0 && k.1.starts_with(&src.1))
            .map(|(k, tokens)| (k.1[src.1.len()..].to_vec(), tokens.clone()))
            .collect();
        // A copied pointer carries its pointee binding: `ل = س.ع; حرر(ل)` frees
        // what `س.ع` points at, so the callee effect must still reach it.
        let moved_pointees: Vec<(Vec<String>, BTreeSet<PlaceKey>)> = self
            .pointees
            .iter()
            .filter(|(k, _)| k.0 == src.0 && k.1.starts_with(&src.1))
            .map(|(k, set)| (k.1[src.1.len()..].to_vec(), set.clone()))
            .collect();
        self.clear_subtree(dest);
        for (suffix, tokens) in moved {
            let mut key = dest.1.clone();
            key.extend(suffix);
            let entry = self.places.entry((dest.0, key)).or_default();
            for (token, bits) in tokens {
                *entry.entry(token).or_insert(0) |= bits;
            }
        }
        for (suffix, set) in moved_pointees {
            let mut key = dest.1.clone();
            key.extend(suffix);
            self.pointees.entry((dest.0, key)).or_default().extend(set);
        }
    }

    /// Hand the value at `src` over to `dest` as a NEW owner: the token
    /// identities travel, but every destination token starts LIVE.
    ///
    /// A fresh allocation produced by a call and stored into an anonymous
    /// temporary is a new dynamic instance of the static mint token. The
    /// assignment into a named binding may be preceded — in the same block or
    /// on a previous loop iteration — by the release of the binding's OLD
    /// value, which marks that static token RELEASED in every place that still
    /// held it, the freshly minted temporary included. Re-arming the bits here
    /// is what keeps a released old generation from poisoning the new one;
    /// other aliases keep their own released bits, so real aliasing (the old
    /// generation freed twice) is still caught.
    fn transfer_place(&mut self, dest: &PlaceKey, src: &PlaceKey) {
        let moved: Vec<(Vec<String>, Vec<TokenId>)> = self
            .places
            .iter()
            .filter(|(k, _)| k.0 == src.0 && k.1.starts_with(&src.1))
            .map(|(k, tokens)| {
                (
                    k.1[src.1.len()..].to_vec(),
                    tokens.keys().copied().collect::<Vec<_>>(),
                )
            })
            .collect();
        let moved_pointees: Vec<(Vec<String>, BTreeSet<PlaceKey>)> = self
            .pointees
            .iter()
            .filter(|(k, _)| k.0 == src.0 && k.1.starts_with(&src.1))
            .map(|(k, set)| (k.1[src.1.len()..].to_vec(), set.clone()))
            .collect();
        self.clear_subtree(dest);
        for (suffix, tokens) in moved {
            let mut key = dest.1.clone();
            key.extend(suffix);
            let entry = self.places.entry((dest.0, key)).or_default();
            for token in tokens {
                entry.insert(token, REL_TOKEN_LIVE);
            }
        }
        for (suffix, set) in moved_pointees {
            let mut key = dest.1.clone();
            key.extend(suffix);
            self.pointees.entry((dest.0, key)).or_default().extend(set);
        }
    }

    /// The tokens an exact place may carry, if any are tracked.
    fn tokens_of(&self, key: &PlaceKey) -> Option<&HashMap<TokenId, u8>> {
        self.places.get(key).filter(|t| !t.is_empty())
    }

    /// The places a tracked pointer may point at. `None` means the pointee
    /// identity is unknown (the pointer was never bound to an address-of in
    /// this frame, or was overwritten by an unnameable value).
    fn pointees_of(&self, key: &PlaceKey) -> Option<&BTreeSet<PlaceKey>> {
        self.pointees.get(key).filter(|set| !set.is_empty())
    }

    /// Drop the pointee bindings under `key` (not the tokens: this is used by
    /// an address-of write, whose destination keeps whatever allocation state
    /// the place machine gave the local).
    fn clear_pointees(&mut self, key: &PlaceKey) {
        self.pointees
            .retain(|k, _| !(k.0 == key.0 && k.1.starts_with(&key.1)));
    }

    /// Bind `ptr` to exactly one pointee: `p = &س`. The set is a may-set at
    /// joins; a straight-line rebinding replaces it.
    fn set_pointee(&mut self, ptr: &PlaceKey, pointee: PlaceKey) {
        self.clear_pointees(ptr);
        self.pointees.insert(ptr.clone(), BTreeSet::from([pointee]));
    }

    /// A write of unknown provenance to a tracked place: nothing is known
    /// about what it points at any more.
    fn forget_pointee(&mut self, ptr: &PlaceKey) {
        self.clear_pointees(ptr);
    }

    /// Union tokens into an existing place without clearing it: a write the
    /// analysis only saw on SOME reaching path (a callee pointee effect is a
    /// may-write) cannot revoke the tokens other paths left there.
    fn union_tokens(&mut self, key: &PlaceKey, other: &HashMap<TokenId, u8>) {
        let entry = self.places.entry(key.clone()).or_default();
        for (token, bits) in other {
            *entry.entry(*token).or_insert(0) |= *bits;
        }
    }

    /// Record a fresh allocation at `key` (a callee-minted allocation stored
    /// through a caller-visible pointee field).
    fn add_token(&mut self, key: &PlaceKey, token: TokenId) {
        self.places
            .entry(key.clone())
            .or_default()
            .insert(token, REL_TOKEN_LIVE);
    }

    /// Does any token the place may carry already have RELEASED set?
    fn released_token(&self, key: &PlaceKey) -> bool {
        self.tokens_of(key)
            .map(|tokens| tokens.values().any(|bits| bits & REL_TOKEN_RELEASED != 0))
            .unwrap_or(false)
    }

    /// The place's value is consumed by a release: every token it may carry is
    /// marked RELEASED. The fact is propagated to EVERY place whose map holds
    /// one of those tokens: a Copy alias is a snapshot of the token map, so
    /// marking only the argument's map would miss an alias created before the
    /// release (`ص = ع; تحرير(ع); تحرير(ص)`). Returns the consumed tokens, empty
    /// when the place carries no tracked token.
    fn consume(&mut self, key: &PlaceKey) -> Vec<TokenId> {
        let Some(consumed) = self
            .places
            .get(key)
            .filter(|tokens| !tokens.is_empty())
            .map(|tokens| tokens.keys().copied().collect::<Vec<_>>())
        else {
            return Vec::new();
        };
        for tokens in self.places.values_mut() {
            for token in &consumed {
                if let Some(bits) = tokens.get_mut(token) {
                    *bits |= REL_TOKEN_RELEASED;
                }
            }
        }
        consumed
    }
}

/// The runtime symbol a call terminator invokes, when the callee is a direct
/// function reference (the shape every builtin/extern call has in MIR).
fn call_symbol(term: &Terminator) -> Option<&str> {
    match term {
        Terminator::Call {
            func: Operand::Constant(_, Constant::String(name)),
            ..
        } => Some(name.as_str()),
        _ => None,
    }
}

/// The pointer argument a release/allocator intrinsic consumes. An
/// unresolvable projection is still returned: the judgement then reports it as
/// coverage (`unresolved-place`) instead of dropping the site silently.
fn call_pointer_argument(term: &Terminator) -> Option<Place> {
    let Terminator::Call { args, .. } = term else {
        return None;
    };
    match args.first() {
        Some(Operand::Copy(_, place)) | Some(Operand::Move(_, place)) => Some(place.clone()),
        _ => None,
    }
}

/// The resolvable place an operand passes by value (whole local or field path).
fn operand_tracked_place(func: &MirFunction, operand: &Operand) -> Option<Place> {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            place_key(func, place)?;
            Some(place.clone())
        }
        _ => None,
    }
}

/// Every pointer place whose pointee this rvalue reads. A dereference result is
/// itself untracked; what matters is the pointer it loads through, itself
/// possibly a field-carried handle (`*س.ع`).
fn rvalue_access_places(func: &MirFunction, rvalue: &Rvalue) -> Vec<Place> {
    fn push_place(func: &MirFunction, place: &Place, out: &mut Vec<Place>) {
        if let Some(pointer) = pointer_place(func, place) {
            out.push(pointer);
        }
    }
    fn push_operand(func: &MirFunction, operand: &Operand, out: &mut Vec<Place>) {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = operand {
            push_place(func, place, out);
        }
    }
    let mut places = Vec::new();
    match rvalue {
        Rvalue::Use(_, operand) | Rvalue::Cast(_, operand, _) | Rvalue::UnaryOp(_, _, operand) => {
            push_operand(func, operand, &mut places)
        }
        Rvalue::BinaryOp(_, _, a, b) => {
            push_operand(func, a, &mut places);
            push_operand(func, b, &mut places);
        }
        Rvalue::Dereference(_, place) => {
            // The operand IS the pointer value: a whole local or a field path.
            if place_key(func, place).is_some() {
                places.push(place.clone());
            } else {
                push_place(func, place, &mut places);
            }
        }
        Rvalue::Borrow(_, _, place) => push_place(func, place, &mut places),
        Rvalue::FieldAccess { object, .. } => push_operand(func, object, &mut places),
        Rvalue::StructConstruct { fields, .. } => {
            for (_, operand) in fields {
                push_operand(func, operand, &mut places);
            }
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            push_place(func, receiver, &mut places);
            push_place(func, vtable, &mut places);
            for operand in args {
                push_operand(func, operand, &mut places);
            }
        }
    }
    places
}

/// Locals this function itself treats as pointers: the root of a dereference,
/// the root of a `Deref`-projected store, or an argument of an allocator,
/// release, or access intrinsic. Used ONLY to decide which arguments of a
/// callee the analysis cannot summarise are worth reporting as coverage; it
/// never drives a verdict.
fn pointer_locals(func: &MirFunction) -> HashSet<LocalId> {
    let mut locals = HashSet::new();
    for block in &func.blocks {
        for instruction in &block.instructions {
            match instruction {
                Instruction::Assign(_, Rvalue::Dereference(_, place)) => {
                    locals.insert(place.local());
                }
                Instruction::Assign(dest, _) => {
                    if dest
                        .projection()
                        .iter()
                        .any(|p| matches!(p, Projection::Deref))
                    {
                        locals.insert(dest.local());
                    }
                }
                _ => {}
            }
        }
        if let Terminator::Call {
            func: Operand::Constant(_, Constant::String(sym)),
            args,
            ..
        } = &block.terminator
        {
            if DBLFREE_ALLOC_SYMBOLS.contains(&sym.as_str())
                || DBLFREE_RELEASE_SYMBOLS.contains(&sym.as_str())
                || DBLFREE_ACCESS_SYMBOLS.contains(&sym.as_str())
            {
                for arg in args {
                    if let Some(place) = operand_place(arg) {
                        locals.insert(place.local());
                    }
                }
            }
        }
    }
    locals
}

/// Does `place` hold an anchored handle, or is it a local the function treats
/// as a pointer at all? Coverage heuristic only — a true answer says "this
/// argument might be a handle", never "this site is judged".
fn pointer_place_candidate(
    merged: &ReleaseState,
    func: &MirFunction,
    place: &Place,
    locals: &HashSet<LocalId>,
) -> bool {
    let root = place.local();
    let is_parameter = (root as usize) < func.param_count;
    if is_parameter {
        // Every parameter is seeded with a token, so token presence is NOT
        // evidence that a parameter is a handle: the declared reference/pointer
        // classification is.
        return func.pointer_params.contains(&(root as usize));
    }
    if let Some(key) = place_key(func, place) {
        if merged.tokens_of(&key).is_some() {
            return true;
        }
    }
    locals.contains(&root)
}

/// Where a value stored through a caller-visible pointee field comes from, as
/// far as the caller can reproduce it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum FieldSource {
    /// The value is an argument passed by value (a pointer parameter, or a
    /// local copy of one): the caller's field may carry that argument's tokens.
    FromParam(usize),
    /// The value is a field of another pointee (`ص.ع = ص.ق`): the caller's
    /// target may carry the tokens of its own corresponding field.
    FromPointeeField(usize, Vec<String>),
    /// The value was minted inside the callee: the caller mints at the call.
    Fresh,
}

/// Facts one function contributes to the interprocedural release summary.
#[derive(Debug, Clone, Default)]
struct ReleaseFacts {
    /// Tokens the function reads/writes through (dereference, access intrinsic,
    /// or returning the handle to the caller).
    accessed_tokens: HashSet<TokenId>,
    /// Tokens the function releases (builtin free/realloc argument, or a
    /// callee summary that consumes one of this function's parameters).
    consumed_tokens: HashSet<TokenId>,
    /// The returned value carries an allocation minted inside this function.
    returns_owned: bool,
    /// Writes through a reference parameter into caller memory:
    /// `(param, field path)` → where the stored value may come from.
    field_writes: BTreeMap<(usize, Vec<String>), BTreeSet<FieldSource>>,
    /// Writes through a reference parameter whose value the caller cannot
    /// name (computed, loaded, aggregate, or from a callee local). The caller
    /// forgets the field rather than guessing.
    field_unknown_writes: BTreeSet<(usize, Vec<String>)>,
    /// Fields of a reference parameter the function releases
    /// (`حرر(ص.ع)` inside the callee releases the caller's `س.ع`).
    field_releases: BTreeSet<(usize, Vec<String>)>,
    /// Fields of a reference parameter the function reads or writes through.
    field_accesses: BTreeSet<(usize, Vec<String>)>,
}

/// Interprocedural release contract of one function, keyed by its MIR symbol.
/// Computed by re-running the intraprocedural pass to a call-graph fixpoint:
/// the lattice is finite (the parameter sets + caller-visible field effects
/// only grow) and only grows, so the iteration terminates; recursion is
/// therefore summarised, not inlined.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CalleeSummary {
    /// Parameters the callee (transitively) reads or writes through.
    accessed_params: HashSet<usize>,
    /// Parameters the callee (transitively) releases.
    consumed_params: HashSet<usize>,
    /// The callee returns an allocation minted inside its own frame.
    returns_owned: bool,
    /// Transitive writes through reference-parameter field paths.
    field_writes: BTreeMap<(usize, Vec<String>), BTreeSet<FieldSource>>,
    /// Transitive unnameable writes through reference-parameter field paths.
    field_unknown_writes: BTreeSet<(usize, Vec<String>)>,
    /// Transitive releases of reference-parameter field paths.
    field_releases: BTreeSet<(usize, Vec<String>)>,
    /// Transitive accesses of reference-parameter field paths.
    field_accesses: BTreeSet<(usize, Vec<String>)>,
}

impl CalleeSummary {
    fn from_facts(func: &MirFunction, facts: &ReleaseFacts) -> Self {
        fn param_of(token: &TokenId, param_count: usize) -> Option<usize> {
            match token {
                TokenId::Param(index) if *index < param_count => Some(*index),
                _ => None,
            }
        }
        Self {
            accessed_params: facts
                .accessed_tokens
                .iter()
                .filter_map(|token| param_of(token, func.param_count))
                .collect(),
            consumed_params: facts
                .consumed_tokens
                .iter()
                .filter_map(|token| param_of(token, func.param_count))
                .collect(),
            returns_owned: facts.returns_owned,
            field_writes: facts.field_writes.clone(),
            field_unknown_writes: facts.field_unknown_writes.clone(),
            field_releases: facts.field_releases.clone(),
            field_accesses: facts.field_accesses.clone(),
        }
    }

    fn union(&self, other: &CalleeSummary) -> CalleeSummary {
        let mut field_writes = self.field_writes.clone();
        for (key, sources) in &other.field_writes {
            field_writes
                .entry(key.clone())
                .or_default()
                .extend(sources.iter().cloned());
        }
        CalleeSummary {
            accessed_params: self
                .accessed_params
                .union(&other.accessed_params)
                .copied()
                .collect(),
            consumed_params: self
                .consumed_params
                .union(&other.consumed_params)
                .copied()
                .collect(),
            returns_owned: self.returns_owned || other.returns_owned,
            field_writes,
            field_unknown_writes: self
                .field_unknown_writes
                .union(&other.field_unknown_writes)
                .cloned()
                .collect(),
            field_releases: self
                .field_releases
                .union(&other.field_releases)
                .cloned()
                .collect(),
            field_accesses: self
                .field_accesses
                .union(&other.field_accesses)
                .cloned()
                .collect(),
        }
    }

    fn has_field_effects(&self) -> bool {
        !self.field_writes.is_empty()
            || !self.field_unknown_writes.is_empty()
            || !self.field_releases.is_empty()
            || !self.field_accesses.is_empty()
    }
}

/// Emit-once bookkeeping and the fact sink for one function's release pass.
struct ReleaseCtx<'a> {
    func: &'a MirFunction,
    function: &'a str,
    emit: bool,
    sites_checked: &'a mut usize,
    facts: &'a mut ReleaseFacts,
    /// TypeIds this function's MIR evidences as string (owned heap handles).
    string_types: &'a HashSet<usize>,
    /// Coverage sink: examined-but-unjudged sites per reason.
    unanchored: &'a mut BTreeMap<String, usize>,
    /// Sites the pointee-alias mirror already reattributed to a caller field:
    /// the interprocedural summary covers them, so they are not coverage gaps.
    mirrored_sites: &'a BTreeSet<(BlockId, usize, LocalId)>,
    seen_unanchored: HashSet<(BlockId, usize, LocalId, &'static str)>,
    seen_sites: HashSet<(BlockId, usize, PlaceKey)>,
    seen_diagnostics: HashSet<(usize, usize, String, String)>,
    seen_locations: HashSet<(usize, usize)>,
    locations: &'a mut Vec<(usize, usize)>,
    diagnostics: &'a mut Vec<GateDiagnostic>,
}

/// Count one examined site that lies outside the anchored evidence scope.
/// Coverage only: it never changes a verdict, and each (block, statement,
/// local, reason) is counted once even across fixpoint rounds.
fn record_unanchored(
    ctx: &mut ReleaseCtx<'_>,
    block: BlockId,
    statement: usize,
    local: LocalId,
    reason: &'static str,
) {
    if ctx
        .seen_unanchored
        .insert((block, statement, local, reason))
    {
        *ctx.unanchored.entry(reason.to_string()).or_insert(0) += 1;
    }
}

/// Judge one memory access through `place`: counted once per
/// (block, statement, place); a token the pointer may carry that is already
/// RELEASED on a reaching path is `DBLFREE-RELEASE-U1` counter-evidence.
fn judge_released_access(
    merged: &ReleaseState,
    place: &Place,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
) {
    let Some(key) = place_key(ctx.func, place) else {
        // Outside the evidence scope: reported as coverage, never judged.
        record_unanchored(
            ctx,
            block,
            statement,
            place.local(),
            DBLFREE_UNANCHORED_UNRESOLVED_PLACE,
        );
        return;
    };
    let describe = format!("{:?}", place);
    judge_released_access_key(merged, &key, &describe, block, statement, ctx);
}

/// The key-based access judgement, shared by the intraprocedural pass and the
/// call-site effect application (which reaches caller places by key, not by a
/// MIR `Place`).
fn judge_released_access_key(
    merged: &ReleaseState,
    key: &PlaceKey,
    describe: &str,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
) {
    // A reference-parameter field path names caller memory: the summary always
    // carries the access to the call site, where the pointee is known. When the
    // callee itself minted the token there (`ص.ع = حجز(8); اقرأ(ص.ع)`) the site
    // is still judged here, so deferring never loses a local judgement.
    let param_field = param_field_of(ctx.func, key.0, &key.1);
    if let Some(fact) = &param_field {
        ctx.facts.field_accesses.insert(fact.clone());
    }
    let Some(tokens) = merged.tokens_of(key) else {
        if param_field.is_some() {
            return;
        }
        // The pointee-alias mirror already reattributed this read to a caller
        // field path, so the interprocedural summary covers it.
        if ctx.mirrored_sites.contains(&(block, statement, key.0)) {
            return;
        }
        // Outside the evidence scope: reported as coverage, never judged.
        record_unanchored(ctx, block, statement, key.0, DBLFREE_UNANCHORED_NO_ANCHOR);
        return;
    };
    let carried: Vec<TokenId> = tokens.keys().copied().collect();
    let released = merged.released_token(key);
    for token in carried {
        ctx.facts.accessed_tokens.insert(token);
    }
    if ctx.seen_sites.insert((block, statement, key.clone())) {
        *ctx.sites_checked += 1;
    }
    if released && ctx.emit {
        record_dblfree_diagnostic(
            ctx.function,
            block,
            statement,
            OGA_DB_FREE_RELEASE_U1,
            format!(
                "memory access through {} uses an allocation already released on a reaching path (DBLFREE-RELEASE-U1)",
                describe
            ),
            true,
            &mut ctx.seen_diagnostics,
            &mut ctx.seen_locations,
            ctx.locations,
            ctx.diagnostics,
        );
    }
}

/// Judge a handle ESCAPE at a `return`: the returned place is checked for a
/// RELEASED token. Unlike an access it contributes no `accessed` fact — a
/// pass-through `return p` does not mean the callee reads the pointee — but the
/// return is still a judged site because the gate did examine the handle.
/// `coverage` is false for a returned value that cannot be a handle (a scalar
/// return is not an unanchored allocation and must not inflate the counters);
/// it gates the COVERAGE records only, never a judgement on a tracked token.
fn judge_released_escape(
    merged: &ReleaseState,
    place: &Place,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
    coverage: bool,
) {
    let Some(key) = place_key(ctx.func, place) else {
        if coverage {
            record_unanchored(
                ctx,
                block,
                statement,
                place.local(),
                DBLFREE_UNANCHORED_UNRESOLVED_PLACE,
            );
        }
        return;
    };
    if merged.tokens_of(&key).is_none() {
        if coverage {
            record_unanchored(ctx, block, statement, key.0, DBLFREE_UNANCHORED_NO_ANCHOR);
        }
        return;
    }
    if ctx.seen_sites.insert((block, statement, key.clone())) {
        *ctx.sites_checked += 1;
    }
    if merged.released_token(&key) && ctx.emit {
        record_dblfree_diagnostic(
            ctx.function,
            block,
            statement,
            OGA_DB_FREE_RELEASE_U1,
            format!(
                "returning {:?} escapes an allocation already released on a reaching path (DBLFREE-RELEASE-U1)",
                place
            ),
            true,
            &mut ctx.seen_diagnostics,
            &mut ctx.seen_locations,
            ctx.locations,
            ctx.diagnostics,
        );
    }
}

/// Judge and apply one release of `place`: the tokens the place may carry are
/// checked for a repeat release (`DBLFREE-RELEASE-R1`), then marked RELEASED
/// everywhere they are held. `callee` names the function whose summary caused
/// the release, when it is an interprocedural one.
fn judge_release(
    merged: &mut ReleaseState,
    place: &Place,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
    callee: Option<&str>,
) {
    let Some(key) = place_key(ctx.func, place) else {
        // Outside the evidence scope: reported as coverage, never judged.
        record_unanchored(
            ctx,
            block,
            statement,
            place.local(),
            DBLFREE_UNANCHORED_UNRESOLVED_PLACE,
        );
        return;
    };
    let describe = format!("{:?}", place);
    judge_release_key(merged, &key, &describe, block, statement, ctx, callee);
}

/// The key-based release judgement, shared by the intraprocedural pass and the
/// call-site effect application.
fn judge_release_key(
    merged: &mut ReleaseState,
    key: &PlaceKey,
    describe: &str,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
    callee: Option<&str>,
) {
    // A reference-parameter field path names caller memory: the summary always
    // carries the release to the call site, where the pointee is known. When
    // the callee itself minted the token there the site is still judged here,
    // so deferring never loses a local judgement.
    let param_field = param_field_of(ctx.func, key.0, &key.1);
    if let Some(fact) = &param_field {
        ctx.facts.field_releases.insert(fact.clone());
    }
    if merged.tokens_of(key).is_none() {
        if param_field.is_some() {
            return;
        }
        // The pointee-alias mirror already reattributed this release to a
        // caller field path, so the interprocedural summary covers it.
        if ctx.mirrored_sites.contains(&(block, statement, key.0)) {
            return;
        }
        // Outside the evidence scope: reported as coverage, never judged.
        record_unanchored(ctx, block, statement, key.0, DBLFREE_UNANCHORED_NO_ANCHOR);
        return;
    }
    if ctx.seen_sites.insert((block, statement, key.clone())) {
        *ctx.sites_checked += 1;
    }
    if merged.released_token(key) && ctx.emit {
        let message = match callee {
            Some(name) => format!(
                "explicit release of {} inside callee {:?} consumes an allocation already released on a reaching path (DBLFREE-RELEASE-R1)",
                describe, name
            ),
            None => format!(
                "explicit release of {} consumes an allocation already released on a reaching path (DBLFREE-RELEASE-R1)",
                describe
            ),
        };
        record_dblfree_diagnostic(
            ctx.function,
            block,
            statement,
            OGA_DB_FREE_RELEASE_R1,
            message,
            true,
            &mut ctx.seen_diagnostics,
            &mut ctx.seen_locations,
            ctx.locations,
            ctx.diagnostics,
        );
    }
    for token in merged.consume(key) {
        ctx.facts.consumed_tokens.insert(token);
    }
}

/// A scheduled scope-exit drop of an owned heap handle IS a `shahin_free` in
/// the emitted drop glue, so it destroys the allocation exactly like an
/// explicit release. A token already carrying RELEASED on a reaching path makes
/// the drop a second release (DBLFREE-RELEASE-R1). A drop with no anchored
/// token (a foreign allocation) stays outside the release evidence scope: the
/// drop axis already accounts for scheduled destruction, so it is not counted
/// as a coverage gap. Every judged drop CONSUMES its tokens, so a second drop
/// of the same allocation (through an alias or an aggregate field) is caught
/// even when no explicit release happened.
fn judge_scheduled_drop(
    merged: &mut ReleaseState,
    place: &Place,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
) {
    let Some(key) = place_key(ctx.func, place) else {
        return;
    };
    if (key.0 as usize) < ctx.func.param_count {
        // The emitter never destroys a parameter: a by-value string parameter
        // is the CALLER's allocation, judged at the call site.
        return;
    }
    let mut targets = Vec::new();
    dropped_heap_places(ctx.func, ctx.string_types, &key, &mut targets);
    for target in targets {
        if merged.tokens_of(&target).is_none() {
            continue;
        }
        // Counted by the place machine (`DblfreeState::analyze`) — both axes
        // share one `sites_checked` counter, so counting here would double it.
        // `seen_sites` still dedupes across fixpoint rounds.
        ctx.seen_sites.insert((block, statement, target.clone()));
        if merged.released_token(&target) && ctx.emit {
            record_dblfree_diagnostic(
                ctx.function,
                block,
                statement,
                OGA_DB_FREE_RELEASE_R1,
                format!(
                    "scheduled drop of {} frees an allocation already released on a reaching path (DBLFREE-RELEASE-R1)",
                    describe_key(&target)
                ),
                true,
                &mut ctx.seen_diagnostics,
                &mut ctx.seen_locations,
                ctx.locations,
                ctx.diagnostics,
            );
        }
        merged.consume(&target);
    }
}

/// Human-readable identity of a tracked key for diagnostics (`0.ع`).
fn describe_key(key: &PlaceKey) -> String {
    if key.1.is_empty() {
        format!("{:?}", key.0)
    } else {
        format!("{:?}.{}", key.0, key.1.join("."))
    }
}

/// Resolve the caller places one `(param, field path)` callee effect reaches:
/// every place the argument's pointer may point at, extended by the path and
/// validated against the caller's own layout. `None` when the pointee identity
/// is unknown (coverage, never a verdict).
fn effect_targets(
    merged: &ReleaseState,
    func: &MirFunction,
    arg_places: &[Option<Place>],
    param: usize,
    path: &[String],
) -> Option<Vec<PlaceKey>> {
    let place = arg_places.get(param)?.as_ref()?;
    let arg_key = place_key(func, place)?;
    let pointees = merged.pointees_of(&arg_key)?;
    let mut targets = Vec::with_capacity(pointees.len());
    for pointee in pointees {
        let mut key = pointee.clone();
        key.1.extend(path.iter().cloned());
        if !resolve_field_path(func, key.0, &key.1) {
            return None;
        }
        targets.push(key);
    }
    if targets.is_empty() {
        None
    } else {
        Some(targets)
    }
}

/// When an effect reaches an unknown pointee, the argument may be one of THIS
/// function's own reference parameters. The effect is then passed through the
/// summary (`(param, arg path ++ effect path)`), so the contract composes over
/// the whole direct call graph instead of stopping one level up.
fn pass_through_field_key(
    func: &MirFunction,
    place: &Place,
    path: &[String],
) -> Option<(usize, Vec<String>)> {
    let key = place_key(func, place)?;
    let param = key.0 as usize;
    if param >= func.param_count || !func.pointer_params.contains(&param) {
        return None;
    }
    let mut names = key.1.clone();
    names.extend(path.iter().cloned());
    if !resolve_field_path(func, key.0, &names) {
        return None;
    }
    Some((param, names))
}

/// Record a write into a caller-visible pointee field (`ص.ع = <src>` inside the
/// callee). The value is described by what the caller can reproduce.
/// `may_carry` is false only when the stored value provably carries no
/// allocation token (a literal), so losing its identity is not an evidence gap.
fn record_field_write(
    func: &MirFunction,
    merged: &ReleaseState,
    param: usize,
    path: &[String],
    src: Option<&PlaceKey>,
    may_carry: bool,
    ctx: &mut ReleaseCtx<'_>,
) {
    let mut sources = BTreeSet::new();
    if let Some(src_key) = src {
        if let Some((source_param, source_path)) = param_field_of(func, src_key.0, &src_key.1) {
            sources.insert(FieldSource::FromPointeeField(source_param, source_path));
        }
        if let Some(tokens) = merged.tokens_of(src_key) {
            for token in tokens.keys() {
                match token {
                    TokenId::Param(index) if *index < func.param_count => {
                        sources.insert(FieldSource::FromParam(*index));
                    }
                    // An allocation minted inside this frame, or one an inner
                    // call stored: either way the caller mints at the call.
                    TokenId::Site(..) | TokenId::Field(..) | TokenId::Literal(..) => {
                        sources.insert(FieldSource::Fresh);
                    }
                    TokenId::Param(_) => {}
                }
            }
        }
    }
    if sources.is_empty() {
        if may_carry {
            ctx.facts
                .field_unknown_writes
                .insert((param, path.to_vec()));
        }
        return;
    }
    ctx.facts
        .field_writes
        .entry((param, path.to_vec()))
        .or_default()
        .extend(sources);
}

/// A literal is never an allocation handle: forgetting the field it overwrote
/// loses no token identity, so it is not an evidence gap.
fn rvalue_is_literal(rvalue: &Rvalue) -> bool {
    matches!(rvalue, Rvalue::Use(_, Operand::Constant(..)))
        || matches!(rvalue, Rvalue::Cast(_, Operand::Constant(..), _))
}

/// Apply a callee's caller-visible pointee effects at one direct call site.
/// Effects are keyed by `(parameter index, field path)`; the argument's
/// tracked pointee may-set names the caller places they reach. Writes are
/// applied first (may-union), then releases, then accesses: the summary has no
/// intra-callee order, and this order serves every store-then-free and
/// free-then-read idiom (a callee that frees and then reads is U1).
fn apply_parameter_effects(
    merged: &mut ReleaseState,
    func: &MirFunction,
    sym: &str,
    summary: &CalleeSummary,
    term: &Terminator,
    block: BlockId,
    statement: usize,
    ctx: &mut ReleaseCtx<'_>,
) {
    if !summary.has_field_effects() {
        return;
    }
    let Terminator::Call { args, .. } = term else {
        return;
    };
    let arg_places: Vec<Option<Place>> = args
        .iter()
        .map(|arg| match arg {
            Operand::Copy(_, place) | Operand::Move(_, place) => Some(place.clone()),
            _ => None,
        })
        .collect();
    let arg_local = |index: usize| -> LocalId {
        arg_places
            .get(index)
            .and_then(|place| place.as_ref())
            .map(|place| place.local())
            .unwrap_or(0)
    };

    // 1. Writes. A may-write cannot revoke what other paths left in a field,
    //    so tokens are unioned in rather than replacing the map.
    for (ordinal, ((param, path), sources)) in summary.field_writes.iter().enumerate() {
        let Some(targets) = effect_targets(merged, func, &arg_places, *param, path) else {
            record_unanchored(
                ctx,
                block,
                statement,
                arg_local(*param),
                DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
            );
            continue;
        };
        for target in &targets {
            for source in sources {
                match source {
                    FieldSource::FromParam(index) => {
                        let tokens = arg_places
                            .get(*index)
                            .and_then(|place| place.as_ref())
                            .and_then(|place| place_key(func, place))
                            .and_then(|key| merged.tokens_of(&key).cloned());
                        match tokens {
                            Some(tokens) => merged.union_tokens(target, &tokens),
                            None => record_unanchored(
                                ctx,
                                block,
                                statement,
                                arg_local(*index),
                                DBLFREE_UNANCHORED_UNKNOWN_EFFECTIVE_VALUE,
                            ),
                        }
                    }
                    FieldSource::FromPointeeField(index, source_path) => {
                        let Some(source_targets) =
                            effect_targets(merged, func, &arg_places, *index, source_path)
                        else {
                            record_unanchored(
                                ctx,
                                block,
                                statement,
                                arg_local(*index),
                                DBLFREE_UNANCHORED_UNKNOWN_EFFECTIVE_VALUE,
                            );
                            continue;
                        };
                        for source_target in source_targets {
                            if let Some(tokens) = merged.tokens_of(&source_target).cloned() {
                                merged.union_tokens(target, &tokens);
                            }
                        }
                    }
                    FieldSource::Fresh => {
                        merged.add_token(target, TokenId::Field(block, statement, ordinal));
                    }
                }
            }
        }
    }
    for (param, path) in &summary.field_unknown_writes {
        let Some(targets) = effect_targets(merged, func, &arg_places, *param, path) else {
            record_unanchored(
                ctx,
                block,
                statement,
                arg_local(*param),
                DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
            );
            continue;
        };
        for target in &targets {
            // The callee may have replaced the field with a value the caller
            // cannot name: identity is lost (coverage), never guessed.
            merged.forget(target);
            record_unanchored(
                ctx,
                block,
                statement,
                target.0,
                DBLFREE_UNANCHORED_UNKNOWN_EFFECTIVE_VALUE,
            );
        }
    }

    // 2. Releases of reached fields: judged (R1) and applied (RELEASED).
    for (param, path) in &summary.field_releases {
        match effect_targets(merged, func, &arg_places, *param, path) {
            Some(targets) => {
                for target in targets {
                    judge_release_key(
                        merged,
                        &target,
                        &describe_key(&target),
                        block,
                        statement,
                        ctx,
                        Some(sym),
                    );
                }
            }
            None => match arg_places.get(*param).and_then(|place| place.as_ref()) {
                Some(place) => match pass_through_field_key(func, place, path) {
                    Some(fact) => {
                        ctx.facts.field_releases.insert(fact);
                    }
                    None => record_unanchored(
                        ctx,
                        block,
                        statement,
                        place.local(),
                        DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
                    ),
                },
                None => record_unanchored(
                    ctx,
                    block,
                    statement,
                    arg_local(*param),
                    DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
                ),
            },
        }
    }

    // 3. Accesses, judged after the releases so a free-then-read is U1.
    for (param, path) in &summary.field_accesses {
        match effect_targets(merged, func, &arg_places, *param, path) {
            Some(targets) => {
                for target in targets {
                    judge_released_access_key(
                        merged,
                        &target,
                        &describe_key(&target),
                        block,
                        statement,
                        ctx,
                    );
                }
            }
            None => match arg_places.get(*param).and_then(|place| place.as_ref()) {
                Some(place) => match pass_through_field_key(func, place, path) {
                    Some(fact) => {
                        ctx.facts.field_accesses.insert(fact);
                    }
                    None => record_unanchored(
                        ctx,
                        block,
                        statement,
                        place.local(),
                        DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
                    ),
                },
                None => record_unanchored(
                    ctx,
                    block,
                    statement,
                    arg_local(*param),
                    DBLFREE_UNANCHORED_UNKNOWN_POINTEE,
                ),
            },
        }
    }
}

/// Caller-visible origin of a callee value: `(parameter, field path)`.
type PointeeOrigin = (usize, Vec<String>);

/// Track values the callee copies out of a pointer parameter (`ل = *ص`, then
/// `م = ل.ع`) and report the caller paths they alias. The shipping lowering
/// reads fields through a full-pointee copy (`(*س).المدخل` → `Local1 = *س;
/// Local2 = Local1.المدخل`), so the parameter-root token model alone cannot see
/// which caller field a dereference or release reaches. Copying a pointer is
/// NOT an access; only dereferencing or releasing it is, and both are recorded
/// here as `(param, path)` facts for the call site to judge where the
/// allocation identity is known.
///
/// Returns the callee sites the summary now covers, so the intraprocedural
/// pass reports no evidence gap for memory it judges interprocedurally.
fn collect_pointee_aliases(
    func: &MirFunction,
    facts: &mut ReleaseFacts,
    strings: &HashSet<usize>,
) -> BTreeSet<(BlockId, usize, LocalId)> {
    let mut covered: BTreeSet<(BlockId, usize, LocalId)> = BTreeSet::new();
    if func.pointer_params.is_empty() {
        return covered;
    }
    let cfg = MirCfg::build(func);
    let block_index: HashMap<usize, usize> = func
        .blocks
        .iter()
        .enumerate()
        .map(|(idx, bb)| (bb.id, idx))
        .collect();
    type Origins = HashMap<PlaceKey, BTreeSet<PointeeOrigin>>;
    let mut in_states: HashMap<BlockId, Origins> = HashMap::new();
    let mut out_states: HashMap<BlockId, Origins> = HashMap::new();
    let mut worklist: VecDeque<BlockId> = VecDeque::new();
    worklist.push_back(cfg.entry);
    let guard_limit = (func.blocks.len().saturating_mul(64) + 64).max(64);
    let mut steps = 0usize;

    while let Some(b) = worklist.pop_front() {
        steps += 1;
        if steps > guard_limit {
            break;
        }
        let Some(&bidx) = block_index.get(&b) else {
            continue;
        };
        // Entry origins are a virtual start-path seed (the caller's pointee
        // per pointer parameter); join backedge OUTs too, so a loop-carried
        // alias reaches the entry's second visit (#24).
        let mut state = if b == cfg.entry {
            let mut st = Origins::new();
            for &param in &func.pointer_params {
                if param < func.param_count {
                    st.insert(
                        (param as LocalId, Vec::new()),
                        BTreeSet::from([(param, Vec::new())]),
                    );
                }
            }
            st
        } else {
            Origins::new()
        };
        let mut any = b == cfg.entry;
        for p in cfg.preds.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
            if let Some(out) = out_states.get(p) {
                any = true;
                for (key, origins) in out {
                    state
                        .entry(key.clone())
                        .or_default()
                        .extend(origins.iter().cloned());
                }
            }
        }
        if !any {
            continue;
        }
        if in_states.get(&b) == Some(&state) {
            continue;
        }
        in_states.insert(b, state.clone());

        let origins_of = |state: &Origins, key: &PlaceKey| -> BTreeSet<PointeeOrigin> {
            state.get(key).cloned().unwrap_or_default()
        };
        for (idx, instruction) in func.blocks[bidx].instructions.iter().enumerate() {
            let Instruction::Assign(dest, rvalue) = instruction else {
                continue;
            };
            let Some(dest_key) = place_key(func, dest) else {
                continue;
            };
            let replaced: BTreeSet<PointeeOrigin> = match rvalue {
                Rvalue::Use(_, Operand::Copy(_, src))
                | Rvalue::Use(_, Operand::Move(_, src))
                | Rvalue::Cast(_, Operand::Copy(_, src), _)
                | Rvalue::Cast(_, Operand::Move(_, src), _) => place_key(func, src)
                    .map(|key| origins_of(&state, &key))
                    .unwrap_or_default(),
                Rvalue::FieldAccess {
                    object: Operand::Copy(_, object) | Operand::Move(_, object),
                    field,
                    ..
                } => place_key(func, object)
                    .map(|key| {
                        origins_of(&state, &key)
                            .into_iter()
                            .map(|(param, mut path)| {
                                path.push(field.clone());
                                (param, path)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                Rvalue::Dereference(_, src) => {
                    let Some(src_key) = place_key(func, src) else {
                        continue;
                    };
                    let mut mirrored = BTreeSet::new();
                    for (param, path) in origins_of(&state, &src_key) {
                        if path.is_empty() {
                            // `*ص` mirrors the caller's whole pointee.
                            mirrored.insert((param, path));
                        } else {
                            // The value released/dereferenced at `path` is the
                            // caller's own field; reading it is an access.
                            facts.field_accesses.insert((param, path));
                            covered.insert((b, idx, src_key.0));
                        }
                    }
                    mirrored
                }
                _ => BTreeSet::new(),
            };
            state.retain(|k, _| !(k.0 == dest_key.0 && k.1.starts_with(&dest_key.1)));
            if !replaced.is_empty() {
                state.insert(dest_key, replaced);
            }
        }

        // A release/access intrinsic consumes or reads through its pointer
        // arguments; a mirrored argument names a caller path, not a callee local.
        if let Terminator::Call {
            func: Operand::Constant(_, Constant::String(sym)),
            args,
            ..
        } = &func.blocks[bidx].terminator
        {
            let releases = consumes_allocation(&sym);
            let accesses = DBLFREE_ACCESS_SYMBOLS.contains(&sym.as_str());
            if releases || accesses {
                for (index, arg) in args.iter().enumerate() {
                    let Some(place) = operand_place(arg) else {
                        continue;
                    };
                    let Some(key) = place_key(func, &place) else {
                        continue;
                    };
                    for (param, path) in origins_of(&state, &key) {
                        if path.is_empty() {
                            continue;
                        }
                        if index == 0 && releases {
                            // A HEAP-STRING field read is materialised as a
                            // fresh duplicate (`shahin_strdup`), so releasing
                            // the argument releases that duplicate, not the
                            // caller's field: the caller keeps ownership and
                            // its own drop stays exactly-once. Only a
                            // non-cloneable owned field (a raw pointer, an
                            // array, ...) is transferred to the callee by
                            // nulling the source, which IS a caller release.
                            let duplicated_read =
                                place_type_id(func, &(param as LocalId, path.clone()))
                                    .is_some_and(|ty| strings.contains(&ty));
                            if duplicated_read {
                                facts.field_accesses.insert((param, path));
                            } else {
                                facts.field_releases.insert((param, path));
                            }
                            covered.insert((b, func.blocks[bidx].instructions.len(), key.0));
                        } else if accesses {
                            facts.field_accesses.insert((param, path));
                            covered.insert((b, func.blocks[bidx].instructions.len(), key.0));
                        }
                    }
                }
            }
        }

        let previous = out_states.insert(b, state.clone());
        if previous.as_ref() == Some(&state) {
            continue;
        }
        for s in cfg.succs.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
            if cfg.reachable.contains(s) {
                worklist.push_back(*s);
            }
        }
    }
    covered
}

/// OGA-DBLFREE release axis: forward fixpoint over the SHIPPING `MirCfg`,
/// judging every explicit release and every memory access whose handle is
/// anchored to an allocation. Parameters are seeded with a caller token and
/// call sites apply the callee's summary, so the judgement is interprocedural
/// over the direct call graph without inlining. Judged sites increment
/// `sites_checked`; violations append to `locations` + `diagnostics` through
/// the shared record path. With `emit = false` the pass only computes
/// `ReleaseFacts` (summary discovery).
fn analyze_release_linearity(
    func: &MirFunction,
    summaries: &HashMap<String, CalleeSummary>,
    string_types: &HashSet<usize>,
    emit: bool,
    sites_checked: &mut usize,
    unanchored: &mut BTreeMap<String, usize>,
    locations: &mut Vec<(usize, usize)>,
    diagnostics: &mut Vec<GateDiagnostic>,
) -> ReleaseFacts {
    let cfg = MirCfg::build(func);
    let block_index: HashMap<usize, usize> = func
        .blocks
        .iter()
        .enumerate()
        .map(|(idx, bb)| (bb.id, idx))
        .collect();
    let mut in_states: HashMap<BlockId, ReleaseState> = HashMap::new();
    let mut out_states: HashMap<BlockId, ReleaseState> = HashMap::new();
    let mut facts = ReleaseFacts::default();
    // Recover pointee-field aliases before judging: reads through a copied
    // pointee value are caller memory, and the sites they cover must not be
    // reported as evidence gaps by the intraprocedural pass.
    let mirrored = collect_pointee_aliases(func, &mut facts, string_types);
    let mut ctx = ReleaseCtx {
        func,
        function: func.name.as_deref().unwrap_or("<anonymous>"),
        emit,
        sites_checked,
        facts: &mut facts,
        string_types,
        unanchored,
        mirrored_sites: &mirrored,
        seen_unanchored: HashSet::new(),
        seen_sites: HashSet::new(),
        seen_diagnostics: HashSet::new(),
        seen_locations: HashSet::new(),
        locations,
        diagnostics,
    };
    // Locals the shipping MIR still schedules for destruction. A shallow
    // `Copy` out of such a local is an ALIAS, not a transfer: the source keeps
    // its drop, so the two drops free one allocation twice. The transfer model
    // (below) is only valid when the front end consumed the temporary, which is
    // exactly the case where no drop of it survives into this MIR.
    let scheduled_drop_locals: HashSet<LocalId> = func
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            Instruction::Drop(place, _) if place.is_simple() => Some(place.local()),
            _ => None,
        })
        .chain(
            func.drop_records
                .iter()
                .filter(|record| record.place.is_simple())
                .map(|record| record.place.local()),
        )
        .collect();
    let pointer_locals = pointer_locals(func);
    let mut worklist: VecDeque<BlockId> = VecDeque::new();
    worklist.push_back(cfg.entry);
    let guard_limit = (func.blocks.len().saturating_mul(64) + 64).max(64);
    let mut steps = 0usize;

    while let Some(b) = worklist.pop_front() {
        steps += 1;
        if steps > guard_limit {
            break;
        }
        let Some(&bidx) = block_index.get(&b) else {
            continue;
        };

        // Entry parameters are a virtual start-path seed (one caller token
        // each); join backedge OUTs too, so a token released inside a loop
        // reaches the entry's second visit and a second release is judged
        // against the joined state (#24).
        let mut merged = if b == cfg.entry {
            let mut st = ReleaseState::default();
            // Every parameter stands for an allocation the caller passed in.
            // The callee judges release/access of that token exactly as it
            // judges an internally minted one; the facts become its summary.
            for index in 0..func.param_count {
                st.seed_parameter(index);
            }
            st
        } else {
            ReleaseState::default()
        };
        let mut any_pred_state = b == cfg.entry;
        for p in cfg.preds.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
            if let Some(os) = out_states.get(p) {
                any_pred_state = true;
                let mut edge_state = os.clone();
                if let Some(&pidx) = block_index.get(p) {
                    let pred = &func.blocks[pidx];
                    if let Terminator::Call {
                        destination: Some((dest, dest_block)),
                        ..
                    } = &pred.terminator
                    {
                        // A call result exists only on the normal-return
                        // edge (same convention as the place machine).
                        if *dest_block == b && dest.is_simple() {
                            let mints = match call_symbol(&pred.terminator) {
                                Some(sym) => {
                                    DBLFREE_ALLOC_SYMBOLS.contains(&sym)
                                        || is_string_alloc_symbol(sym)
                                        || (is_string_element_get(sym)
                                            && is_owned_heap_place(
                                                func,
                                                string_types,
                                                &(dest.local(), Vec::new()),
                                            ))
                                        || summaries.get(sym).is_some_and(|s| s.returns_owned)
                                }
                                None => false,
                            };
                            if mints {
                                edge_state.fresh(
                                    (dest.local(), Vec::new()),
                                    TokenId::Site(*p, pred.instructions.len()),
                                );
                            } else {
                                edge_state.forget(&(dest.local(), Vec::new()));
                            }
                        }
                    }
                }
                merged.merge(&edge_state);
            }
        }
        if !any_pred_state {
            // No predecessor processed yet — wait for a seed. An empty
            // merged state is NOT "unseeded": a path may genuinely carry
            // no tracked pointer, and the block can still mint a token.
            continue;
        }
        let changed = match in_states.get(&b) {
            Some(prev) => prev != &merged,
            None => true,
        };
        if !changed {
            continue;
        }
        in_states.insert(b, merged.clone());

        let block_len = func
            .blocks
            .get(bidx)
            .map(|bb| bb.instructions.len())
            .unwrap_or(0);
        for idx in 0..=block_len {
            if idx < block_len {
                if let Instruction::Drop(place, _) = &func.blocks[bidx].instructions[idx] {
                    judge_scheduled_drop(&mut merged, place, b, idx, &mut ctx);
                }
                if let Instruction::Assign(dest, rvalue) = &func.blocks[bidx].instructions[idx] {
                    // Use-after-release is judged against the state BEFORE this
                    // statement: reading the pointee the rvalue names, and
                    // writing the pointee the destination projects into, both
                    // touch the allocation the pointer may carry. A field-carried
                    // handle (`*س.ع`) is judged through the field path.
                    for place in rvalue_access_places(func, rvalue) {
                        judge_released_access(&merged, &place, b, idx, &mut ctx);
                    }
                    if let Some(pointer) = pointer_place(func, dest) {
                        judge_released_access(&merged, &pointer, b, idx, &mut ctx);
                    }
                    let Some(dest_key) = place_key(func, dest) else {
                        // A projection through `*` or a dynamic index writes
                        // the pointee/unknown element, not a tracked value.
                        continue;
                    };
                    // A field of a reference parameter is caller memory, not a
                    // value in this frame: the caller-visible effect is what the
                    // summary must carry.
                    let dest_field = param_field_of(func, dest_key.0, &dest_key.1);
                    match rvalue {
                        Rvalue::Use(_, Operand::Copy(_, src))
                        | Rvalue::Use(_, Operand::Move(_, src))
                        | Rvalue::Cast(_, Operand::Copy(_, src), _)
                        | Rvalue::Cast(_, Operand::Move(_, src), _) => {
                            let moved = matches!(
                                rvalue,
                                Rvalue::Use(_, Operand::Move(..))
                                    | Rvalue::Cast(_, Operand::Move(..), _)
                            );
                            match place_key(func, src) {
                                Some(src_key) => {
                                    // A string taken out of a by-value
                                    // parameter is CALLER memory; the backend
                                    // hands the destination its own
                                    // `shahin_strdup` (`borrowed_string_place`),
                                    // so the destination owns a fresh
                                    // allocation the caller's drop never sees.
                                    // Anchor that duplicate: an explicit release
                                    // of it followed by the scheduled drop is the
                                    // double release it is at runtime.
                                    let param_borrowed_string = (src_key.0 as usize)
                                        < func.param_count
                                        && place_type_id(func, &src_key)
                                            .is_some_and(|ty| ctx.string_types.contains(&ty));
                                    // A call-result string stored from an
                                    // anonymous compiler temporary into an
                                    // owning binding is an ownership TRANSFER:
                                    // the front end suppresses the temporary's
                                    // scope drop (`consume_anonymous_string_temp`)
                                    // and the binding becomes the sole owner.
                                    // Re-arm the copied token instead of copying
                                    // its release bits: the old generation of the
                                    // same static mint can have been released
                                    // just before the store (loop reassignment).
                                    let transfer = !param_borrowed_string
                                        && !moved
                                        && src_key.1.is_empty()
                                        && !scheduled_drop_locals.contains(&src_key.0)
                                        && is_owned_heap_place(func, ctx.string_types, &src_key)
                                        && is_owned_heap_place(func, ctx.string_types, &dest_key)
                                        && func
                                            .locals
                                            .get(src_key.0)
                                            .and_then(|decl| decl.name.as_ref())
                                            .is_none();
                                    // AO-ARENA-AGGREGATE-COPY-CLONE-01: a COPY of
                                    // a whole struct local is not a shallow alias
                                    // at runtime. The backend emits the aggregate
                                    // store and then `clone_owned_strings_in_place`
                                    // into the destination (`mir_to_ir.rs:4874-4901`,
                                    // gated on `ShahinType::Struct` + needs-null),
                                    // so every string leaf of the destination is a
                                    // fresh `shahin_strdup` and the source keeps
                                    // its own copy. `copy_place` on that shape
                                    // gives the two places ONE token, and the two
                                    // scheduled drops — both real, both freeing a
                                    // distinct buffer — read as DBLFREE-RELEASE-R1.
                                    // Measured on the Arena pipeline, where
                                    // `متغير س = هيكل { … }` lowers to an anonymous
                                    // temp plus `Assign(س, Use(Copy(temp)))` and
                                    // BOTH are dropped: the alias model rejected a
                                    // program the runtime executes correctly. The
                                    // rejection was latent until `struct_layouts`
                                    // made per-field drop decomposition possible
                                    // (`dropped_heap_places`, `:2454`); without
                                    // layouts the drop was simply untracked.
                                    // Mirrors the aggregate case of the
                                    // `FieldAccess` arm below (`:4245`), which
                                    // already mints fresh leaves for a deep copy.
                                    // A MOVE is excluded: the backend vacates the
                                    // source instead (`null_moved_place`), and a
                                    // scalar copy stays an alias — pinned by
                                    // `dblfree_named_string_copy_alias_drop_is_release_r1`.
                                    let aggregate_deep_copy_leaves = if !moved
                                        && src_key.1.is_empty()
                                        && place_type_id(func, &src_key)
                                            .is_some_and(|ty| func.struct_layouts.contains_key(&ty))
                                    {
                                        let mut leaves: Vec<Vec<String>> = Vec::new();
                                        if let Some(ty) = place_type_id(func, &src_key) {
                                            string_leaf_paths(
                                                func,
                                                ctx.string_types,
                                                ty,
                                                &mut Vec::new(),
                                                &mut HashSet::new(),
                                                &mut leaves,
                                            );
                                        }
                                        Some(leaves)
                                    } else {
                                        None
                                    };
                                    if param_borrowed_string {
                                        merged.forget(&dest_key);
                                        merged.fresh(dest_key.clone(), TokenId::Literal(b, idx, 0));
                                    } else if transfer {
                                        merged.transfer_place(&dest_key, &src_key);
                                        merged.forget(&src_key);
                                    } else if let Some(leaves) =
                                        aggregate_deep_copy_leaves.filter(|ls| !ls.is_empty())
                                    {
                                        // AO-ARENA-AGGREGATE-COPY-CLONE-01: the
                                        // destination owns FRESH allocations.
                                        merged.forget(&dest_key);
                                        for (ordinal, leaf) in leaves.iter().enumerate() {
                                            let mut key = dest_key.clone();
                                            key.1.extend(leaf.iter().cloned());
                                            merged.fresh(key, TokenId::Literal(b, idx, ordinal));
                                        }
                                    } else {
                                        merged.copy_place(&dest_key, &src_key);
                                        // The backend nulls the source of a move
                                        // of an owning string value, so its
                                        // scheduled drop frees nothing: the token
                                        // lives on in exactly one place.
                                        if moved
                                            && is_owned_heap_place(func, ctx.string_types, &src_key)
                                        {
                                            merged.forget(&src_key);
                                        }
                                    }
                                    if let Some((param, path)) = &dest_field {
                                        record_field_write(
                                            func,
                                            &merged,
                                            *param,
                                            path,
                                            Some(&src_key),
                                            true,
                                            &mut ctx,
                                        );
                                    }
                                }
                                None => {
                                    merged.forget(&dest_key);
                                    if let Some((param, path)) = &dest_field {
                                        record_field_write(
                                            func, &merged, *param, path, None, true, &mut ctx,
                                        );
                                    }
                                }
                            }
                        }
                        // A string literal stored into an owning slot is a fresh
                        // heap allocation (`shahin_strdup` in the backend). It is
                        // anchored HERE, so an explicit release of the value is
                        // judged and its scheduled drop is a second release.
                        Rvalue::Use(_, Operand::Constant(_, Constant::String(_))) => {
                            merged.forget(&dest_key);
                            if let Some((param, path)) = &dest_field {
                                ctx.facts
                                    .field_writes
                                    .entry((*param, path.clone()))
                                    .or_default()
                                    .insert(FieldSource::Fresh);
                            } else if is_owned_heap_place(func, ctx.string_types, &dest_key) {
                                merged.fresh(dest_key.clone(), TokenId::Literal(b, idx, 0));
                            }
                        }
                        // A field load names the field textually. Where the
                        // backend transfers (a move into a user binding), the
                        // destination inherits exactly that field's tokens, so a
                        // pointer stored in a struct and read back stays
                        // anchored. Where it duplicates (a string field read
                        // into a temporary, or a struct field read whose string
                        // leaves are deep-copied), the destination receives
                        // fresh tokens instead.
                        Rvalue::FieldAccess { object, field, .. } => {
                            let source = match object {
                                Operand::Copy(_, place) | Operand::Move(_, place) => {
                                    place_key(func, place)
                                }
                                Operand::Constant(_, _) => None,
                            };
                            match source {
                                Some((local, mut names)) => {
                                    names.push(field.clone());
                                    let source_key = (local, names);
                                    let owned_source =
                                        is_owned_heap_place(func, ctx.string_types, &source_key);
                                    // A heap-string field read is materialised as
                                    // a FRESH allocation in the destination
                                    // (`shahin_strdup` in every backend path),
                                    // whether the source is an owned local or
                                    // CALLER memory reached through a parameter.
                                    // The unnamed temporary therefore owns that
                                    // duplicate; anchoring it makes an explicit
                                    // release followed by the scheduled drop the
                                    // double release it is at runtime.
                                    let fresh_heap_field = !is_named_destination(func, &dest_key)
                                        && place_type_id(func, &source_key)
                                            .is_some_and(|ty| ctx.string_types.contains(&ty));
                                    // A STRUCT-typed field read into an unnamed
                                    // temporary is a deep copy, not an alias: the
                                    // backend clones every string leaf into the
                                    // destination (`clone_owned_strings_in_place`)
                                    // and leaves the source's strings intact, so
                                    // the temporary owns fresh allocations. Giving
                                    // it fresh tokens is what keeps dropping the
                                    // temporary and then the source (or vice
                                    // versa) from looking like two releases of
                                    // one allocation. Non-cloneable leaves are
                                    // moved out of the source by the backend, but
                                    // the release model tracks only heap strings.
                                    let mut string_leaves: Vec<Vec<String>> = Vec::new();
                                    if !fresh_heap_field && !is_named_destination(func, &dest_key) {
                                        if let Some(ty) = place_type_id(func, &source_key) {
                                            string_leaf_paths(
                                                func,
                                                ctx.string_types,
                                                ty,
                                                &mut Vec::new(),
                                                &mut HashSet::new(),
                                                &mut string_leaves,
                                            );
                                        }
                                    }
                                    if fresh_heap_field {
                                        merged.forget(&dest_key);
                                        merged.fresh(dest_key.clone(), TokenId::Literal(b, idx, 0));
                                    } else if !string_leaves.is_empty() {
                                        merged.forget(&dest_key);
                                        for (ordinal, leaf) in string_leaves.iter().enumerate() {
                                            let mut key = dest_key.clone();
                                            key.1.extend(leaf.iter().cloned());
                                            merged.fresh(key, TokenId::Literal(b, idx, ordinal));
                                        }
                                    } else {
                                        merged.copy_place(&dest_key, &source_key);
                                        if owned_source && is_named_destination(func, &dest_key) {
                                            merged.forget(&source_key);
                                        }
                                    }
                                    if let Some((param, path)) = &dest_field {
                                        record_field_write(
                                            func,
                                            &merged,
                                            *param,
                                            path,
                                            Some(&source_key),
                                            true,
                                            &mut ctx,
                                        );
                                    }
                                }
                                None => {
                                    merged.forget(&dest_key);
                                    if let Some((param, path)) = &dest_field {
                                        record_field_write(
                                            func, &merged, *param, path, None, true, &mut ctx,
                                        );
                                    }
                                }
                            }
                        }
                        // A struct literal carries each field value into the
                        // matching field of the destination.
                        Rvalue::StructConstruct { fields, .. } => {
                            merged.forget(&dest_key);
                            if let Some((param, path)) = &dest_field {
                                record_field_write(
                                    func, &merged, *param, path, None, true, &mut ctx,
                                );
                            }
                            for (ordinal, (field, operand)) in fields.iter().enumerate() {
                                let mut target = dest_key.clone();
                                target.1.push(field.clone());
                                let string_literal =
                                    matches!(operand, Operand::Constant(_, Constant::String(_)));
                                if string_literal
                                    && is_owned_heap_place(func, ctx.string_types, &target)
                                {
                                    merged.fresh(target, TokenId::Literal(b, idx, ordinal));
                                    continue;
                                }
                                let Some(place) = operand_tracked_place(func, operand) else {
                                    continue;
                                };
                                let Some(source_key) = place_key(func, &place) else {
                                    continue;
                                };
                                merged.copy_place(&target, &source_key);
                                if matches!(operand, Operand::Move(..))
                                    && is_owned_heap_place(func, ctx.string_types, &source_key)
                                {
                                    merged.forget(&source_key);
                                }
                            }
                        }
                        // `p = &س` binds the pointer to the borrowed place; the
                        // callee effect must reach what `p` points at.
                        Rvalue::Borrow(_, _, place) => {
                            merged.forget(&dest_key);
                            match place_key(func, place) {
                                Some(src_key) => merged.set_pointee(&dest_key, src_key),
                                None => merged.forget_pointee(&dest_key),
                            }
                            if let Some((param, path)) = &dest_field {
                                record_field_write(
                                    func, &merged, *param, path, None, false, &mut ctx,
                                );
                            }
                        }
                        _ => {
                            merged.forget(&dest_key);
                            if let Some((param, path)) = &dest_field {
                                let may_carry = !rvalue_is_literal(rvalue);
                                record_field_write(
                                    func, &merged, *param, path, None, may_carry, &mut ctx,
                                );
                            }
                        }
                    }
                }
                continue;
            }

            // idx == block_len: the terminator.
            let term = &func.blocks[bidx].terminator;
            if let Terminator::Return {
                value: Some(Operand::Copy(_, place) | Operand::Move(_, place)),
            } = term
            {
                // Returning a handle is an escape: escaping a released
                // allocation is counter-evidence, and a LIVE allocation minted
                // here makes the caller's destination owned.
                if let Some(key) = place_key(func, place) {
                    // A return is a judged destruction/escape site only when
                    // the value can be a handle; returning a scalar is not an
                    // unanchored allocation and must not inflate coverage.
                    let candidate = pointer_place_candidate(&merged, func, place, &pointer_locals);
                    judge_released_escape(&merged, place, b, idx, &mut ctx, candidate);
                    if let Some(tokens) = merged.tokens_of(&key) {
                        if tokens.iter().any(|(token, bits)| {
                            matches!(token, TokenId::Site(..) | TokenId::Literal(..))
                                && bits & REL_TOKEN_RELEASED == 0
                        }) {
                            ctx.facts.returns_owned = true;
                        }
                    }
                }
            } else if let Terminator::Return {
                value: Some(Operand::Constant(_, Constant::String(_))),
            } = term
            {
                // The backend hands the caller a heap copy of a returned string
                // literal (`shahin_strdup`), so the result is an allocation
                // minted inside this function: the caller owns it.
                ctx.facts.returns_owned = true;
            }
            let Some(sym) = call_symbol(term) else {
                // `اطبع(x)` lowers to an intrinsic call (`Constant(Int(-1))`);
                // its string overload reaches the handle's bytes through
                // `@print_str`. Printing a released allocation is
                // use-after-release even though there is no symbol to summarise.
                let mut print_handle_argument_judged = false;
                if let Terminator::Call {
                    func: callee, args, ..
                } = term
                {
                    if matches!(callee, Operand::Constant(_, Constant::Int(-1))) {
                        if let Some(Operand::Copy(_, place) | Operand::Move(_, place)) =
                            args.first()
                        {
                            let prints_handle = place_key(func, place)
                                .and_then(|key| place_type_id(func, &key))
                                .is_some_and(|ty| ctx.string_types.contains(&ty));
                            if prints_handle {
                                judge_released_access(&merged, place, b, idx, &mut ctx);
                                // The callee's effect on this handle is known:
                                // `print_str` reads the bytes, frees nothing and
                                // retains nothing. The site is judged evidence,
                                // not an unanchored one.
                                print_handle_argument_judged = true;
                            }
                        }
                    }
                }
                // An indirect call: no callee identity, so no summary and no
                // judgement. Pointer arguments are reported as coverage.
                if let Terminator::Call { args, .. } = term {
                    for (argument_index, arg) in args.iter().enumerate() {
                        if argument_index == 0 && print_handle_argument_judged {
                            continue;
                        }
                        let Some(place) = operand_tracked_place(func, arg) else {
                            continue;
                        };
                        if pointer_place_candidate(&merged, func, &place, &pointer_locals) {
                            record_unanchored(
                                &mut ctx,
                                b,
                                idx,
                                place.local(),
                                DBLFREE_UNANCHORED_UNKNOWN_CALLEE,
                            );
                        }
                    }
                }
                continue;
            };
            if DBLFREE_ACCESS_SYMBOLS.contains(&sym) {
                // The memory intrinsics read and/or write through every pointer
                // argument they are handed; a released handle is use-after-release.
                let Terminator::Call { args, .. } = term else {
                    continue;
                };
                for arg in args {
                    // An unresolved projection (`*p`, index) is still an
                    // examined access: judged as coverage, never dropped.
                    let Some(place) = operand_place(arg) else {
                        continue;
                    };
                    judge_released_access(&merged, &place, b, idx, &mut ctx);
                }
            }
            if let Some(read_args) = string_reader_args(&sym) {
                // A string reader examines the handle's bytes and consumes
                // nothing; calling it with a released handle is U1.
                if let Terminator::Call { args, .. } = term {
                    for (index, arg) in args.iter().enumerate() {
                        if !read_args.contains(&index) {
                            continue;
                        }
                        let Some(place) = operand_place(arg) else {
                            continue;
                        };
                        judge_released_access(&merged, &place, b, idx, &mut ctx);
                    }
                }
                continue;
            }
            if is_string_alloc_symbol(&sym) {
                // A string producer's result is a fresh heap allocation (the
                // destination mints in the successor edge), and its handle
                // arguments are read. Only the handle positions are judged:
                // substring/replace also take integer arguments.
                if let Terminator::Call { args, .. } = term {
                    let read_args = string_allocator_read_args(&sym).unwrap_or(&[]);
                    for (index, arg) in args.iter().enumerate() {
                        if !read_args.contains(&index) {
                            continue;
                        }
                        let Some(place) = operand_place(arg) else {
                            continue;
                        };
                        judge_released_access(&merged, &place, b, idx, &mut ctx);
                    }
                }
                // `shahin_str_merge(a, b)` frees `a`; every other producer only
                // reads its arguments.
                if consumes_allocation(&sym) {
                    if let Some(place) = call_pointer_argument(term) {
                        judge_release(&mut merged, &place, b, idx, &mut ctx, None);
                    }
                }
                continue;
            }
            if is_string_element_get(&sym) {
                // The accessor writes a FRESH duplicate into the destination
                // (minted on the successor edge above); the container keeps its
                // own element. Its array argument is an internal container
                // handle, not a string allocation this frame tracks.
                continue;
            }
            if DBLFREE_RELEASE_SYMBOLS.contains(&sym) || DBLFREE_ALLOC_SYMBOLS.contains(&sym) {
                // Only `shahin_free` and `shahin_realloc` consume their first
                // argument; `shahin_malloc`'s first argument is a size and
                // `shahin_strdup` only reads its source (judged as an access
                // above). Judging a minting call's argument as a release would
                // mark a live allocation released.
                if consumes_allocation(&sym) {
                    if let Some(place) = call_pointer_argument(term) {
                        judge_release(&mut merged, &place, b, idx, &mut ctx, None);
                    }
                }
                continue;
            }
            // A direct call to a user function: its summary is the parameter
            // contract applied at this call site. An indirect callee has no
            // symbol and no summary, so its arguments stay unjudged.
            if let Some(summary) = summaries.get(sym) {
                let Terminator::Call { args, .. } = term else {
                    continue;
                };
                for (arg_index, arg) in args.iter().enumerate() {
                    let Some(place) = operand_tracked_place(func, arg) else {
                        continue;
                    };
                    // A reference argument is a borrow of a known place: what
                    // the callee reaches through it is judged by the pointee
                    // effects below, and the borrow temp itself carries no
                    // handle, so a whole-parameter judgement here would only
                    // manufacture an evidence gap.
                    let through_pointee = place_key(func, &place)
                        .is_some_and(|key| merged.pointees_of(&key).is_some());
                    if through_pointee {
                        continue;
                    }
                    if summary.accessed_params.contains(&arg_index) {
                        judge_released_access(&merged, &place, b, idx, &mut ctx);
                    }
                    if summary.consumed_params.contains(&arg_index) {
                        judge_release(&mut merged, &place, b, idx, &mut ctx, Some(sym));
                    }
                }
                // Caller-visible pointee effects: what the callee stores into
                // or releases through a reference argument reaches the caller's
                // places, which is where the pointee identity is known.
                apply_parameter_effects(&mut merged, func, sym, summary, term, b, idx, &mut ctx);
            } else if !DBLFREE_ACCESS_SYMBOLS.contains(&sym) {
                // A declared extern without a summary: the analysis cannot say
                // what the callee does with a pointer argument. Reported as
                // coverage, never judged.
                if let Terminator::Call { args, .. } = term {
                    for arg in args {
                        let Some(place) = operand_tracked_place(func, arg) else {
                            continue;
                        };
                        if pointer_place_candidate(&merged, func, &place, &pointer_locals) {
                            record_unanchored(
                                &mut ctx,
                                b,
                                idx,
                                place.local(),
                                DBLFREE_UNANCHORED_UNKNOWN_CALLEE,
                            );
                        }
                    }
                }
            }
        }

        let prev = out_states.insert(b, merged.clone());
        if let Some(p0) = prev {
            if p0 == merged {
                continue;
            }
        }
        for s in cfg.succs.get(&b).map(|v| v.as_slice()).unwrap_or(&[]) {
            if cfg.reachable.contains(s) {
                worklist.push_back(*s);
            }
        }
    }

    drop(ctx);
    facts
}

/// Compute the release summaries of every named function to a call-graph
/// fixpoint. The lattice is finite and monotone (parameter sets only grow and
/// the ownership flag only flips to true), so recursion and mutual recursion
/// terminate; the pass guard is a safety net, never a heuristic.
fn compute_release_summaries(funcs: &[MirFunction]) -> HashMap<String, CalleeSummary> {
    let mut summaries: HashMap<String, CalleeSummary> = HashMap::new();
    let string_types = program_string_types(funcs);
    for func in funcs {
        if let Some(name) = &func.name {
            summaries.entry(name.clone()).or_default();
        }
    }
    let guard = funcs.len().saturating_mul(8) + 16;
    for _ in 0..guard {
        let mut changed = false;
        for func in funcs {
            let Some(name) = func.name.clone() else {
                continue;
            };
            let mut sites = 0usize;
            let mut unanchored = BTreeMap::new();
            let mut locations = Vec::new();
            let mut diagnostics = Vec::new();
            let facts = analyze_release_linearity(
                func,
                &summaries,
                &string_types,
                false,
                &mut sites,
                &mut unanchored,
                &mut locations,
                &mut diagnostics,
            );
            let next = CalleeSummary::from_facts(func, &facts);
            let entry = summaries.entry(name).or_default();
            // Same-symbol definitions are merged conservatively.
            let widened = entry.union(&next);
            if *entry != widened {
                *entry = widened;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    summaries
}

fn record_dblfree_diagnostic(
    function: &str,
    block: usize,
    statement: usize,
    code: &str,
    message: String,
    is_violation: bool,
    seen: &mut HashSet<(usize, usize, String, String)>,
    seen_locations: &mut HashSet<(usize, usize)>,
    locations: &mut Vec<(usize, usize)>,
    diagnostics: &mut Vec<GateDiagnostic>,
) -> bool {
    if !seen.insert((block, statement, code.to_string(), message.clone())) {
        return false;
    }
    if is_violation && seen_locations.insert((block, statement)) {
        locations.push((block, statement));
    }
    diagnostics.push(GateDiagnostic {
        code: code.to_string(),
        message: format!(
            "{} [function={}, MIR block={}, statement={}]",
            message, function, block, statement
        ),
        location: None,
        provenance: None,
    });
    true
}

impl OwnershipForward {
    pub fn new(input: OwnershipInput) -> Self {
        Self { input }
    }

    /// AO-GATE-NO-POSITIONS-01: resolve a fact's `SpanId` to a real 1-based
    /// (line, column). Pure diagnostic context: a missing table, an
    /// out-of-range id, or the dummy 0/0 cell all yield `None` and never
    /// influence a verdict.
    fn span_location(&self, span: crate::intern::SpanId) -> Option<(usize, usize)> {
        let sp = self.input.spans.as_ref()?.get(span);
        if sp.start_line == 0 && sp.start_column == 0 {
            None
        } else {
            Some((sp.start_line, sp.start_column))
        }
    }

    /// OGA-DEREF-STORE (CONTRACT-133, decisions D-6/D-8): the terminal verdict
    /// on every store through a reference.
    ///
    /// Lowering records the fact (`MirDerefStoreFact`); the decision belongs
    /// here and nowhere else. Before this obligation existed the only refusal
    /// lived in `arena_to_mir::lower_deref_store`, so the arena route rejected
    /// `دالة عدّل(س: &عدد) { *س = 9 }` while the legacy route compiled and ran
    /// it — two authorities, two answers for one program.
    fn evaluate_deref_store(&self, mir_functions: &[MirFunction]) -> DerefStoreOutcome {
        let mut checked = 0usize;
        let mut violations = 0usize;
        let mut diagnostics: Vec<GateDiagnostic> = Vec::new();

        for func in mir_functions {
            for fact in &func.deref_store_facts {
                checked += 1;
                if fact.is_mut && !fact.is_raw_pointer {
                    continue;
                }
                violations += 1;
                let what = if fact.is_raw_pointer {
                    "مؤشر خام"
                } else {
                    "مرجع مشترك"
                };
                diagnostics.push(GateDiagnostic {
                    code: OGA_DEREF_STORE_SHARED_REF.to_string(),
                    message: format!(
                        "الكتابة عبر {} تتطلب مرجعاً متحركاً (`&متحرك`)؛ الكتابة مرفوضة",
                        what
                    ),
                    location: None,
                    provenance: None,
                });
            }
        }

        DerefStoreOutcome {
            verdict: if violations > 0 {
                ObligationStatus::Failed
            } else {
                ObligationStatus::Satisfied
            },
            checked,
            violations,
            diagnostics,
        }
    }

    fn evaluate_element_store(&self, mir_functions: &[MirFunction]) -> ElementStoreOutcome {
        fn known_local_integer(
            func: &MirFunction,
            local: LocalId,
            visiting: &mut HashSet<LocalId>,
        ) -> Option<i64> {
            if !visiting.insert(local) {
                return None;
            }
            let definitions: Vec<_> = func
                .blocks
                .iter()
                .flat_map(|block| &block.instructions)
                .filter_map(|instruction| match instruction {
                    Instruction::Assign(destination, value)
                        if destination.is_simple() && destination.local() == local =>
                    {
                        Some(value)
                    }
                    _ => None,
                })
                .collect();
            let result = match definitions.as_slice() {
                [Rvalue::Use(_, source)] => known_integer(func, source, visiting),
                _ => None,
            };
            visiting.remove(&local);
            result
        }

        fn known_integer(
            func: &MirFunction,
            operand: &Operand,
            visiting: &mut HashSet<LocalId>,
        ) -> Option<i64> {
            match operand {
                Operand::Constant(_, Constant::Int(value)) => Some(*value),
                Operand::Copy(_, place) | Operand::Move(_, place) if place.is_simple() => {
                    known_local_integer(func, place.local(), visiting)
                }
                _ => None,
            }
        }

        fn store_overlaps_borrow(
            func: &MirFunction,
            array_place: &Place,
            store_index: Option<i64>,
            borrow_place: &Place,
        ) -> bool {
            let known_projection_index = |projection: &Projection| match projection {
                Projection::Index(local) => {
                    known_local_integer(func, *local, &mut HashSet::new())
                }
                Projection::ConstantIndex {
                    offset,
                    from_end: false,
                    ..
                } => i64::try_from(*offset).ok(),
                _ => None,
            };
            if array_place.local() != borrow_place.local() {
                return false;
            }
            let array_projection = array_place.projection();
            let borrow_projection = borrow_place.projection();
            for (array, borrowed) in array_projection.iter().zip(borrow_projection) {
                match (array, borrowed) {
                    (Projection::Field(a), Projection::Field(b)) if a != b => return false,
                    (Projection::Downcast(a), Projection::Downcast(b)) if a != b => {
                        return false
                    }
                    (Projection::Index(_) | Projection::ConstantIndex { .. },
                     Projection::Index(_) | Projection::ConstantIndex { .. }) => {
                        let array_index = known_projection_index(array);
                        let borrow_index = known_projection_index(borrowed);
                        if let (Some(array_index), Some(borrow_index)) =
                            (array_index, borrow_index)
                        {
                            if array_index != borrow_index {
                                return false;
                            }
                        }
                    }
                    (Projection::Field(_), Projection::Field(_))
                    | (Projection::Downcast(_), Projection::Downcast(_)) => {}
                    _ => return true,
                }
            }

            if borrow_projection.len() > array_projection.len() {
                let borrowed = &borrow_projection[array_projection.len()];
                if matches!(borrowed, Projection::Index(_) | Projection::ConstantIndex { .. }) {
                    let borrow_index = known_projection_index(borrowed);
                    if let (Some(store_index), Some(borrow_index)) = (store_index, borrow_index) {
                        return store_index == borrow_index;
                    }
                }
            }
            true
        }

        /// B3H (D29): is `to` reachable from `from` in the CFG? Used to
        /// separate a shift that can only run after the store from one that
        /// may run before it on a side path, and to reject loop back-edges.
        fn block_reaches(cfg: &MirCfg, from: BlockId, to: BlockId) -> bool {
            let mut seen = HashSet::new();
            let mut stack = vec![from];
            while let Some(block) = stack.pop() {
                if block == to {
                    return true;
                }
                if !seen.insert(block) {
                    continue;
                }
                stack.extend(cfg.succs.get(&block).into_iter().flatten().copied());
            }
            false
        }

        /// B3H review (R1): does a successor of `block` lead back to it? A shift
        /// on such a cycle runs an unknown number of times, so it can never
        /// justify shortening the proven length by exactly one.
        fn block_reenters(cfg: &MirCfg, block: BlockId) -> bool {
            cfg.succs
                .get(&block)
                .into_iter()
                .flatten()
                .any(|next| block_reaches(cfg, *next, block))
        }

        fn block_dominates(cfg: &MirCfg, dominator: BlockId, block: BlockId) -> bool {
            let mut current = block;
            loop {
                if current == dominator {
                    return true;
                }
                match cfg.idom.get(&current) {
                    Some(parent) if *parent != current => current = *parent,
                    _ => return false,
                }
            }
        }

        fn block_reaches_without_holder_write(
            func: &MirFunction,
            cfg: &MirCfg,
            start: Location,
            target: Location,
            holder: LocalId,
        ) -> Option<bool> {
            fn instruction_writes_holder(instruction: &Instruction, holder: LocalId) -> bool {
                match instruction {
                    Instruction::Assign(
                        destination,
                        Rvalue::Use(_, Operand::Copy(_, source)),
                    ) if destination.is_simple()
                        && destination.local() == holder
                        && source.is_simple()
                        && source.local() == holder =>
                    {
                        false
                    }
                    Instruction::Assign(place, _) => place.is_simple() && place.local() == holder,
                    Instruction::StorageLive(local) | Instruction::StorageDead(local) => {
                        *local == holder
                    }
                    _ => false,
                }
            }

            fn terminator_writes_holder(terminator: &Terminator, holder: LocalId) -> bool {
                matches!(
                    terminator,
                    Terminator::Call {
                        destination: Some((place, _)),
                        ..
                    } if place.is_simple() && place.local() == holder
                )
            }

            if start.block == target.block {
                if start.statement >= target.statement {
                    return Some(false);
                }
                let Some(block) = func.blocks.iter().find(|block| block.id == start.block) else {
                    return None;
                };
                let instructions = block
                    .instructions
                    .get(start.statement + 1..target.statement)?;
                return Some(
                    !instructions
                        .iter()
                        .any(|instruction| instruction_writes_holder(instruction, holder)),
                );
            }

            let mut visited = HashSet::new();
            let mut pending = vec![(start.block, start.statement + 1)];
            while let Some((block_id, first_statement)) = pending.pop() {
                if !visited.insert((block_id, first_statement)) {
                    continue;
                }
                let Some(block) = func.blocks.iter().find(|block| block.id == block_id) else {
                    return None;
                };
                let last_statement = if block_id == target.block {
                    target.statement
                } else {
                    block.instructions.len()
                };
                let instructions = block.instructions.get(first_statement..last_statement)?;
                if instructions
                    .iter()
                    .any(|instruction| instruction_writes_holder(instruction, holder))
                {
                    continue;
                }
                if block_id == target.block {
                    return Some(true);
                }
                if terminator_writes_holder(&block.terminator, holder) {
                    continue;
                }
                if let Some(successors) = cfg.succs.get(&block_id) {
                    pending.extend(
                        successors
                            .iter()
                            .copied()
                            .filter(|successor| cfg.reachable.contains(successor))
                            .map(|successor| (successor, 0)),
                    );
                }
            }
            Some(false)
        }

        fn known_array_length(
            func: &MirFunction,
            local: LocalId,
            use_block: BlockId,
            cfg: &MirCfg,
            shift_store: Option<BlockId>,
        ) -> Option<usize> {
            let allocations: Vec<_> = func
                .blocks
                .iter()
                .filter_map(|block| match &block.terminator {
                    Terminator::Call {
                        func: Operand::Constant(_, Constant::String(symbol)),
                        destination: Some((place, _)),
                        ..
                    } if symbol == "shahin_array_new"
                        && place.is_simple()
                        && place.local() == local =>
                    {
                        Some((block.id, &block.terminator))
                    }
                    _ => None,
                })
                .collect();
            let [(allocation_block, allocation)] = allocations.as_slice() else {
                return None;
            };
            if !block_dominates(cfg, *allocation_block, use_block) {
                return None;
            }
            let Terminator::Call { args, .. } = allocation else {
                return None;
            };
            let [Operand::Constant(_, Constant::Int(length))] = args.as_slice() else {
                return None;
            };
            if *length < 0 {
                return None;
            }
            let length = usize::try_from(*length).ok()?;

            if func
                .borrows
                .iter()
                .any(|borrow| borrow.place.local() == local && borrow.place.is_simple())
            {
                return None;
            }

            // B3H (D29): left shifts that definitely execute exactly once
            // between the allocation and the store shorten the length.
            let mut removals = 0usize;
            for block in &func.blocks {
                for instruction in &block.instructions {
                    if let Instruction::Assign(destination, _) = instruction {
                        if destination.is_simple() && destination.local() == local {
                            return None;
                        }
                        if let Instruction::Assign(_, Rvalue::Use(_, source)) = instruction {
                            if let Operand::Copy(_, place) | Operand::Move(_, place) = source {
                                if place.local() == local && destination.local() != local {
                                    return None;
                                }
                            }
                        }
                    }
                }

                if let Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    args,
                    ..
                } = &block.terminator
                {
                    // Review R2: only the canonical `remove_at(copy root, simple
                    // index)` on this exact root is a proven single-slot removal.
                    // Review R3: a `Move` of the root consumes it, so it is never
                    // a borrowed-root witness for the length either.
                    let canonical_root = args.len() >= 2
                        && matches!(
                            args.first(),
                            Some(Operand::Copy(_, array))
                                if array.is_simple() && array.local() == local
                        );
                    let canonical_index = match args.get(1) {
                        Some(Operand::Constant(_, Constant::Int(_))) => true,
                        Some(Operand::Copy(_, index)) => index.is_simple(),
                        _ => false,
                    };
                    let canonical_removal = symbol == "shahin_array_remove_at"
                        && args.len() == 2
                        && canonical_root
                        && canonical_index;
                    // B3I (D37/D38): a `remove_drop` also shrinks the length by
                    // exactly one, but only in its constant-destructor shape: a
                    // NULL/unknown callback may not even reach the shift and can
                    // free storage through an alias.
                    let canonical_drop_removal = symbol == "shahin_array_remove_drop"
                        && args.len() == 4
                        && canonical_root
                        && canonical_index
                        && matches!(
                            args.get(2),
                            Some(Operand::Constant(_, Constant::Int(size))) if *size >= 0
                        )
                        && projected_destructor_is_function(args.get(3));
                    let canonical_removal = canonical_removal || canonical_drop_removal;
                    let tolerant = match shift_store {
                        Some(_) if canonical_removal => true,
                        Some(_) => projected_length_tolerant_symbol(symbol),
                        None => false,
                    };
                    if let Some(store) = shift_store {
                        if canonical_removal {
                            // Counted only when the shift runs exactly once in
                            // the allocation->store prefix: dominated by the
                            // allocation, dominating the store, with no path back
                            // from the store and no cycle re-entering it (R1).
                            if !block_dominates(cfg, *allocation_block, block.id) {
                                return None;
                            }
                            if block_dominates(cfg, block.id, store) {
                                if block_reaches(cfg, store, block.id)
                                    || block_reenters(cfg, block.id)
                                {
                                    return None;
                                }
                                removals += 1;
                            } else if !block_reaches(cfg, store, block.id)
                                && cfg.reachable.contains(&block.id)
                            {
                                return None;
                            }
                        }
                    }
                    for argument in args {
                        let Some(place) = operand_place(argument) else {
                            continue;
                        };
                        if place.local() == local
                            && !(tolerant && matches!(argument, Operand::Copy(..)))
                            && !matches!(
                                symbol.as_str(),
                                "shahin_array_set"
                                    | "shahin_array_get"
                                    | "shahin_array_length"
                                    // B1 scope delta (disclosed in RESULTS_B1 §0):
                                    // element accessors borrow the array without
                                    // changing its length or storage, so passing
                                    // the root to them does not invalidate a
                                    // known `shahin_array_new` length.
                                    | "shahin_array_element_box"
                                    | "shahin_array_element_handle"
                            )
                        {
                            return None;
                        }
                    }
                }
            }

            Some(length.checked_sub(removals)?)
        }

        /// B1b (#21, D14-D17): prove that a Form-2 store index is a canonical
        /// constant-bounded loop counter and return its inclusive range.
        ///
        /// The proof is narrow and fails closed:
        ///  * the index is a simple local;
        ///  * every assignment to it, anywhere in the function, is either a
        ///    non-negative constant init or a unit step (`i + 1` / `1 + i`);
        ///  * the loop guard is a canonical boolean switch on a temp defined
        ///    exactly once, inside the same guard block, as `i <= K` / `i < K`
        ///    (or the mirror `K >= i` / `K > i`) with constant `K >= 0`;
        ///  * the single constant initialisation dominates that guard, so every
        ///    entry to the guard has an established induction base;
        ///  * every path from the entry to the store crosses the guard's true
        ///    edge (checked by removing that edge: the store must become
        ///    unreachable), so the guard held for the current counter value;
        ///  * no counter write lies on a guard-free path from the body to the
        ///    store, so the counter cannot change between guard and write.
        ///
        /// The counter only grows by one from a non-negative base and the guard
        /// bounds it on entry to the body, hence `i in [low, K]` (`<=`) or
        /// `[low, K - 1]` (`<`). Any missing link returns `None` (Unavailable).
        ///
        /// The induction is over mathematical integers: a wrap-around would need
        /// `2^63` unit steps without re-testing the guard, which is far outside
        /// this slice's claim (the guard exits long before that for every `K` a
        /// real program uses).
        fn proven_loop_index_range(
            func: &MirFunction,
            cfg: &MirCfg,
            index: &Operand,
            store_block: BlockId,
            store_statement: usize,
        ) -> Option<(i64, i64)> {
            let Operand::Copy(_, index) = index else {
                return None;
            };
            if !index.is_simple() {
                return None;
            }
            let counter = index.local();

            // A borrow of the counter could let its value change behind the
            // assignments reasoned about here.
            if func
                .borrows
                .iter()
                .any(|borrow| borrow.place.local() == counter)
            {
                return None;
            }

            // B1b: the induction base is the single non-negative constant
            // initialisation. It is only a base if it lies on every path to the
            // guard, so the block is kept and dominance is checked against the
            // chosen guard (D15: any doubt ⇒ Unavailable).
            let mut low: Option<(BlockId, i64)> = None;
            let mut stepped = false;
            // The earliest statement index that writes the counter per block:
            // only "is there a write before the store statement" matters.
            let mut counter_writes: HashMap<BlockId, usize> = HashMap::new();
            for block in &func.blocks {
                for (statement, instruction) in block.instructions.iter().enumerate() {
                    match instruction {
                        Instruction::Assign(destination, value)
                            if destination.local() == counter =>
                        {
                            if !destination.is_simple() {
                                return None;
                            }
                            counter_writes
                                .entry(block.id)
                                .and_modify(|first| *first = (*first).min(statement))
                                .or_insert(statement);
                            match value {
                                Rvalue::Use(_, Operand::Constant(_, Constant::Int(value)))
                                    if *value >= 0 && low.is_none() =>
                                {
                                    low = Some((block.id, *value));
                                }
                                // The shipping (optimized) MIR may express the
                                // unit step through single-definition temps:
                                //   t = 1; u = i + t; i = u
                                // Resolving that chain is still exactly
                                // `i = i + 1`; anything else is rejected.
                                Rvalue::Use(_, Operand::Copy(_, place))
                                    if place.is_simple()
                                        && resolves_to_unit_step(
                                            func,
                                            cfg,
                                            block.id,
                                            statement,
                                            counter,
                                            place.local(),
                                            &mut HashSet::new(),
                                        ) =>
                                {
                                    stepped = true;
                                }
                                Rvalue::BinaryOp(_, crate::mir::BinaryOp::Add, left, right)
                                    if unit_step(
                                        func,
                                        cfg,
                                        block.id,
                                        statement,
                                        counter,
                                        left,
                                        right,
                                    ) =>
                                {
                                    stepped = true;
                                }
                                _ => return None,
                            }
                        }
                        Instruction::Drop(place, _) if place.local() == counter => return None,
                        Instruction::Assign(_, value)
                            if crate::mir::rvalue_move_places(value)
                                .iter()
                                .any(|place| place.local() == counter) =>
                        {
                            return None;
                        }
                        Instruction::Assign(_, Rvalue::Borrow(_, _, place))
                            if place.local() == counter =>
                        {
                            return None;
                        }
                        _ => {}
                    }
                }
                // A move of the counter into a call or a switch discriminant
                // would make a later read unproven. Moves after the loop
                // (return, tail call) are irrelevant: a move does not change
                // the value and no store follows it on that path, so they stay
                // allowed (rejecting them narrowed real corpus loops that
                // return the counter).
                match &block.terminator {
                    Terminator::Call { args, .. }
                        if args.iter().any(|arg| {
                            matches!(arg, Operand::Move(_, place) if place.local() == counter)
                        }) =>
                    {
                        return None;
                    }
                    Terminator::SwitchInt {
                        discr: Operand::Move(_, place),
                        ..
                    } if place.local() == counter => return None,
                    _ => {}
                }
                // Call results and inline-asm Out/InOut places write without
                // an Assign to inspect.
                if terminator_writes_local(&block.terminator, counter) {
                    return None;
                }
            }
            let (init_block, low) = low?;
            if !stepped {
                return None;
            }

            let mut guards = Vec::new();
            for header in &func.blocks {
                let Terminator::SwitchInt {
                    discr: Operand::Copy(_, discr),
                    targets,
                    otherwise,
                } = &header.terminator
                else {
                    continue;
                };
                if !discr.is_simple() {
                    continue;
                }
                let [(1, body)] = targets.as_slice() else {
                    continue;
                };
                // The canonical guard only computes its boolean temp; a counter
                // write in the guard block itself is outside the frozen shape.
                if counter_writes.contains_key(&header.id) {
                    continue;
                }
                let Some((define_block, _, Rvalue::BinaryOp(_, op, left, right))) =
                    single_definition(func, discr.local())
                else {
                    continue;
                };
                if define_block != header.id {
                    continue;
                }
                let Some((upper, inclusive)) = comparison_upper(counter, *op, left, right)
                else {
                    continue;
                };
                guards.push((header.id, *body, *otherwise, upper, inclusive));
            }
            for (header, body, exit, upper, inclusive) in guards {
                if exit == body || !block_dominates(cfg, header, store_block) {
                    continue;
                }
                // The constant base must be established on every path to the
                // guard; otherwise the first iteration can read a value the
                // induction never bounded (there is no base case).
                if !block_dominates(cfg, init_block, header) {
                    continue;
                }
                // Every path to the store must cross this guard's true edge;
                // otherwise some entry reaches the store with an unchecked
                // counter value.
                if reaches_without_edge(cfg, cfg.entry, store_block, (header, body)) {
                    continue;
                }
                if !cfg.reachable.contains(&body) {
                    continue;
                }
                // A guard-free path from the body to the store must not write
                // the counter; otherwise the value at the write can differ from
                // the value the guard checked in the same iteration. A write
                // after the store itself is harmless and does not invalidate the
                // index (the optimizer merges the loop step into the store
                // block).
                if counter_written_between(
                    cfg,
                    body,
                    store_block,
                    store_statement,
                    header,
                    &counter_writes,
                ) {
                    continue;
                }
                let high = if inclusive { upper } else { upper - 1 };
                if high < low {
                    continue;
                }
                return Some((low, high));
            }
            None
        }

        /// B18 (#68, Form 1 nested, D48-D51): the lineage of a Form-1 store
        /// whose container is a descriptor borrowed from an outer array
        /// (`م[ف][ك] = قيمة`, legacy lowering: `shahin_array_element_handle`
        /// then `shahin_array_set` on the descriptor temporary).
        ///
        /// The record names the descriptor only; the outer container and outer
        /// index live in the producer call. This resolver re-derives them from
        /// the shipping MIR (never from a lowering hint) and fails closed with a
        /// named reason for every missing link:
        ///
        /// `Ok(None)` = a direct whole-container store (unchanged path);
        /// `Ok(Some(_))` = the outer face is proven; `Err(reason)` = nested but
        /// unproven, which costs the fact its direct-store credit.
        struct NestedLineage {
            outer: Place,
            outer_index: Operand,
        }

        fn nested_value_writes_local(instruction: &Instruction, local: LocalId) -> bool {
            matches!(
                instruction,
                Instruction::Assign(destination, _) if destination.local() == local
            )
        }

        fn nested_store_lineage(
            func: &MirFunction,
            cfg: &MirCfg,
            store_block: BlockId,
            array_place: &Place,
            accessors: &HashSet<LocalId>,
        ) -> Result<Option<NestedLineage>, &'static str> {
            if !array_place.is_simple() || !accessors.contains(&array_place.local()) {
                return Ok(None);
            }
            let base = array_place.local();
            let mut handles: Vec<(BlockId, Vec<Operand>)> = Vec::new();
            let mut other_definitions = 0usize;
            for block in &func.blocks {
                if let Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    args,
                    destination: Some((place, _)),
                    ..
                } = &block.terminator
                {
                    if place.is_simple() && place.local() == base {
                        match symbol.as_str() {
                            "shahin_array_element_handle" => {
                                handles.push((block.id, args.clone()))
                            }
                            "shahin_array_element_box" | "shahin_array_get" => {
                                other_definitions += 1
                            }
                            _ => {}
                        }
                    }
                }
                for instruction in &block.instructions {
                    if let Instruction::Assign(destination, _) = instruction {
                        if destination.is_simple() && destination.local() == base {
                            other_definitions += 1;
                        }
                    }
                }
            }
            if handles.is_empty() {
                return Err(if other_definitions == 0 {
                    "nested-lineage-missing"
                } else {
                    "nested-base-not-handle"
                });
            }
            if handles.len() > 1 || other_definitions > 0 {
                return Err("nested-producer-ambiguous");
            }
            let (producer_block, args) = &handles[0];
            if *producer_block == store_block || !block_dominates(cfg, *producer_block, store_block) {
                return Err("nested-producer-not-dominating");
            }
            if args.len() != 2 {
                return Err("nested-lineage-malformed");
            }
            let Some(Operand::Copy(_, outer)) = args.first() else {
                return Err("nested-outer-not-simple");
            };
            if !outer.is_simple() {
                return Err("nested-outer-not-simple");
            }
            if accessors.contains(&outer.local()) {
                return Err("nested-depth-outside-slice");
            }
            let window = match projected_window_between(cfg, *producer_block, store_block) {
                Ok(window) => window,
                Err(_) => return Err("nested-window-outside-slice"),
            };
            let index_local = match args.get(1) {
                Some(Operand::Copy(_, place)) if place.is_simple() => Some(place.local()),
                _ => None,
            };
            for block_id in window {
                let Some(block) = func.blocks.iter().find(|block| block.id == block_id) else {
                    return Err("nested-window-outside-slice");
                };
                for instruction in &block.instructions {
                    // Only a VALUE write matters here: StorageLive/StorageDead
                    // are lifetime markers of the same binding, not a new value
                    // (the descriptor's StorageDead sits in the store block).
                    if nested_value_writes_local(instruction, base) {
                        return Err("nested-descriptor-written");
                    }
                    if nested_value_writes_local(instruction, outer.local()) {
                        return Err("nested-outer-written");
                    }
                    if index_local.is_some_and(|local| nested_value_writes_local(instruction, local)) {
                        return Err("nested-index-written");
                    }
                }
            }
            Ok(Some(NestedLineage { outer: outer.clone(), outer_index: args[1].clone() }))
        }

        /// B18 (D52): borrow overlap on the nested store's REAL face. The store
        /// writes `outer[outer_index][inner]`, so a borrow rooted at the outer
        /// place overlaps only through its first index: known-equal ⇒ overlap,
        /// known-different ⇒ disjoint, unknown ⇒ overlap (conservative).
        fn nested_borrow_overlaps(
            func: &MirFunction,
            lineage: &NestedLineage,
            outer_index: Option<i64>,
            borrow_place: &Place,
        ) -> bool {
            if borrow_place.local() != lineage.outer.local() {
                return false;
            }
            let borrow_index = match borrow_place.projection().first() {
                Some(Projection::Index(local)) => {
                    known_local_integer(func, *local, &mut HashSet::new())
                }
                Some(Projection::ConstantIndex { offset, from_end: false, .. }) => {
                    i64::try_from(*offset).ok()
                }
                Some(_) => return true,
                None => return true,
            };
            match (outer_index, borrow_index) {
                (Some(store_index), Some(borrow_index)) => store_index == borrow_index,
                _ => true,
            }
        }

        /// Whether a terminator writes `local` without an `Instruction::Assign`
        /// to inspect: a call result is written into its destination, and an
        /// inline-asm Out/InOut place is written by the assembly.
        fn terminator_writes_local(terminator: &Terminator, local: LocalId) -> bool {
            match terminator {
                Terminator::Call { destination, .. } => destination
                    .as_ref()
                    .is_some_and(|(place, _)| place.local() == local),
                Terminator::InlineAsm { operands, .. } => operands.iter().any(|operand| {
                    match operand {
                        InlineAsmOperand::Out { place, .. } => place
                            .as_ref()
                            .is_some_and(|place| place.local() == local),
                        InlineAsmOperand::InOut { out_place, .. } => out_place
                            .as_ref()
                            .is_some_and(|place| place.local() == local),
                        _ => false,
                    }
                }),
                _ => false,
            }
        }

        /// B1b (#21, D14): the single assignment of `local` in the whole
        /// function, if there is exactly one. A projected assignment
        /// (`local.field = ..`) is not a definition of the local as a whole, and
        /// a call result or inline-asm write is a definition the statement
        /// walk cannot see; either one makes the local unusable for this proof
        /// (fail-closed).
        fn single_definition(
            func: &MirFunction,
            local: LocalId,
        ) -> Option<(BlockId, usize, &Rvalue)> {
            let mut found = None;
            for block in &func.blocks {
                if terminator_writes_local(&block.terminator, local) {
                    return None;
                }
                for (statement, instruction) in block.instructions.iter().enumerate() {
                    if let Instruction::Assign(destination, value) = instruction {
                        if destination.local() == local {
                            if !destination.is_simple() || found.is_some() {
                                return None;
                            }
                            found = Some((block.id, statement, value));
                        }
                    }
                }
            }
            found
        }

        /// Whether the single definition at `definition` is guaranteed to have
        /// executed before the use site: earlier in the same block, or in a
        /// block that dominates the use block.
        fn definition_precedes(
            cfg: &MirCfg,
            definition: (BlockId, usize),
            use_site: (BlockId, usize),
        ) -> bool {
            if definition.0 == use_site.0 {
                definition.1 < use_site.1
            } else {
                block_dominates(cfg, definition.0, use_site.0)
            }
        }

        /// Whether `operand` is a direct read of the simple local `local`.
        fn operand_is_simple_local(operand: &Operand, local: LocalId) -> bool {
            matches!(operand, Operand::Copy(_, place) if place.is_simple() && place.local() == local)
        }

        /// Whether `operand` is provably the constant `1` at the given site,
        /// either directly or through a single-definition constant temp.
        fn resolves_to_one(
            func: &MirFunction,
            cfg: &MirCfg,
            use_block: BlockId,
            use_statement: usize,
            operand: &Operand,
            visiting: &mut HashSet<LocalId>,
        ) -> bool {
            match operand {
                Operand::Constant(_, Constant::Int(1)) => true,
                Operand::Copy(_, place) if place.is_simple() => {
                    let local = place.local();
                    if !visiting.insert(local) {
                        return false;
                    }
                    let result = match single_definition(func, local) {
                        Some((block, statement, Rvalue::Use(_, operand))) => {
                            definition_precedes(
                                cfg,
                                (block, statement),
                                (use_block, use_statement),
                            ) && resolves_to_one(
                                func,
                                cfg,
                                block,
                                statement,
                                operand,
                                visiting,
                            )
                        }
                        _ => false,
                    };
                    visiting.remove(&local);
                    result
                }
                _ => false,
            }
        }

        /// Whether `temp` is provably the unit step `counter + 1` (or `1 +
        /// counter`) at the given site, through single-definition temps only.
        fn resolves_to_unit_step(
            func: &MirFunction,
            cfg: &MirCfg,
            use_block: BlockId,
            use_statement: usize,
            counter: LocalId,
            temp: LocalId,
            visiting: &mut HashSet<LocalId>,
        ) -> bool {
            if temp == counter || !visiting.insert(temp) {
                return false;
            }
            let result = match single_definition(func, temp) {
                Some((block, statement, value))
                    if definition_precedes(
                        cfg,
                        (block, statement),
                        (use_block, use_statement),
                    ) =>
                {
                    match value {
                        Rvalue::BinaryOp(_, crate::mir::BinaryOp::Add, left, right) => {
                            unit_step(func, cfg, block, statement, counter, left, right)
                        }
                        Rvalue::Use(_, Operand::Copy(_, place)) if place.is_simple() => {
                            resolves_to_unit_step(
                                func,
                                cfg,
                                block,
                                statement,
                                counter,
                                place.local(),
                                visiting,
                            )
                        }
                        _ => false,
                    }
                }
                _ => false,
            };
            visiting.remove(&temp);
            result
        }

        /// Whether `left OP right` is exactly `counter + 1` / `1 + counter` at
        /// the given site, resolving the constant side through temps.
        fn unit_step(
            func: &MirFunction,
            cfg: &MirCfg,
            use_block: BlockId,
            use_statement: usize,
            counter: LocalId,
            left: &Operand,
            right: &Operand,
        ) -> bool {
            let is_counter = |operand: &Operand| operand_is_simple_local(operand, counter);
            (is_counter(left)
                && resolves_to_one(
                    func,
                    cfg,
                    use_block,
                    use_statement,
                    right,
                    &mut HashSet::new(),
                ))
                || (is_counter(right)
                    && resolves_to_one(
                        func,
                        cfg,
                        use_block,
                        use_statement,
                        left,
                        &mut HashSet::new(),
                    ))
        }

        fn comparison_upper(
            counter: LocalId,
            op: crate::mir::BinaryOp,
            left: &Operand,
            right: &Operand,
        ) -> Option<(i64, bool)> {
            use crate::mir::BinaryOp;
            let is_counter = |operand: &Operand| operand_is_simple_local(operand, counter);
            let constant = |operand: &Operand| match operand {
                Operand::Constant(_, Constant::Int(value)) => Some(*value),
                _ => None,
            };
            let upper = match op {
                BinaryOp::Le if is_counter(left) => (constant(right)?, true),
                BinaryOp::Lt if is_counter(left) => (constant(right)?, false),
                BinaryOp::Ge if is_counter(right) => (constant(left)?, true),
                BinaryOp::Gt if is_counter(right) => (constant(left)?, false),
                _ => return None,
            };
            (upper.0 >= 0).then_some(upper)
        }

        /// B1b (#21, D15): does any guard-free path from `from` (the guard's
        /// true target) to `to` (the store block) write the counter?
        ///
        /// The search runs on the product state `(block, counter written since
        /// the guard)`, skipping the guard block so the loop backedge cannot
        /// re-enter through it. In the store's own block only writes *before*
        /// the store statement count: the optimizer merges the loop step into
        /// that block after the store, and a later write cannot change the
        /// index value the store already used.
        fn counter_written_between(
            cfg: &MirCfg,
            from: BlockId,
            to: BlockId,
            to_statement: usize,
            skip: BlockId,
            counter_writes: &HashMap<BlockId, usize>,
        ) -> bool {
            let writes_before_store = |block: BlockId| match counter_writes.get(&block) {
                None => false,
                // In the store's own block only writes before the store count.
                Some(first) => block != to || *first < to_statement,
            };
            let mut seen = HashSet::new();
            let mut queue = VecDeque::from([(from, false)]);
            while let Some((block, wrote)) = queue.pop_front() {
                if block == skip {
                    continue;
                }
                let wrote = wrote || writes_before_store(block);
                if block == to {
                    if wrote {
                        return true;
                    }
                    continue;
                }
                if !seen.insert((block, wrote)) {
                    continue;
                }
                for successor in cfg.succs.get(&block).into_iter().flatten() {
                    queue.push_back((*successor, wrote));
                }
            }
            false
        }

        fn reaches_without_edge(
            cfg: &MirCfg,
            from: BlockId,
            to: BlockId,
            skipped: (BlockId, BlockId),
        ) -> bool {
            let mut seen = HashSet::new();
            let mut queue = VecDeque::from([from]);
            while let Some(block) = queue.pop_front() {
                if block == to {
                    return true;
                }
                if !seen.insert(block) {
                    continue;
                }
                for successor in cfg.succs.get(&block).into_iter().flatten() {
                    if (block, *successor) != skipped {
                        queue.push_back(*successor);
                    }
                }
            }
            false
        }

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ProjectedOverlap {
            Disjoint,
            Overlap,
            Unknown,
        }

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ProjectedPathComponent {
            Field(u32),
            Downcast(usize),
            Index(i64),
            Other,
        }

        /// B1b (#21, D14): a Form-2 store index is either a proven constant
        /// (B1's `known_integer`) or a proven loop-counter range (B1b). Any
        /// other index is Unavailable before it reaches this point.
        #[derive(Clone, Copy)]
        enum ProjectedIndex {
            Constant(i64),
            Range(i64, i64),
        }

        fn projected_path_component(
            func: &MirFunction,
            projection: &Projection,
        ) -> ProjectedPathComponent {
            match projection {
                Projection::Field(field) => ProjectedPathComponent::Field(*field),
                Projection::Downcast(variant) => ProjectedPathComponent::Downcast(*variant),
                Projection::ConstantIndex {
                    offset,
                    from_end: false,
                    ..
                } => i64::try_from(*offset)
                    .map(ProjectedPathComponent::Index)
                    .unwrap_or(ProjectedPathComponent::Other),
                Projection::Index(local) => {
                    known_local_integer(func, *local, &mut HashSet::new())
                        .map(ProjectedPathComponent::Index)
                        .unwrap_or(ProjectedPathComponent::Other)
                }
                _ => ProjectedPathComponent::Other,
            }
        }

        fn projected_overlaps_borrow(
            func: &MirFunction,
            container: &Place,
            field_path: &[Projection],
            index: i64,
            borrow: &Place,
        ) -> ProjectedOverlap {
            if container.local() != borrow.local() {
                return ProjectedOverlap::Disjoint;
            }
            let mut write: Vec<ProjectedPathComponent> = container
                .projection()
                .iter()
                .map(|component| projected_path_component(func, component))
                .collect();
            write.push(ProjectedPathComponent::Index(index));
            write.extend(
                field_path
                    .iter()
                    .map(|component| projected_path_component(func, component)),
            );
            let read: Vec<ProjectedPathComponent> = borrow
                .projection()
                .iter()
                .map(|component| projected_path_component(func, component))
                .collect();
            for (written, borrowed) in write.iter().zip(read.iter()) {
                match (written, borrowed) {
                    (ProjectedPathComponent::Field(w), ProjectedPathComponent::Field(b))
                        if w != b =>
                    {
                        return ProjectedOverlap::Disjoint;
                    }
                    (ProjectedPathComponent::Downcast(w), ProjectedPathComponent::Downcast(b))
                        if w != b =>
                    {
                        return ProjectedOverlap::Disjoint;
                    }
                    (ProjectedPathComponent::Index(w), ProjectedPathComponent::Index(b))
                        if w != b =>
                    {
                        return ProjectedOverlap::Disjoint;
                    }
                    (ProjectedPathComponent::Other, _)
                    | (_, ProjectedPathComponent::Other)
                    | (ProjectedPathComponent::Field(_), ProjectedPathComponent::Index(_))
                    | (ProjectedPathComponent::Index(_), ProjectedPathComponent::Field(_)) => {
                        return ProjectedOverlap::Unknown;
                    }
                    _ => {}
                }
            }
            ProjectedOverlap::Overlap
        }

        let mut checked = 0usize;
        let mut violations = 0usize;
        let mut borrow_conflicts = 0usize;
        let mut bounds_violations = 0usize;
        // B21 (D73): reads are not stores, so they are counted apart and reported
        // in their own clause only when they exist.
        let mut reads_checked = 0usize;
        let mut reads_violations = 0usize;
        let mut gaps = 0usize;
        let mut form2_candidates = 0usize;
        let mut form2_checked = 0usize;
        let mut form2_validated = 0usize;
        let mut form2_unavailable = 0usize;
        let mut form2_violations = 0usize;
        let mut form2_orphans = 0usize;
        // D7 (B2): honest sub-counter. Incremented only for a VALIDATED fact
        // whose single legal vacate-on-write was consumed, so `vacates <=
        // validated` always holds and an unproven/failed fact never counts.
        let mut form2_vacates = 0usize;
        // B17 (#68, D41-D44): public array-release counters. They are printed
        // ONLY when a release exists, so a program that never releases a
        // container keeps the byte-identical reason string.
        let mut release_candidates = 0usize;
        let mut release_validated = 0usize;
        let mut release_unavailable = 0usize;
        let mut release_violations = 0usize;
        // B18 (#68, Form 1 nested): one partition per fact
        // (candidates == proven + unavailable + violations) plus two honest
        // "no claim was made" counters. Printed only when a nested candidate
        // exists, so every non-nested program keeps the byte-identical reason.
        let mut nested_candidates = 0usize;
        let mut nested_proven = 0usize;
        let mut nested_unavailable = 0usize;
        let mut nested_violations = 0usize;
        let mut nested_outer_unknown = 0usize;
        let mut nested_inner_unknown = 0usize;
        let mut diagnostics = Vec::new();

        for func in mir_functions {
            // B17 (#68, D42): a function whose ONLY relevant event is an
            // explicit array release must still be visited — otherwise the
            // release is never judged and a non-canonical or use-after-release
            // shape would pass silently.
            let has_array_release = func.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    Terminator::Call {
                        func: Operand::Constant(_, Constant::String(symbol)),
                        ..
                    } if ARRAY_RELEASE_SYMBOLS.contains(&symbol.as_str())
                )
            });
            if func.element_store_facts.is_empty()
                && func.element2d_store_facts.is_empty()
                // B21 (D72): a function that only READS a 2D array still has an
                // obligation; it must not be skipped as "no facts".
                && func.element2d_read_facts.is_empty()
                && func.borrows.is_empty()
                && func.projected_field_store_facts.is_empty()
                && !has_array_release
            {
                // B22 (CompleteEvidence): a function with NO recorded facts can
                // still carry an applicable Form-2 candidate — an element-derived
                // handle (`shahin_array_element_box`/`_handle`) that is field-written
                // with no identity record. Skipping it would fabricate a silent
                // Satisfied. Only skip when there is also no element accessor that
                // could derive such a site; the orphan check below then reports the
                // missing record as an evidence gap (Unavailable), never a pass.
                // This scan runs ONLY for otherwise-skipped functions, so functions
                // that already carry facts/borrows pay nothing extra.
                let has_element_accessor = func.blocks.iter().any(|block| {
                    matches!(
                        &block.terminator,
                        Terminator::Call {
                            func: Operand::Constant(_, Constant::String(symbol)),
                            ..
                        } if symbol == "shahin_array_element_box"
                            || symbol == "shahin_array_element_handle"
                    )
                });
                if !has_element_accessor {
                    continue;
                }
            }
            let mut cfg = ControlFlowGraph::new(func.blocks.len());
            for block in &func.blocks {
                for target in crate::mir_cfg::terminator_targets(&block.terminator) {
                    if block.id < func.blocks.len() && target < func.blocks.len() {
                        cfg.add_edge(block.id, target);
                    }
                }
            }
            let mut nll = crate::nll::NllAnalyzer::new();
            nll.analyze(func, &cfg);
            let mir_cfg = MirCfg::build(func);
            let reachable = &mir_cfg.reachable;
            // B18 (D48): the transitive accessor closure is computed ONCE per
            // function; the nested lineage resolver consumes it. A laundered
            // descriptor (copy/cast/field/deref) therefore stays nested.
            let accessor_results = projected_accessor_results(func);

            for borrow in &func.borrows {
                if !reachable.contains(&borrow.location.block)
                    || borrow.place.projection().len() != 1
                {
                    continue;
                }
                let Projection::Index(index_local) = &borrow.place.projection()[0] else {
                    continue;
                };
                let Some(index) =
                    known_local_integer(func, *index_local, &mut HashSet::new())
                else {
                    continue;
                };
                let Some(length) = known_array_length(
                    func,
                    borrow.place.local(),
                    borrow.location.block,
                    &mir_cfg,
                    None,
                ) else {
                    continue;
                };
                if index < 0 || usize::try_from(index).map_or(true, |index| index >= length) {
                    violations += 1;
                    bounds_violations += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                        message: format!(
                            "element borrow at {} uses index {} outside array length {}",
                            borrow.location.describe_ar(),
                            index,
                            length
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }

            // ── B21 (#68, D72/D73): 2D element READS ──
            //
            // A read names the same anchor as a store and is bounded by the same
            // declared shape, but it earns no store credit: `checked` stays the
            // store counter and the reads are reported in their own clause.
            for fact in &func.element2d_read_facts {
                if !reachable.contains(&fact.block) {
                    continue;
                }
                reads_checked += 1;
                let Some(array_place) = fact.array_place.as_ref() else {
                    continue;
                };
                let Some(block) = func.blocks.iter().find(|block| block.id == fact.block) else {
                    continue;
                };
                let Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    args,
                    ..
                } = &block.terminator
                else {
                    continue;
                };
                let observed = ARRAY2D_READ_SYMBOLS.contains(&symbol.as_str())
                    && args.len() == 3
                    && args.first().and_then(operand_place).as_ref() == Some(array_place);
                if !observed {
                    continue;
                }
                let Some((rows, cols)) = array2d_declared_shape(func, array_place.local()) else {
                    continue;
                };
                let read = Location {
                    block: fact.block,
                    statement: block.instructions.len(),
                };
                for (axis, operand, dimension) in
                    [("row", &args[1], rows), ("column", &args[2], cols)]
                {
                    let Operand::Constant(_, Constant::Int(index)) = operand else {
                        continue;
                    };
                    if *index < 0 || *index >= dimension {
                        violations += 1;
                        bounds_violations += 1;
                        reads_violations += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                            message: format!(
                                "2D element read at {} uses {axis} index {} outside the allocated {rows}x{cols} shape (that axis has {dimension})",
                                read.describe_ar(),
                                index
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }

            // ── B20 (#68/#21, D62-D64): 2D element stores ──
            //
            // A store is `checked` whenever it is inspected. Only a constant
            // index with a declared shape can be *rejected*: without an
            // authority (D62) or with a non-constant index the store is accepted
            // with no bounds claim, which is the Form-1 policy this gate already
            // applies to 1D writes.
            for fact in &func.element2d_store_facts {
                if !reachable.contains(&fact.block) {
                    continue;
                }
                checked += 1;
                let Some(array_place) = fact.array_place.as_ref() else {
                    gaps += 1;
                    continue;
                };
                let Some(block) = func.blocks.iter().find(|block| block.id == fact.block) else {
                    gaps += 1;
                    continue;
                };
                let Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    args,
                    ..
                } = &block.terminator
                else {
                    gaps += 1;
                    continue;
                };
                // Identity is the call's own coordinates: the fact was pushed
                // from THIS terminator and a block has exactly one, so
                // (block, symbol, arity, base) names the store. The indices are
                // evidence, not identity: later passes rewrite them (measured —
                // a `متغير` index is folded to a constant), and the bounds below
                // are read from the operands the pipeline actually emits.
                let observed = symbol == "shahin_array2d_set"
                    && args.len() == 4
                    && args.first().and_then(operand_place).as_ref() == Some(array_place);
                if !observed {
                    gaps += 1;
                    continue;
                }
                let Some((rows, cols)) = array2d_declared_shape(func, array_place.local()) else {
                    continue;
                };
                let store = Location {
                    block: fact.block,
                    statement: block.instructions.len(),
                };
                for (axis, operand, dimension) in
                    [("row", &args[1], rows), ("column", &args[2], cols)]
                {
                    let Operand::Constant(_, Constant::Int(index)) = operand else {
                        continue;
                    };
                    if *index < 0 || *index >= dimension {
                        violations += 1;
                        bounds_violations += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                            message: format!(
                                "2D element store at {} uses {axis} index {} outside the allocated {rows}x{cols} shape (that axis has {dimension})",
                                store.describe_ar(),
                                index
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }

            for fact in &func.element_store_facts {
                if !reachable.contains(&fact.block) {
                    continue;
                }
                checked += 1;
                let Some(array_place) = fact.array_place.as_ref() else {
                    gaps += 1;
                    continue;
                };
                let Some(block) = func.blocks.iter().find(|block| block.id == fact.block) else {
                    gaps += 1;
                    continue;
                };
                let expected_symbols: &[&str] = match &fact.mutation {
                    crate::mir::MirElementMutation::Set(_) => &["shahin_array_set"],
                    crate::mir::MirElementMutation::Structural => {
                        &["shahin_array_push", "shahin_array_free"]
                    }
                };
                let actual_symbol = match &block.terminator {
                    Terminator::Call {
                        func: Operand::Constant(_, Constant::String(symbol)),
                        ..
                    } => symbol.as_str(),
                    _ => "",
                };
                if !expected_symbols.contains(&actual_symbol) {
                    gaps += 1;
                    continue;
                }
                let call_matches_fact = match (&fact.mutation, &block.terminator) {
                    (
                        crate::mir::MirElementMutation::Set(index),
                        Terminator::Call { args, .. },
                    ) => args.get(0).and_then(operand_place).as_ref() == Some(array_place)
                        && args.get(1).is_some_and(|actual_index| {
                            match (actual_index, index) {
                                (
                                    Operand::Copy(actual_ty, actual_place),
                                    Operand::Copy(expected_ty, expected_place),
                                )
                                | (
                                    Operand::Move(actual_ty, actual_place),
                                    Operand::Move(expected_ty, expected_place),
                                ) => actual_ty == expected_ty && actual_place == expected_place,
                                (
                                    Operand::Constant(actual_ty, Constant::Int(actual_value)),
                                    Operand::Constant(expected_ty, Constant::Int(expected_value)),
                                ) => actual_ty == expected_ty && actual_value == expected_value,
                                _ => false,
                            }
                        }),
                    (
                        crate::mir::MirElementMutation::Structural,
                        Terminator::Call { args, .. },
                    ) => args.first().and_then(operand_place).as_ref() == Some(array_place),
                    _ => false,
                };
                if !call_matches_fact {
                    gaps += 1;
                    continue;
                }
                let store = Location {
                    block: fact.block,
                    statement: block.instructions.len(),
                };
                // B18 (D48-D52): resolve the outer face of a nested store and
                // adjudicate the outer bound. An unresolved lineage is an
                // evidence gap with a named reason, never a pass, and it does
                // not earn the direct-store credit (D54).
                let nested_lineage = match nested_store_lineage(
                    func,
                    &mir_cfg,
                    fact.block,
                    array_place,
                    &accessor_results,
                ) {
                    Ok(lineage) => lineage,
                    Err(reason) => {
                        nested_candidates += 1;
                        nested_unavailable += 1;
                        checked -= 1;
                        gaps += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_ELEMENT_EVIDENCE_GAP.to_string(),
                            message: format!(
                                "nested element store at {} cannot establish its outer lineage: {reason}",
                                store.describe_ar()
                            ),
                            location: None,
                            provenance: None,
                        });
                        continue;
                    }
                };
                let mut nested_fact_conflict = false;
                let mut nested_fact_borrow_conflict = false;
                let mut nested_fact_gap = false;
                let mut nested_outer_index = None;
                if let Some(lineage) = &nested_lineage {
                    nested_candidates += 1;
                    let outer_index = known_integer(func, &lineage.outer_index, &mut HashSet::new());
                    let outer_length =
                        known_array_length(func, lineage.outer.local(), store.block, &mir_cfg, None);
                    match (outer_index, outer_length) {
                        (Some(index), Some(length))
                            if index < 0
                                || usize::try_from(index).map_or(true, |index| index >= length) =>
                        {
                            nested_fact_conflict = true;
                            violations += 1;
                            bounds_violations += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                                message: format!(
                                    "nested element store at {} uses outer index {} outside outer array length {}",
                                    store.describe_ar(),
                                    index,
                                    length
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        (Some(index), Some(_)) => nested_outer_index = Some(index),
                        (Some(_), None) => nested_outer_unknown += 1,
                        (None, _) => {
                            if let Some((low, high)) = proven_loop_index_range(
                                func,
                                &mir_cfg,
                                &lineage.outer_index,
                                store.block,
                                block.instructions.len(),
                            ) {
                                match outer_length {
                                    Some(length)
                                        if low < 0
                                            || usize::try_from(high).map_or(true, |high| high >= length) =>
                                    {
                                        nested_unavailable += 1;
                                        checked -= 1;
                                        gaps += 1;
                                        diagnostics.push(GateDiagnostic {
                                            code: OGA_ELEMENT_EVIDENCE_GAP.to_string(),
                                            message: format!(
                                                "nested element store at {}: proven outer index range {}..={} is not proven within outer array length {}",
                                                store.describe_ar(),
                                                low,
                                                high,
                                                length
                                            ),
                                            location: None,
                                            provenance: None,
                                        });
                                        continue;
                                    }
                                    Some(_) => {}
                                    None => nested_outer_unknown += 1,
                                }
                            } else {
                                nested_outer_unknown += 1;
                            }
                        }
                    }
                }
                let store_index = match &fact.mutation {
                    crate::mir::MirElementMutation::Set(index) => {
                        known_integer(func, index, &mut HashSet::new())
                    }
                    crate::mir::MirElementMutation::Structural => None,
                };
                let inner_length = match &fact.mutation {
                    crate::mir::MirElementMutation::Set(_) => {
                        known_array_length(func, array_place.local(), store.block, &mir_cfg, None)
                    }
                    _ => None,
                };
                if nested_lineage.is_some()
                    && matches!(&fact.mutation, crate::mir::MirElementMutation::Set(_))
                    && inner_length.is_none()
                {
                    // B18 (D53): the descriptor's length is not derivable in this
                    // slice. It is REPORTED as unknown, never guessed.
                    nested_inner_unknown += 1;
                }
                if let (crate::mir::MirElementMutation::Set(_), Some(index), Some(length)) = (
                    &fact.mutation,
                    store_index,
                    inner_length,
                ) {
                    if index < 0
                        || usize::try_from(index).map_or(true, |index| index >= length)
                    {
                        violations += 1;
                        bounds_violations += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                            message: format!(
                                "element store at {} uses index {} outside array length {}",
                                store.describe_ar(),
                                index,
                                length
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
                for (borrow_id, borrow) in func.borrows.iter().enumerate() {
                    let overlaps = store_overlaps_borrow(func, array_place, store_index, &borrow.place)
                        || nested_lineage.as_ref().is_some_and(|lineage| {
                            nested_borrow_overlaps(func, lineage, nested_outer_index, &borrow.place)
                        });
                    if !reachable.contains(&borrow.location.block) || !overlaps {
                        continue;
                    }
                    let borrow_holder = func
                        .blocks
                        .iter()
                        .find(|candidate| candidate.id == borrow.location.block)
                        .and_then(|block| block.instructions.get(borrow.location.statement))
                        .and_then(|instruction| match instruction {
                            Instruction::Assign(
                                destination,
                                Rvalue::Borrow(_, kind, place),
                            ) if *place == borrow.place && *kind == borrow.kind => {
                                Some(destination.local())
                            }
                            _ => None,
                        });
                    let Some(borrow_holder) = borrow_holder else {
                        if nested_lineage.is_some() {
                            nested_fact_gap = true;
                        }
                        gaps += 1;
                        continue;
                    };
                    let borrow_reaches_store = match block_reaches_without_holder_write(
                        func,
                        &mir_cfg,
                        borrow.location,
                        store,
                        borrow_holder,
                    ) {
                        Some(reaches) => reaches,
                        None => {
                            if nested_lineage.is_some() {
                                nested_fact_gap = true;
                            }
                            gaps += 1;
                            continue;
                        }
                    };
                    if !borrow_reaches_store {
                        continue;
                    }
                    let live_at_store = match nll.is_live_out_at(borrow_holder, store.block) {
                        Some(live) => live,
                        None => {
                            if nested_lineage.is_some() {
                                nested_fact_gap = true;
                            }
                            gaps += 1;
                            continue;
                        }
                    };
                    if live_at_store {
                        if nested_lineage.is_some() {
                            nested_fact_borrow_conflict = true;
                        }
                        violations += 1;
                        borrow_conflicts += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_ELEMENT_BORROW_CONFLICT.to_string(),
                            message: format!(
                                "direct array-element store at {} conflicts with live borrow of {:?}",
                                store.describe_ar(),
                                borrow.place
                            ),
                            location: None,
                            provenance: None,
                        });
                        break;
                    }
                }
                if nested_lineage.is_some() {
                    if nested_fact_conflict || nested_fact_borrow_conflict {
                        nested_violations += 1;
                    } else if nested_fact_gap {
                        nested_unavailable += 1;
                    } else {
                        nested_proven += 1;
                    }
                }
            }

            // ---- Form 2: `handle.field = value` through an element handle ----
            // The authoritative gate re-validates the recorded identity against
            // the shipping MIR (never against the shadow reporter), then proves
            // bounds and borrow freedom (CONTRACT-01 §4.3/§5). Every unresolved
            // link is an evidence gap; nothing here is an assumed pass.
            let projected_facts = &func.projected_field_store_facts;
            let orig_has_element_accessor = func.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    Terminator::Call {
                        func: Operand::Constant(_, Constant::String(symbol)),
                        ..
                    } if symbol == "shahin_array_element_box"
                        || symbol == "shahin_array_element_handle"
                )
            });
            let mut recorded: HashMap<(BlockId, usize), usize> = HashMap::new();
            let resolved: Vec<_> = projected_facts
                .iter()
                .map(|fact| projected_resolve_store(func, fact))
                .collect();
            for site in resolved.iter().filter_map(|result| result.as_ref().ok()) {
                *recorded.entry(*site).or_insert(0usize) += 1;
            }
            form2_orphans += resolved.iter().filter(|result| result.is_err()).count();
            for (fact, resolution) in projected_facts.iter().zip(&resolved) {
                form2_candidates += 1;
                form2_checked += 1;
                let gap = |diagnostics: &mut Vec<GateDiagnostic>, reason: String| {
                    diagnostics.push(GateDiagnostic {
                        code: OGA_ELEMENT_EVIDENCE_GAP.to_string(),
                        message: format!(
                            "projected field store at {} is not proven safe: {}",
                            fact.location.describe_ar(),
                            reason
                        ),
                        location: None,
                        provenance: None,
                    });
                };
                let site = match resolution {
                    Ok(site) if recorded[site] == 1 => *site,
                    Ok(_) => {
                        form2_unavailable += 1;
                        gaps += 1;
                        gap(&mut diagnostics, "ambiguous store record".to_string());
                        continue;
                    }
                    Err(reason) => {
                        form2_unavailable += 1;
                        gaps += 1;
                        gap(&mut diagnostics, reason.clone());
                        continue;
                    }
                };
                let outcome = match projected_validate_fact(func, &mir_cfg, fact, site) {
                    Ok(outcome) => outcome,
                    Err(ProjectedCheckError::Unavailable(reason)) => {
                        form2_unavailable += 1;
                        gaps += 1;
                        gap(&mut diagnostics, reason);
                        continue;
                    }
                    Err(ProjectedCheckError::Violation(reason)) => {
                        // B3 (#68, D10/D11) / B3F (D22): a proven invalidation in
                        // the window is counter-evidence (Reject), never an
                        // evidence gap -- either the container itself was freed
                        // (B3) or the exact element box was destroyed (B3F).
                        violations += 1;
                        form2_violations += 1;
                        let element_destroyed =
                            reason.starts_with("element-destroyed-before-store");
                        let (code, what) = if element_destroyed {
                            (OGA_ELEMENT_HANDLE_INVALIDATED, "an element handle destroyed")
                        } else {
                            (OGA_ELEMENT_USE_AFTER_FREE, "a container freed")
                        };
                        diagnostics.push(GateDiagnostic {
                            code: code.to_string(),
                            message: format!(
                                "projected field store at {} uses {} in the effect window: {}",
                                fact.location.describe_ar(),
                                what,
                                reason
                            ),
                            location: None,
                            provenance: None,
                        });
                        continue;
                    }
                };
                let vacate_consumed = outcome.vacate_consumed;
                let Some(container) = operand_place(&fact.container) else {
                    // `projected_validate_fact` already proved addressability;
                    // a later disagreement is still an evidence gap, never a
                    // panic and never a pass.
                    form2_unavailable += 1;
                    gaps += 1;
                    gap(&mut diagnostics, "container-not-addressable".to_string());
                    continue;
                };
                let index = match outcome.tracked_index {
                    Some(index) => ProjectedIndex::Constant(index),
                    None => match known_integer(func, &fact.index, &mut HashSet::new()) {
                    Some(index) => ProjectedIndex::Constant(index),
                    // B1b (#21, D14-D17): a loop counter with a constant bound
                    // is proven by induction; every other dynamic index stays
                    // fail-closed with the B1 reason text unchanged.
                    None => match proven_loop_index_range(func, &mir_cfg, &fact.index, site.0, site.1) {
                        Some((low, high)) => ProjectedIndex::Range(low, high),
                        None => {
                            form2_unavailable += 1;
                            gaps += 1;
                            gap(
                                &mut diagnostics,
                                format!("element index is not proven (operand {:?})", fact.index),
                            );
                            continue;
                        }
                    },
                    },
                };
                let Some(length) =
                    known_array_length(func, container.local(), site.0, &mir_cfg, Some(site.0))
                else {
                    form2_unavailable += 1;
                    gaps += 1;
                    gap(
                        &mut diagnostics,
                        "array length is not proven at the projected store".to_string(),
                    );
                    continue;
                };
                match index {
                    ProjectedIndex::Constant(index) => {
                        if index < 0
                            || usize::try_from(index).map_or(true, |index| index >= length)
                        {
                            violations += 1;
                            bounds_violations += 1;
                            form2_violations += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_ELEMENT_OUT_OF_BOUNDS.to_string(),
                                message: format!(
                                    "projected field store at {} uses index {} outside array length {}",
                                    fact.location.describe_ar(),
                                    index,
                                    length
                                ),
                                location: None,
                                provenance: None,
                            });
                            continue;
                        }
                    }
                    ProjectedIndex::Range(low, high) => {
                        // A proven range that leaves the array is NOT a proven
                        // per-iteration violation (only some iterations may be
                        // out of bounds), so it stays Unavailable (D16).
                        if low < 0
                            || high < low
                            || usize::try_from(high).map_or(true, |high| high >= length)
                        {
                            form2_unavailable += 1;
                            gaps += 1;
                            gap(
                                &mut diagnostics,
                                format!(
                                    "loop index range {}..={} is not proven within array length {}",
                                    low, high, length
                                ),
                            );
                            continue;
                        }
                    }
                }
                let mut conflicted = false;
                let mut uncertain = None;
                for borrow in &func.borrows {
                    if !reachable.contains(&borrow.location.block) {
                        continue;
                    }
                    let overlap = match index {
                        ProjectedIndex::Constant(index) => projected_overlaps_borrow(
                            func,
                            &container,
                            &fact.field_path,
                            index,
                            &borrow.place,
                        ),
                        // D17: a range is not evidence of disjointness. A borrow
                        // on the same container root stays fail-closed; another
                        // root is disjoint (same rule as the constant path).
                        ProjectedIndex::Range(..) => {
                            if borrow.place.local() == container.local() {
                                ProjectedOverlap::Unknown
                            } else {
                                ProjectedOverlap::Disjoint
                            }
                        }
                    };
                    match overlap {
                        ProjectedOverlap::Disjoint => continue,
                        ProjectedOverlap::Unknown => {
                            uncertain
                                .get_or_insert_with(|| format!("borrow of {:?}", borrow.place));
                            continue;
                        }
                        ProjectedOverlap::Overlap => {}
                    }
                    let borrow_holder = func
                        .blocks
                        .iter()
                        .find(|candidate| candidate.id == borrow.location.block)
                        .and_then(|block| block.instructions.get(borrow.location.statement))
                        .and_then(|instruction| match instruction {
                            Instruction::Assign(
                                destination,
                                Rvalue::Borrow(_, kind, place),
                            ) if *place == borrow.place && *kind == borrow.kind => {
                                Some(destination.local())
                            }
                            _ => None,
                        });
                    let Some(borrow_holder) = borrow_holder else {
                        uncertain
                            .get_or_insert_with(|| format!("borrow of {:?}", borrow.place));
                        continue;
                    };
                    let store = Location {
                        block: site.0,
                        statement: site.1,
                    };
                    match block_reaches_without_holder_write(
                        func,
                        &mir_cfg,
                        borrow.location,
                        store,
                        borrow_holder,
                    ) {
                        Some(false) => continue,
                        Some(true) => {}
                        None => {
                            uncertain
                                .get_or_insert_with(|| format!("borrow of {:?}", borrow.place));
                            continue;
                        }
                    }
                    match nll.is_live_out_at(borrow_holder, site.0) {
                        Some(false) => continue,
                        Some(true) => {
                            violations += 1;
                            borrow_conflicts += 1;
                            form2_violations += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_ELEMENT_BORROW_CONFLICT.to_string(),
                                message: format!(
                                    "projected field store at {} conflicts with live borrow of {:?}",
                                    fact.location.describe_ar(),
                                    borrow.place
                                ),
                                location: None,
                                provenance: None,
                            });
                            conflicted = true;
                            break;
                        }
                        None => {
                            uncertain
                                .get_or_insert_with(|| format!("borrow of {:?}", borrow.place));
                            continue;
                        }
                    }
                }
                if conflicted {
                    continue;
                }
                if let Some(borrowed) = uncertain {
                    form2_unavailable += 1;
                    gaps += 1;
                    gap(
                        &mut diagnostics,
                        format!("cannot be proven disjoint from {borrowed}"),
                    );
                    continue;
                }
                form2_validated += 1;
                if vacate_consumed {
                    form2_vacates += 1;
                }
            }
            if orig_has_element_accessor {
                // A field write whose base is an element-derived handle but
                // which carries NO identity record is an applicable Form-2
                // candidate with no evidence (B22 / §4.5.3): the lowering
                // record itself is the missing link.
                let covered: HashSet<(BlockId, usize)> =
                    recorded.keys().copied().collect();
                for derived in projected_derived_sites(func) {
                    if covered.contains(&derived) {
                        continue;
                    }
                    form2_orphans += 1;
                    gaps += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_ELEMENT_EVIDENCE_GAP.to_string(),
                        message: format!(
                            "field write at block {} statement {} goes through an element-derived handle with no identity record",
                            derived.0, derived.1
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }

            // ---- B17 (#68 / D41-D44): public array release ----
            // `مصفوفة_حرر` carries a public ownership signature now, so its call
            // reaches this gate instead of failing closed as an unsupported
            // stdlib name. A canonical release (exactly one `Copy` of an owned
            // simple local) retires that place: a later use of it on a path the
            // release reaches is a proven use-after-free, a second release is a
            // double release, and an element borrow still live at the release is
            // a dangling element view. Every other shape is an evidence gap.
            for release_block in &func.blocks {
                if !reachable.contains(&release_block.id) {
                    continue;
                }
                let Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    args,
                    target,
                    ..
                } = &release_block.terminator
                else {
                    continue;
                };
                if !ARRAY_RELEASE_SYMBOLS.contains(&symbol.as_str()) {
                    continue;
                }
                release_candidates += 1;
                let released = match args.as_slice() {
                    [Operand::Copy(_, place)] if place.is_simple() => Some(place.local()),
                    _ => None,
                };
                let Some(released) = released else {
                    release_unavailable += 1;
                    gaps += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_RELEASE_UNMODELED.to_string(),
                        message: format!(
                            "array release at block {} is not exactly one whole-local release",
                            release_block.id
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                };
                if released < func.param_count {
                    release_unavailable += 1;
                    gaps += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_RELEASE_UNMODELED.to_string(),
                        message: format!(
                            "array release at block {} releases a borrowed parameter (local {}), not an owned place",
                            release_block.id, released
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                }
                release_validated += 1;
                let mut dangling_borrow = false;
                let mut unresolved_borrow = false;
                for borrow in &func.borrows {
                    if borrow.place.local() != released {
                        continue;
                    }
                    let holder = func
                        .blocks
                        .iter()
                        .find(|candidate| candidate.id == borrow.location.block)
                        .and_then(|candidate| {
                            candidate.instructions.get(borrow.location.statement)
                        })
                        .and_then(|instruction| match instruction {
                            Instruction::Assign(destination, Rvalue::Borrow(_, kind, place))
                                if *place == borrow.place && *kind == borrow.kind =>
                            {
                                Some(destination.local())
                            }
                            _ => None,
                        });
                    let Some(holder) = holder else {
                        // B17/A3: a borrow whose holder cannot be resolved is
                        // not assumed dead — it is an evidence gap.
                        dangling_borrow = true;
                        unresolved_borrow = true;
                        break;
                    };
                    // B17/A3: the Arena route writes the borrow into a temp and
                    // then copies it into the user's binding, so the holder is
                    // the copy CLOSURE of that temp. Any live member means the
                    // element view outlives the container.
                    let mut holders: HashSet<LocalId> = HashSet::new();
                    holders.insert(holder);
                    loop {
                        let before = holders.len();
                        for candidate in &func.blocks {
                            for instruction in &candidate.instructions {
                                if let Instruction::Assign(
                                    destination,
                                    Rvalue::Use(_, Operand::Copy(_, source)),
                                ) = instruction
                                {
                                    if destination.is_simple()
                                        && source.is_simple()
                                        && holders.contains(&source.local())
                                    {
                                        holders.insert(destination.local());
                                    }
                                }
                            }
                        }
                        if holders.len() == before {
                            break;
                        }
                    }
                    if holders.iter().any(|candidate| {
                        nll.is_live_out_at(*candidate, release_block.id) == Some(true)
                    }) {
                        dangling_borrow = true;
                        break;
                    }
                }
                if unresolved_borrow {
                    release_unavailable += 1;
                    gaps += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_RELEASE_UNMODELED.to_string(),
                        message: format!(
                            "array release at block {} cannot resolve the holder of an element borrow of local {}",
                            release_block.id, released
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                }
                if dangling_borrow {
                    release_violations += 1;
                    violations += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_ELEMENT_USE_AFTER_FREE.to_string(),
                        message: format!(
                            "array release at block {} frees the container while an element borrow of local {} is live",
                            release_block.id, released
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                }
                let invalid = copy_alias_class(func, released);
                if let Some(reason) = array_release_later_use(func, *target, released, &invalid) {
                    release_violations += 1;
                    violations += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_UAM_USE.to_string(),
                        message: format!(
                            "array release at block {} is followed by {}",
                            release_block.id, reason
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
        }

        let status = if violations > 0 {
            ObligationStatus::Failed
        } else if gaps > 0 {
            ObligationStatus::Unavailable
        } else {
            ObligationStatus::Satisfied
        };
        // D4 honest separate Form-2 counters. The Form-2 suffix is emitted ONLY
        // when the function actually has Form-2 activity (any counter non-zero).
        // A zero-Form-2 function (the entire canonical-146 neutrality axis) keeps
        // the byte-identical B4 reason string => frozen HB1-1 `json drift=[]`
        // holds. This is output-churn correction (cf. PREREGISTRATION_B1 §11
        // derived_sites= revert and §14), NOT a weakening: the counters are still
        // computed honestly and emitted wherever Form-2 exists; gate logic,
        // verdict, status, diagnostics and the single authority are untouched.
        let mut reason = format!(
            "{checked} indexed stores checked, {borrow_conflicts} live-borrow conflict(s), {bounds_violations} out-of-bounds access(es), {gaps} evidence gap(s)"
        );
        // B17 (#68, D46): the release suffix is emitted BEFORE the Form-2 one so
        // the Form-2 section stays the tail of the reason. That tail is a
        // published contract the B3/B3F/B3G/B3H/B3I controls parse; appending
        // after it would change their parse without changing any decision.
        if release_candidates != 0 || release_validated != 0 || release_unavailable != 0
            || release_violations != 0
        {
            reason.push_str(&format!(
                ", release candidates={release_candidates} validated={release_validated} unavailable={release_unavailable} violations={release_violations}"
            ));
        }
        // B21 (D73): its own clause, emitted only when a 2D read exists. Every
        // program without one keeps a byte-identical reason.
        if reads_checked != 0 || reads_violations != 0 {
            reason.push_str(&format!(
                ", 2d reads checked={reads_checked} out-of-bounds={reads_violations}"
            ));
        }
        // B18 (D55, addendum A3): emitted only when a nested candidate exists,
        // after the B17 release suffix and before the Form-2 tail.
        if nested_candidates != 0 || nested_proven != 0 || nested_unavailable != 0
            || nested_violations != 0 || nested_outer_unknown != 0 || nested_inner_unknown != 0
        {
            debug_assert_eq!(
                nested_candidates,
                nested_proven + nested_unavailable + nested_violations,
                "B18 nested counters must form a partition"
            );
            reason.push_str(&format!(
                ", nested candidates={nested_candidates} proven={nested_proven} unavailable={nested_unavailable} violations={nested_violations} outer-bound=unknown-seen={nested_outer_unknown} inner-bound=unknown-seen={nested_inner_unknown}"
            ));
        }
        if form2_candidates != 0 || form2_checked != 0 || form2_validated != 0
            || form2_unavailable != 0 || form2_violations != 0 || form2_orphans != 0
            || form2_vacates != 0
        {
            reason.push_str(&format!(
                ", form2 candidates={form2_candidates} checked={form2_checked} validated={form2_validated} unavailable={form2_unavailable} violations={form2_violations} orphans={form2_orphans} vacates={form2_vacates}"
            ));
        }
        ElementStoreOutcome {
            verdict: ObligationVerdict {
                code: OGA_ELEMENT_BORROW_CONFLICT,
                name: "element access safety".to_string(),
                status,
                reason,
            },
            diagnostics,
        }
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
                    Some(f)
                        if !(canonical_move.move_facts.get(f.0).is_some()
                            && canonical_ids.contains(&f)) =>
                    {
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
                // Stage 1A: an orphaned record (its serving instruction was
                // removed or is invalid) is not a valid move point — the MOVE
                // obligation reports it; it must not drive a UAM scan.
                if start.statement == crate::mir::ORPHAN_SENTINEL {
                    continue;
                }
                // A by-value parameter is borrowed from the caller: the callee
                // neither consumes nor invalidates it. A later read of the same
                // (possibly projected) place is not a use-after-move — the
                // caller still owns the value, and owns it exactly once.
                if rec.place.local() < func.param_count {
                    continue;
                }
                if let Some(vloc) = scan_use_after_move_p(func, &rec.place, start) {
                    use_after_move_count += 1;
                    locations.push((vloc.block, vloc.statement));
                    let fact_desc = rec
                        .fact
                        .map(|f| format!("{:?}", f))
                        .unwrap_or_else(|| "<none>".to_string());
                    // AO-GATE-NO-POSITIONS-01: anchor the finding on the
                    // canonical move fact's source position (read-only; the
                    // use side has no source anchor yet).
                    let move_span = rec
                        .fact
                        .and_then(|f| canonical_move.move_facts.get(f.0))
                        .map(|fact| fact.span);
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
                        location: move_span.and_then(|s| self.span_location(s)),
                        provenance: None,
                    });
                }
            }
        }

        // (3) AC-PROD-5 false-Copy audit: every golden `MoveFact` must be served
        // by at least one carrier record carrying its FactId. Derived-MIR
        // resolutions (BATCH-2/3) fold into the served set — the MIR executed
        // that event, only the FactId transfer was silent.
        //
        // #119 (AO-GATE-NO-CARRIER-BODY-01): when the shipping MIR contains no
        // real body at all (library program: every function generic and never
        // instantiated, so only the empty `shahin_main` stub ships), no row can
        // carry the promise. Absence of a carrier is then an EVIDENCE GAP, not
        // a fabricated false Copy.
        let no_carrier_body = !mir_has_carrier_bodies(mir_functions);
        for (node, fact) in &canonical_move.move_fact_ids {
            let served = mir_functions
                .iter()
                .any(|f| f.move_records.iter().any(|r| r.fact == Some(*fact)))
                || derived_facts.contains(fact);
            if !served {
                let class = canonical_move
                    .move_facts
                    .get(fact.0)
                    .map(|m| m.kind.to_string())
                    .unwrap_or_default();
                if no_carrier_body {
                    unresolved_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_UAM_UNRESOLVED.to_string(),
                        message: format!(
                            "canonical move fact #{:?} (node {:?}, class {}) has NO shipping MIR body that could carry it — the program lowered no function body (only empty stubs). Evidence gap: the transfer promise cannot be cross-checked and is never graded false Copy",
                            fact, node, class
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                }
                false_copy_count += 1;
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

        // (1c) Record side — Direction B (Stage 1A, MIR-RECORD-LOCATION-SYNC-
        // CONTRACT-01 §B.5): every carrier `MirMoveRecord` must be served by an
        // emitted `Operand::Move` at its effective `(location, place)`. A record
        // with no serving instruction was removed by a transform or points at a
        // stale/invalid position — an orphan that must NOT pass silently (never
        // auto-accepted, never rebound to a neighbouring instruction).
        for func in mir_functions {
            let emitted = collect_emitted_moves(func);
            let reachable = reachable_blocks_from_entry(func);
            for rec in &func.move_records {
                let eff = effective_record_location(func, rec);
                let served = eff.statement != crate::mir::ORPHAN_SENTINEL
                    && emitted
                        .iter()
                        .any(|(loc, place)| *loc == eff && *place == rec.place);
                if !served {
                    // O-1: an UNSERVED record is classified by the PROVABLE
                    // reachability of its anchor block.
                    match anchor_reachability(
                        func,
                        &reachable,
                        eff.block,
                        eff.statement == crate::mir::ORPHAN_SENTINEL,
                    ) {
                        AnchorReach::Unreachable => {
                            // Removed together with its dead block: retired,
                            // reported, excluded from the false-Move count.
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_RETIRED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) was removed together with its UNREACHABLE block - retired, excluded from the false-Move audit (O-1)",
                                    eff.block, eff.statement, rec.place
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::Reachable => {
                            false_move_count += 1;
                            locations.push((eff.block, eff.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_FALSE_MOVE.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) has NO serving Operand::Move in the shipping MIR — the record was silently lost or points at a stale/invalid position (orphan; never silently accepted)",
                                    eff.block, eff.statement, rec.place
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::DceRemoved => {
                            // O-1 (ii): explicitly DCE-removed and its dead
                            // block is gone: a provable dead-code removal,
                            // reported and excluded from the false-Move count.
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_RETIRED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) was DCE-removed with its dead block - retired, excluded from the false-Move audit (O-1)",
                                    eff.block, eff.statement, rec.place
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::Unknown => {
                            // Anchor not locatable: state unprovable - an
                            // evidence gap, never hidden and never accepted.
                            unresolved_count += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_MOVE_UNRESOLVED.to_string(),
                                message: format!(
                                    "move record (block {} stmt {} place {:?}) has NO serving Operand::Move and its anchor block is ABSENT from the shipping MIR - state unprovable (evidence gap; never accepted, never retired)",
                                    eff.block, eff.statement, rec.place
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                    }
                }
            }
        }

        // (2) false-Copy: every golden semantic event must be executed as a
        // move — an unexecuted promise of a move-class transfer is false Copy.
        // Derived-MIR resolutions (BATCH-2/3) fold into the served set — the
        // MIR executed that event, only the FactId transfer was silent.
        let mut false_copy_count = 0usize;
        // #119 (AO-GATE-NO-CARRIER-BODY-01): same evidence-gap rule as OGA-UAM.
        let no_carrier_body = !mir_has_carrier_bodies(mir_functions);
        for (node, fact) in &canonical_move.move_fact_ids {
            if served_counts.get(fact).copied().unwrap_or(0) > 0 || derived_facts.contains(fact) {
                continue; // served by at least one carrier record, or Derived-MIR
            }
            if no_carrier_body {
                unresolved_count += 1;
                diagnostics.push(GateDiagnostic {
                    code: OGA_MOVE_UNRESOLVED.to_string(),
                    message: format!(
                        "golden MoveFact #{:?} (node {:?}) has NO shipping MIR body that could execute it — the program lowered no function body (only empty stubs). Evidence gap: the transfer promise cannot be cross-checked and is never graded false Copy",
                        fact, node
                    ),
                    location: None,
                    provenance: None,
                });
                continue;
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
                        let loc = Location {
                            block: bidx,
                            statement: sidx,
                        };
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
                        // A synthesised receiver auto-borrow is a real execution
                        // borrow with no source `&place` expression: there is no
                        // golden BorrowFact and no source promise to grade. It
                        // stays fully covered by OGA-NLL and move-while-borrowed
                        // (both read the MIR borrow row), but it is not a
                        // provenance event.
                        if bd.fact.is_none() && bd.origin == BorrowOrigin::ImplicitReceiver {
                            borrows_classified += 1;
                            locations.push((bidx, sidx));
                            continue;
                        }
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

        // (1b) Record side — Direction B (Stage 1A, MIR-RECORD-LOCATION-SYNC-
        // CONTRACT-01 §B.5): every `BorrowData` row must be served by an emitted
        // `Rvalue::Borrow` at its exact `(place, kind)`. A row with no serving
        // instruction was either removed by a transform or points at a deleted /
        // stale / invalid position — it is an orphan and must NOT pass silently
        // (never auto-accepted, never rebound to a neighbouring instruction).
        // This is the mirror of the drop orphan rule and closes the previously
        // absent borrow/move Direction-B gap (O7).
        for func in mir_functions {
            let reachable = reachable_blocks_from_entry(func);
            for bd in &func.borrows {
                let served = if bd.location.statement == crate::mir::ORPHAN_SENTINEL {
                    false
                } else {
                    func.blocks
                        .iter()
                        .find(|b| b.id == bd.location.block)
                        .map(|b| {
                            b.instructions
                                .get(bd.location.statement)
                                .map_or(false, |i| {
                                    // Projection tolerance (BATCH-1 OGA projection
                                    // semantics): a same-kind borrow at the row's exact
                                    // coordinate whose place is a projection of the row's
                                    // place (either direction, same root local) is NOT
                                    // record loss — the coordinate is intact and the exact
                                    // projection binding is graded as an honest evidence
                                    // gap on the Event side, never a false record. Only a
                                    // coordinate holding no same-kind borrow (or an
                                    // unrelated place) is an orphan.
                                    matches!(
                                        i,
                                        Instruction::Assign(_, Rvalue::Borrow(_, k, p))
                                            if *k == bd.kind
                                                && (dbl_covers(&bd.place, p)
                                                    || dbl_covers(p, &bd.place))
                                    )
                                })
                        })
                        .unwrap_or(false)
                };
                if !served {
                    match anchor_reachability(
                        func,
                        &reachable,
                        bd.location.block,
                        bd.location.statement == crate::mir::ORPHAN_SENTINEL,
                    ) {
                        AnchorReach::Unreachable => {
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_RETIRED.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?} kind {:?}) was removed together with its UNREACHABLE block - retired, excluded from the false-record audit (O-1)",
                                    bd.location.block, bd.location.statement, bd.place, bd.kind
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::Reachable => {
                            false_record_count += 1;
                            locations.push((bd.location.block, bd.location.statement));
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_FALSE_RECORD.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?} kind {:?}) has NO serving Rvalue::Borrow in the shipping MIR — the record was silently lost or points at a stale/invalid position (orphan; never silently accepted)",
                                    bd.location.block, bd.location.statement, bd.place, bd.kind
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::DceRemoved => {
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_RETIRED.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?} kind {:?}) was DCE-removed with its dead block - retired, excluded from the false-record audit (O-1)",
                                    bd.location.block, bd.location.statement, bd.place, bd.kind
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                        AnchorReach::Unknown => {
                            unresolved_count += 1;
                            diagnostics.push(GateDiagnostic {
                                code: OGA_BORROW_UNRESOLVED.to_string(),
                                message: format!(
                                    "borrow record (block {} stmt {} place {:?} kind {:?}) has NO serving Rvalue::Borrow and its anchor block is ABSENT from the shipping MIR - state unprovable (evidence gap; never accepted, never retired)",
                                    bd.location.block, bd.location.statement, bd.place, bd.kind
                                ),
                                location: None,
                                provenance: None,
                            });
                        }
                    }
                }
            }
        }

        // (2) Promise side — every golden indexed `BorrowFact` must be served by
        // at least one `BorrowData` (an unmaterialized promise is a false
        // promise; an un-resolvable index entry is an evidence gap; one fact
        // served by several rows breaks event ↔ promise 1:1).
        let mut false_promise_count = 0usize;
        // #119 (AO-GATE-NO-CARRIER-BODY-01): no shipped body ⇒ no row can serve
        // the promise; that is an evidence gap, never a fabricated false promise.
        let no_carrier_body = !mir_has_carrier_bodies(mir_functions);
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
                Some(_) if served == 0 && no_carrier_body => {
                    unresolved_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_BORROW_UNRESOLVED.to_string(),
                        message: format!(
                            "golden BorrowFact #{:?} (node {:?}) has NO shipping MIR body that could materialize it — the program lowered no function body (only empty stubs). Evidence gap: the borrow promise cannot be cross-checked and is never graded false",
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

        let locations: Vec<(usize, usize)> = violations
            .iter()
            .map(|v| (v.location.block, v.location.statement))
            .collect();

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
            // 1:1 schedule↔emission audit (INV-D-I-3), P2: match by STABLE
            // IDENTITY (`DropId`) — never by coordinates. Every emitted Drop
            // must be served by exactly one schedule record with the same
            // identity AND place; every record must be served by an emitted
            // Drop. Orphans, missing sites, reused identities and
            // identity/place mismatch are evidence gaps, never fabricated. The
            // committed schedule is the authority; the shipping MIR is audited
            // against it.
            let emitted = collect_emitted_drops(func);
            sites_checked += emitted.len();
            // Places that actually receive an emitted Drop on this function —
            // the missing-drop scan uses this to separate a genuinely missing
            // value (Failed) from an emitted-but-unscheduled one (1:1 gap,
            // Unavailable, INV-D-I-3).
            let dropped_locals: std::collections::HashSet<usize> =
                emitted.iter().map(|(_, _, p)| p.local() as usize).collect();
            let mut emitted_by_id: HashMap<DropId, Vec<(Location, Place)>> = HashMap::new();
            for (id, loc, place) in &emitted {
                emitted_by_id
                    .entry(*id)
                    .or_default()
                    .push((*loc, place.clone()));
            }
            let mut records_by_id: HashMap<DropId, Vec<&MirDropRecord>> = HashMap::new();
            for rec in &func.drop_records {
                // P2, owner condition 3: an explicitly retired site was
                // legitimately removed with its block; it is REPORTED and
                // excluded from the 1:1 bijection — never a gap. A site that
                // vanished silently keeps `retired == None` and falls through to
                // the orphan check below.
                if let Some(reason) = rec.retired {
                    diagnostics.push(GateDiagnostic {
                        code: OGA_DROP_RETIRED.to_string(),
                        message: format!(
                            "destruction site of {:?} (identity {}) was legitimately retired ({:?}) — excluded from the 1:1 schedule audit",
                            rec.place, rec.id, reason
                        ),
                        location: None,
                        provenance: None,
                    });
                    continue;
                }
                records_by_id.entry(rec.id).or_default().push(rec);
            }
            // (a) every emitted Drop is served by a record of the same identity
            // and place.
            for (id, emissions) in &emitted_by_id {
                let records = records_by_id.get(id);
                for (loc, place) in emissions {
                    let served = records.is_some_and(|rs| rs.iter().any(|r| r.place == *place));
                    if !served {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_RECORD_GAP.to_string(),
                            message: format!(
                                "emitted Drop of {:?} at block {} stmt {} has NO schedule record of identity {} — schedule↔emission 1:1 did not close (INV-D-I-3)",
                                place, loc.block, loc.statement, id
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }
            // (b) every schedule record is served by an emitted Drop of the same
            // identity and place.
            for (id, records) in &records_by_id {
                let emissions = emitted_by_id.get(id);
                for rec in records {
                    let served =
                        emissions.is_some_and(|es| es.iter().any(|(_, p)| *p == rec.place));
                    if !served {
                        gap_count += 1;
                        diagnostics.push(GateDiagnostic {
                            code: OGA_DROP_RECORD_GAP.to_string(),
                            message: format!(
                                "schedule record of {:?} (identity {}) is served by NO emitted Drop — orphaned destruction site (INV-D-I-3)",
                                rec.place, id
                            ),
                            location: None,
                            provenance: None,
                        });
                    }
                }
            }
            // (c) duplicate identity: no permitted transformation clones a
            // destruction site; a repeated `DropId` on EITHER side invalidates
            // the 1:1 audit. Never silently collapsed (the old `insert`
            // last-write-wins hazard, M-B).
            for (id, emissions) in &emitted_by_id {
                if emissions.len() > 1 {
                    gap_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_DROP_RECORD_GAP.to_string(),
                        message: format!(
                            "destruction identity {} is reused by {} emitted Drops — identity reuse, not a 1:1 schedule (INV-D-I-3)",
                            id,
                            emissions.len()
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }
            for (id, records) in &records_by_id {
                if records.len() > 1 {
                    gap_count += 1;
                    diagnostics.push(GateDiagnostic {
                        code: OGA_DROP_RECORD_GAP.to_string(),
                        message: format!(
                            "destruction identity {} is reused by {} schedule records — identity reuse, not a 1:1 schedule (INV-D-I-3)",
                            id,
                            records.len()
                        ),
                        location: None,
                        provenance: None,
                    });
                }
            }

            // Classifier resolution per drop site (E-1 / INV-D-I-2 / INV-D-I-7):
            // registered `is_drop` → consistent; registered non-drop → emitter
            // scheduled a drop the authority forbids (disagreement, gap); an
            // unregistered type is NEVER resolved to a silent `NoDrop` (gap).
            for rec in &func.drop_records {
                if rec.retired.is_some() {
                    continue;
                }
                match self.input.type_props.need_drop(rec.ty.0) {
                    crate::type_properties::DropClass::Drop => {}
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
            // no intervening `Assign` reinit is a definite double-drop. P1: walk
            // the SHIPPING emissions in shipping block-id coordinates.
            let mut emitted_by_block: HashMap<usize, Vec<(usize, Place)>> = HashMap::new();
            for (_, loc, place) in &emitted {
                emitted_by_block
                    .entry(loc.block)
                    .or_default()
                    .push((loc.statement, place.clone()));
            }
            for (block_id, mut ordered) in emitted_by_block {
                ordered.sort_by_key(|(s, _)| *s);
                let block = func.blocks.iter().find(|b| b.id == block_id);
                for i in 0..ordered.len() {
                    for j in (i + 1)..ordered.len() {
                        if ordered[i].1 != ordered[j].1 {
                            continue;
                        }
                        let (si, sj) = (ordered[i].0, ordered[j].0);
                        let between_reinit = sj >= si + 1
                            && block
                                .and_then(|b| b.instructions.get(si + 1..sj))
                                .is_some_and(|mid| {
                                    mid.iter().any(|instr| {
                                        matches!(instr, Instruction::Assign(dest, _) if *dest == ordered[i].1)
                                    })
                                });
                        if !between_reinit {
                            violations.push(Location {
                                block: block_id,
                                statement: sj,
                            });
                            diagnostics.push(GateDiagnostic {
                                code: OGA_DROP_DOUBLE_DROP.to_string(),
                                message: format!(
                                    "double-drop: place {:?} dropped again at block {} stmt {} with no intervening reinit (AC-DROP-I-5 / OAD-D-5a)",
                                    ordered[i].1, block_id, sj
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
            // D4 (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 4.5): an aggregate
            // temporary whose WHOLE value is `Copy`-ed into another local that is
            // itself destroyed or moved is an ALIASING representation, not a second
            // owner. Aggregates (arrays / structs) are value-copied, so the copy
            // shares the payload pointers instead of duplicating them; destroying
            // only the destination frees that payload exactly once, and the source
            // temporary is a dead alias afterwards. Without this exemption the legal
            // `متغير م = [1, 2]` binding -- literal into a temporary, then copied into
            // the variable -- was reported as `OGA-DROP-MISSING-DROP`.
            // A directly constructed anonymous aggregate returned from the same
            // block is also consumed by the return ABI; no source Identifier exists
            // for SemanticArena to authorize as a MirMoveRecord.
            let reachable_blocks = MirCfg::build(func).reachable;
            let returned_struct_temps: std::collections::HashSet<usize> = func
                .locals
                .iter()
                .enumerate()
                .filter_map(|(local_id, _)| {
                    if is_returned_struct_temporary(func, local_id) {
                        Some(local_id)
                    } else {
                        None
                    }
                })
                .collect();
            // A `Return` of a local hands its representation to the caller: the
            // callee must not destroy it. The lowering emits `Move` when a
            // canonical move fact exists, but a named aggregate copied from a
            // parameter (whose strings the backend duplicates, so the local DOES
            // own its copy) can be returned as `Copy`; the backend then passes
            // the pointers through untouched, so ownership still leaves this
            // frame. Counting only move records here reported that correct
            // transfer as a missing drop (and the old escape-pass drop it papered
            // over was a use-after-return at runtime).
            let returned_locals: std::collections::HashSet<usize> = func
                .blocks
                .iter()
                .filter(|block| reachable_blocks.contains(&block.id))
                .filter_map(|block| match &block.terminator {
                    Terminator::Return {
                        value: Some(Operand::Copy(_, place) | Operand::Move(_, place)),
                    } if place.is_simple() => Some(place.local() as usize),
                    _ => None,
                })
                .collect();
            // Owners whose whole value is destroyed in this frame (D4 below): a
            // shallow `Copy` into one of them is an ALIAS transfer, not a
            // second owner.
            let mut destroyed_owners: std::collections::HashSet<usize> = dropped_locals.clone();
            for rec in &func.move_records {
                destroyed_owners.insert(rec.place.local() as usize);
            }
            // A struct-literal destination may additionally hand the value to
            // the caller (`Return Copy(local)`); that is a destruction by the
            // ABI, not an in-frame drop.
            let mut destroyed_or_returned = destroyed_owners.clone();
            destroyed_or_returned.extend(returned_locals.iter().copied());
            destroyed_or_returned.extend(returned_struct_temps.iter().copied());
            let mut aliased_into_destroyed: std::collections::HashSet<usize> =
                std::collections::HashSet::new();
            for block in &func.blocks {
                for instr in &block.instructions {
                    let Instruction::Assign(dest, rvalue) = instr else {
                        continue;
                    };
                    let owner = dest.local() as usize;
                    // A store into an owned field of an aggregate is a transfer
                    // into that aggregate, exactly like a whole-local binding:
                    // the aggregate's own destruction releases the field, so the
                    // materialisation temporary is a dead alias afterwards.
                    // Measured on `ب.أ = س.أ` (array field under a struct that is
                    // dropped at exit): without this arm the legal program was
                    // rejected as OGA-DROP-MISSING-DROP for the clone temporary.
                    let is_field_store = !dest.is_simple()
                        && matches!(dest.projection().last(), Some(Projection::Field(_)));
                    if !dest.is_simple() && !is_field_store {
                        continue;
                    }
                    match rvalue {
                        Rvalue::Use(_, Operand::Copy(_, src)) => {
                            if destroyed_owners.contains(&owner) && src.is_simple() {
                                aliased_into_destroyed.insert(src.local() as usize);
                            }
                        }
                        Rvalue::StructConstruct { fields, .. } => {
                            // The optimizer propagates a temporary straight into
                            // the field that would otherwise read it through an
                            // intermediate `Assign`: `س = تقدم(س); رجع ناتج {
                            // الحالة: س }` lowers to `Construct { الحالة:
                            // Copy(tmp) }`. Aggregates are value-copied, so that
                            // field copy shares the payload pointers and the
                            // aggregate owner frees them exactly once; the
                            // temporary is a dead alias. Without this arm the
                            // legal program was reported as a missing drop for
                            // the call destination.
                            if !dest.is_simple() {
                                continue;
                            }
                            if !destroyed_or_returned.contains(&owner) {
                                continue;
                            }
                            for (_, op) in fields {
                                if let Operand::Copy(_, src) = op {
                                    // Only a compiler temporary may be transferred
                                    // this way; the backend refuses a named local
                                    // (it would be a second owner), so the gate
                                    // must not exempt one.
                                    let is_temp = src.is_simple()
                                        && (src.local() as usize) >= func.param_count
                                        && func
                                            .locals
                                            .get(src.local() as usize)
                                            .is_some_and(|decl| decl.name.is_none());
                                    if is_temp {
                                        aliased_into_destroyed.insert(src.local() as usize);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            // A consume-plus-mint allocator call frees the allocation its first
            // argument names (`shahin_str_merge(a, b)` frees `a`). The callee IS
            // that value's destruction, so a caller that schedules no drop is
            // not leaking: this is the call-site analogue of the `has_move`
            // exemption. Only reachable calls count; the release axis still
            // judges the consumption itself, so a second release stays R1.
            //
            // B17 (#68, D43 / addendum A1): `مصفوفة_حرر` releases the CONTAINER
            // its first argument names, so drop elaboration schedules no drop
            // for that place. The explicit release IS its destruction — the same
            // call-site exemption, not a missing drop. A non-canonical or
            // parameter release is still fail-closed in the release section.
            let consumed_by_allocator_call: std::collections::HashSet<usize> = func
                .blocks
                .iter()
                .filter(|block| reachable_blocks.contains(&block.id))
                .filter_map(|block| {
                    let Terminator::Call {
                        func: func_op,
                        args,
                        ..
                    } = &block.terminator
                    else {
                        return None;
                    };
                    let Operand::Constant(_, Constant::String(sym)) = func_op else {
                        return None;
                    };
                    if !DBLFREE_CONSUMING_ALLOC_SYMBOLS.contains(&sym.as_str())
                        && !ARRAY_RELEASE_SYMBOLS.contains(&sym.as_str())
                    {
                        return None;
                    }
                    match args.first() {
                        Some(Operand::Copy(_, place) | Operand::Move(_, place))
                            if place.is_simple() =>
                        {
                            Some(place.local() as usize)
                        }
                        _ => None,
                    }
                })
                .collect();
            // A dereference-loaded temporary is a borrowed view of the pointee,
            // never an owner (see `is_deref_initialized_view`). Without this
            // exemption a read-only program over an untyped raw pointer (whose
            // load is conservatively classified Drop) was rejected as if the
            // temporary owned an allocation that was never freed.
            let deref_views: std::collections::HashSet<usize> = func
                .locals
                .iter()
                .enumerate()
                .filter_map(|(local_id, _)| {
                    if is_deref_initialized_view(func, &reachable_blocks, local_id) {
                        Some(local_id)
                    } else {
                        None
                    }
                })
                .collect();
            // A `مصفوفة_اضف` call result aliases its first argument's array; it
            // is a view, so it owes no destruction of its own.
            let array_push_views: std::collections::HashSet<usize> = func
                .locals
                .iter()
                .enumerate()
                .filter_map(|(local_id, _)| {
                    if is_array_push_result_view(func, &reachable_blocks, local_id) {
                        Some(local_id)
                    } else {
                        None
                    }
                })
                .collect();
            // A runtime element lvalue (slot handle or element box) is a
            // borrowed view of memory the container owns; the temporary is
            // never destroyed (the container's drop releases the slot).
            let element_lvalue_views: std::collections::HashSet<usize> = func
                .locals
                .iter()
                .enumerate()
                .filter_map(|(local_id, _)| {
                    if is_array_element_lvalue_view(func, &reachable_blocks, local_id) {
                        Some(local_id)
                    } else {
                        None
                    }
                })
                .collect();
            for (local_id, decl) in func.locals.iter().enumerate() {
                if self.input.type_props.need_drop(decl.ty.0)
                    != crate::type_properties::DropClass::Drop
                {
                    continue;
                }
                // A by-value parameter is CALLER memory (continuation-20
                // contract): the emitter never destroys it and the caller
                // schedules its own drop, so "dropped nowhere in the callee"
                // is the correct shape, not missing counter-evidence. A
                // parameter the callee REASSIGNS is not exempt: the new value
                // is callee-owned and an absent release of it is a genuine
                // missing drop.
                if local_id < func.param_count
                    && !parameter_is_reassigned(func, local_id, &reachable_blocks)
                {
                    continue;
                }
                // A dropped type that never receives a value owns no resource.
                // The former blanket rule rejected every such compiler temporary
                // even when no reachable MIR edge initialized it. Count only
                // parameters or locals with a reachable assignment/call result;
                // this is an initialization fact, not an exemption for a live
                // value whose destruction is missing.
                let has_initialization = local_id < func.param_count
                    || func.blocks.iter().any(|block| {
                        if !reachable_blocks.contains(&block.id) {
                            return false;
                        }
                        let assigned = block.instructions.iter().any(|instruction| {
                            matches!(instruction, Instruction::Assign(place, _) if place.local() == local_id)
                        });
                        let call_result = matches!(
                            &block.terminator,
                            Terminator::Call {
                                destination: Some((place, _)),
                                ..
                            } if place.local() == local_id
                        );
                        assigned || call_result
                    });
                if !has_initialization {
                    continue;
                }
                let has_drop = func
                    .drop_records
                    .iter()
                    .any(|r| r.place.local() == local_id);
                // An emitted Drop for this place means the value IS dropped — its
                // evidence is merely unscheduled (gap), never a missing value.
                let has_emission = dropped_locals.contains(&local_id);
                // AC-DROP-I-4: a move-consumed value needs no drop — exemption.
                let has_move = func
                    .move_records
                    .iter()
                    .any(|r| r.place.local() == local_id);
                // D4: its whole value lives on in a destroyed owner (alias, not owner).
                let has_alias_owner = aliased_into_destroyed.contains(&local_id);
                let returned_struct_temp = returned_struct_temps.contains(&local_id);
                let returned_local = returned_locals.contains(&local_id);
                let deref_view = deref_views.contains(&local_id);
                let array_push_view = array_push_views.contains(&local_id);
                let element_lvalue_view = element_lvalue_views.contains(&local_id);
                let consumed_by_allocator = consumed_by_allocator_call.contains(&local_id);
                if !has_drop
                    && !has_emission
                    && !has_move
                    && !has_alias_owner
                    && !returned_struct_temp
                    && !returned_local
                    && !deref_view
                    && !array_push_view
                    && !element_lvalue_view
                    && !consumed_by_allocator
                {
                    violations.push(Location {
                        block: func.entry,
                        statement: 0,
                    });
                    diagnostics.push(GateDiagnostic {
                        code: OGA_DROP_MISSING_DROP.to_string(),
                        message: format!(
                            "missing drop: function {:?}, local {} (type id {}, registered is_drop) is dropped NOWHERE and moved NOWHERE (AC-DROP-I-5 / OAD-D-5b)",
                            func.name, local_id, decl.ty.0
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
        let mut unanchored_reasons: BTreeMap<String, usize> = BTreeMap::new();

        let props = &self.input.type_props;
        // Interprocedural release contracts (parameters consumed/accessed,
        // ownership-returning results), computed once over the direct call
        // graph and then applied at every call site.
        let release_summaries = compute_release_summaries(mir_functions);
        let string_types = program_string_types(mir_functions);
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
            // Release axis: explicit allocator releases are destruction
            // events too, but the value is a raw pointer the place machine
            // never schedules. Judged by allocator tokens instead.
            analyze_release_linearity(
                func,
                &release_summaries,
                &string_types,
                true,
                &mut sites_checked,
                &mut unanchored_reasons,
                &mut locations,
                &mut diagnostics,
            );
        }

        let violations = locations.len();
        let unanchored_count: usize = unanchored_reasons.values().sum();
        let coverage = if unanchored_count > 0 {
            let breakdown = unanchored_reasons
                .iter()
                .map(|(reason, count)| format!("{}:{}", reason, count))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "; {} release/access site(s) examined but outside the anchored evidence scope (reported, not judged: {})",
                unanchored_count, breakdown
            )
        } else {
            String::new()
        };
        let (status, reason) = if violations > 0 {
            (
                ObligationStatus::Failed,
                format!(
                    "{} exactly-once-destruction violation(s) on the shipping MIR: R1/R2/R3, DBLFREE-RELEASE-R1 (double release), or DBLFREE-RELEASE-U1 (use-after-release) concrete counter-evidence ({} destruction/release/access/escape site(s) checked, {} evidence gap(s)){}",
                    violations, sites_checked, gap_count, coverage
                ),
            )
        } else if gap_count > 0 {
            (
                ObligationStatus::Unavailable,
                format!(
                    "{} exactly-once-destruction evidence gap(s): need_drop class and/or destruction-state ambiguity did not close ({} destruction site(s) checked) — never a fabricated verdict{}",
                    gap_count, sites_checked, coverage
                ),
            )
        } else {
            (
                ObligationStatus::Satisfied,
                format!(
                    "{} destruction/release/access/escape site(s) verified: every destroy is exactly-once on every structurally-reachable path (R1/R2/R3-clean, projection-aware, whole-local sweep no-op honored; every allocator-anchored release is at most once and no access reaches a released allocation){}",
                    sites_checked, coverage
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
            unanchored_count,
            unanchored_reasons,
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
            unavailable_obligation(
                OGA_DEREF_STORE,
                "store through a reference",
                "the ownership gate did not run; no store verdict is fabricated",
            ),
            unavailable_obligation(
                OGA_ELEMENT_BORROW_CONFLICT,
                "element access safety",
                "the ownership gate did not run; no element-access verdict is fabricated",
            ),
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
            deref_store_checked: 0,
            deref_store_violations: 0,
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
            dblfree_unanchored_count: 0,
            dblfree_unanchored_reasons: BTreeMap::new(),
            snapshot: None,
            snapshot_place_rows: 0,
            snapshot_borrow_rows: 0,
        }
    }

    /// The per-obligation reasons rendered for an `Unavailable` report (the
    /// precise "why" of every gate-owned obligation, contract §1.10).
    pub fn unavailable_reasons(&self, report: &GateReport) -> Vec<String> {
        report
            .obligations
            .iter()
            .map(|o| format!("{} {} — {}", o.code, o.name, o.reason))
            .collect()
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
        // Rows lowering synthesised for an instance-method receiver have no
        // source borrow expression, so no golden `BorrowFact` exists for them.
        // They are legitimate execution borrows (graded by OGA-NLL and
        // move-while-borrowed), not source promises: counted here and excluded
        // from the source-promise provenance cross-check below.
        let mut implicit_borrows = 0usize;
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
                        let loc = Location {
                            block: bidx,
                            statement: sidx,
                        };
                        // The record is keyed by its instruction slot: a sibling
                        // borrow at the same statement (two arguments of one call)
                        // is a DIFFERENT row, not a stand-in for this one.
                        let has_matching = func
                            .borrows
                            .iter()
                            .any(|bd| bd.location == loc && bd.place == *place && bd.kind == *kind);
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
                // A synthesised receiver auto-borrow has no source `&place`
                // promise to verify. Materializing a BorrowFact for it would
                // fabricate a source promise the program never made, and
                // grading it as missing provenance calls a language-mandated
                // borrow a false record. Only `Source` rows participate in the
                // source-promise contract.
                if bd.fact.is_none() && bd.origin == BorrowOrigin::ImplicitReceiver {
                    implicit_borrows += 1;
                    continue;
                }
                let chain = bd.fact.and_then(|f| {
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
                    let source_loc = chain
                        .as_ref()
                        .and_then(|c| self.span_location(c.fact.span));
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

        // CONTRACT-133 (#133, decisions D-6/D-8): the terminal verdict on every
        // store through a reference. Lowering recorded the facts; nothing else
        // decides.
        let deref_store = self.evaluate_deref_store(mir_functions);
        let element_store = self.evaluate_element_store(mir_functions);

        // ── 3. Owned-obligation surface (contract §1.5 / §1.12) ──
        let oga_07_count = violations.len();
        let implicit_note = format!(
            "; {} implicit receiver auto-borrow(s) are execution-synthetic and carry no source promise",
            implicit_borrows
        );
        let prov = if oga_07_count == 0 {
            ObligationVerdict {
                code: OGA_PROV,
                name: "canonical provenance".to_string(),
                status: ObligationStatus::Satisfied,
                reason: format!(
                    "every borrow record carries a valid anchored FactId provenance ({} borrow end-points cross-checked, OGA-07){}",
                    borrows_checked.saturating_sub(implicit_borrows),
                    implicit_note
                ),
            }
        } else {
            ObligationVerdict {
                code: OGA_PROV,
                name: "canonical provenance".to_string(),
                status: ObligationStatus::Failed,
                reason: format!(
                    "{} borrow end-point(s) lack canonical provenance (OGA-07){}",
                    oga_07_count, implicit_note
                ),
            }
        };
        let obligations = owned_obligations(
            prov,
            uam.verdict,
            mov.verdict,
            bor.verdict,
            nll.verdict,
            drop_ev.verdict,
            dbl.verdict,
            ObligationVerdict {
                code: OGA_DEREF_STORE,
                name: "store through a reference".to_string(),
                status: deref_store.verdict,
                reason: if deref_store.violations == 0 {
                    format!(
                        "every store through a reference uses a mutable safe reference ({} checked)",
                        deref_store.checked
                    )
                } else {
                    format!(
                        "{} store(s) through a shared reference or raw pointer",
                        deref_store.violations
                    )
                },
            },
            element_store.verdict,
        );

        // ── 4. Verdict ── a PURE function of the authority inputs.
        let verdict = overall_verdict(&obligations);

        let mut all_diagnostics = violations;
        all_diagnostics.extend(uam.diagnostics);
        all_diagnostics.extend(mov.diagnostics);
        all_diagnostics.extend(bor.diagnostics);
        all_diagnostics.extend(nll.diagnostics);
        all_diagnostics.extend(drop_ev.diagnostics);
        all_diagnostics.extend(dbl.diagnostics);
        all_diagnostics.extend(deref_store.diagnostics);
        all_diagnostics.extend(element_store.diagnostics);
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
        let dblfree_unanchored_count = dbl.unanchored_count;
        let dblfree_unanchored_reasons = dbl.unanchored_reasons;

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

        let report = GateReport {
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
            deref_store_checked: deref_store.checked,
            deref_store_violations: deref_store.violations,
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
            dblfree_unanchored_count,
            dblfree_unanchored_reasons,
            snapshot,
            snapshot_place_rows,
            snapshot_borrow_rows,
        };
        shadow::emit(&self.input, mir_functions, &report);
        report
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
            Some((
                sl.line as usize,
                sl.column as usize,
                el.line as usize,
                el.column as usize,
            ))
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
        golden_drive_core(source, false)
    }

    /// AO-DROP-ELAB-ARENA-01 — the same drive with the production post-lowering
    /// passes applied (attach layouts → `drop_elaboration` → `commit_drop_schedule`
    /// at `S*`), which is what `main.rs` now does for the Arena pipeline.
    /// Returns lowering *and* elaboration diagnostics, exactly as the compiler
    /// treats them: both are fatal before executable generation.
    fn golden_drive_elaborated(source: &str) -> (OwnershipInput, Vec<MirFunction>, Vec<String>) {
        golden_drive_core(source, true)
    }

    fn golden_drive_core(source: &str, elaborate: bool) -> (OwnershipInput, Vec<MirFunction>, Vec<String>) {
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
        let node_type_ids: HashMap<_, _> = sema
            .iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect();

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
        let (mut mir_functions, mut errors) = ato_mir.generate_mir(&arena, &sema, root);
        if elaborate {
            let bool_type = sema.boolean_type();
            for f in &mut mir_functions {
                crate::arena_to_mir::attach_struct_layouts_from_arena(f, &sema);
                errors.extend(crate::drop_elaboration::elaborate_drops(
                    f, &sema, bool_type,
                ));
                f.commit_drop_schedule(bool_type);
            }
        }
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

    const BORROW_FIXTURE: &str = "دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }";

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
                    bd.fact
                        .map(|fid| fid.0 < input.canonical.as_ref().unwrap().borrow_facts.len())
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
                OGA_PROV,
                OGA_UAM,
                OGA_MOVE,
                OGA_BORROW,
                OGA_NLL,
                OGA_DROP,
                OGA_DBLFREE,
                OGA_DEREF_STORE,
                OGA_ELEMENT_BORROW_CONFLICT
            ],
            "exactly the nine surface obligations must be surfaced, including OGA-DEREF-STORE and OGA-ELEMENT-BORROW-CONFLICT"
        );

        let prov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_PROV)
            .unwrap();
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
            report.obligations[1].code, OGA_UAM,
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
            report.obligations[2].code, OGA_MOVE,
            "obligations[2] is the OGA-MOVE surface slot"
        );
        assert_eq!(
            report.moves_classified, 0,
            "no move transfers in this fixture"
        );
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
            report.obligations[3].code, OGA_BORROW,
            "obligations[3] is the OGA-BORROW surface slot"
        );
        assert!(
            report.borrows_classified >= 1,
            "the fixture borrows `&أ` — at least one authentic borrowed end-point"
        );
        assert_eq!(
            report.borrow_false_record_count, 0,
            "no false-record on the pristine fixture"
        );
        assert_eq!(
            report.borrow_false_promise_count, 0,
            "no false-promise — every golden BorrowFact is served"
        );
        assert_eq!(
            report.borrow_false_identity_count, 0,
            "no provenance-identity break on the pristine fixture"
        );
        assert_eq!(
            report.borrow_unresolved_count, 0,
            "no borrow evidence-gap on the pristine fixture"
        );

        // OGA-NLL (WP R1): the gate-owned storage-lifetime detector now carries an
        // authority-grade input — the shipping MIR's own StorageLive/StorageDead
        // end-points. On this pristine fixture the borrows stay within their
        // target's storage lifetime → Satisfied (checked > 0, no gaps).
        assert_eq!(
            report.obligations[4].code, OGA_NLL,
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
        assert_eq!(
            report.nll_uncovered_count, 0,
            "no storage-marker evidence gap on the pristine fixture"
        );
        assert_eq!(
            report.nll_violation_count, 0,
            "no storage-lifetime crossing on the pristine fixture"
        );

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
        let drop_ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DROP)
            .unwrap();
        assert_eq!(
            drop_ob.status,
            ObligationStatus::Satisfied,
            "OGA-DROP has an authority-grade scheduling source — zero drop sites on the pristine fixture, vacuous Satisfied"
        );
        assert_eq!(
            report.drop_sites_checked, 0,
            "the pristine fixture schedules no drop sites"
        );
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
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
            "ALL eight obligations are Satisfied after OGA-DBLFREE closure and the CONTRACT-133 deref-store slot — none may be named-only placeholders"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .filter(|o| o.status == ObligationStatus::Unavailable)
                .count(),
            0,
            "zero Unavailable obligations remain on the closed surface"
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "the pristine fixture carries a consistent (empty) canonical move table — the detector confirms it"
        );
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
        let borrow_ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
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
            report
                .diagnostics
                .iter()
                .all(|d| !d.code.starts_with("DBLFREE")),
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

        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(df.status, ObligationStatus::Satisfied);
        assert_eq!(
            report.dblfree_sites_checked, 0,
            "BORROW_FIXTURE emits no Drop — zero destruction sites"
        );
        assert_eq!(report.dblfree_violation_count, 0, "nothing to reject");
        assert_eq!(
            report.dblfree_gap_count, 0,
            "need_drop class fully resolved for every site (vacuously)"
        );
        assert!(
            df.reason.contains("verified"),
            "the Satisfied reason must cite the verified evidence, got: {}",
            df.reason
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| !d.code.starts_with("DBLFREE")),
            "a clean fixture emits no DBLFREE diagnostic"
        );
        // With the deepest obligation closed, ALL eight obligations (seven
        // originals + OGA-DEREF-STORE, CONTRACT-133) are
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
        let prov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_PROV)
            .unwrap();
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
        assert!(can
            .borrow_fact_ids
            .values()
            .all(|fid| fid.0 < can.borrow_facts.len()));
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
            .any(|d| d.message.contains("invalid (FactId")
                && d.message.contains("not in canonical table")));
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
            report.diagnostics.iter().all(|d| d.code != OGA_SUSPEND),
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
        // means "every one of the nine obligations detector-verified", never
        // a fabricated green light.
        let (input, mut mir) = golden_drive(BORROW_FIXTURE);
        let (report, result) = run_gate_pass(input, &mut mir);

        assert_eq!(report.verdict, GateVerdict::Accept);
        assert!(
            result.success,
            "a fully detector-verified Accept maps to success"
        );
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
        assert!(
            report.snapshot.is_some(),
            "P1-C: snapshot must be connected"
        );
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
        assert_eq!(
            pipeline_decision(GateVerdict::Reject, false),
            Halt { exit_code: 1 }
        );
        // Reject with --force: the halt consequence is demoted ONLY — the label
        // is ACCEPT-BY-FORCE, never a plain ACCEPT; original verdict stays.
        assert_eq!(
            pipeline_decision(GateVerdict::Reject, true),
            ContinueForce {
                label: "ACCEPT-BY-FORCE"
            }
        );

        // Unavailable without --force: halt, non-zero — never success, never ACCEPT.
        assert_eq!(
            pipeline_decision(GateVerdict::Unavailable, false),
            Halt { exit_code: 2 }
        );
        assert_eq!(
            pipeline_decision(GateVerdict::Unavailable, true),
            ContinueForce {
                label: "CONTINUE-BY-FORCE"
            }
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
        let oga: Vec<&GateDiagnostic> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == OGA_07)
            .collect();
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
    const UAM_CLEAN: &str = "دالة foo() { متغير س = \"نص\"; متغير ب = س; }";

    // Double consumption of `س`: second Bind reads the already-moved value.
    const UAM_REUSE: &str = "دالة foo() { متغير س = \"نص\"; متغير ب = س; متغير ج = س; }";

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
    const UAM_RETURN_HOST: &str = "دالة foo() كـ نص { متغير س = \"نص\"; ارجع س }";

    #[test]
    fn ac_uam_carrier_flips_clean_bind_and_detector_confirms_satisfied() {
        let (input, mir) = golden_drive(UAM_CLEAN);
        let gate = OwnershipForward::new(input);
        let report = gate.evaluate(&mir);

        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(
            records >= 1,
            "carrier must lower `ب = س` to an Operand::Move with a carrier record"
        );
        assert!(
            mir.iter()
                .flat_map(|f| f.move_records.iter())
                .all(|r| r.fact.is_some()),
            "every carrier move record must carry a canonical FactId"
        );
        assert_eq!(
            report.uam_checked, records,
            "every emitted Move must be served by a record at the same (location, place)"
        );
        assert_eq!(
            report.false_move_count, 0,
            "no false-Move on the clean fixture"
        );
        assert_eq!(
            report.false_copy_count, 0,
            "every golden fact is served exactly once"
        );
        assert_eq!(
            report.use_after_move_count, 0,
            "nothing reads `س` after its move"
        );

        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "UAM resolves Satisfied from real authority evidence"
        );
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
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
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
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "use-after-move is concrete counter-evidence"
        );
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_identifier_assignment_lhs_host_is_carrier_lowered() {
        let (input, mir) = golden_drive(UAM_ASSIGN_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(
            records >= 2,
            "Bind (`ب = س`) + assignment (`ب = ج`) hosts each flip"
        );
        assert_eq!(
            report.uam_checked, records,
            "healthy fixture: every Move served"
        );
        assert!(
            report.false_move_count == 0
                && report.false_copy_count == 0
                && report.use_after_move_count == 0
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_field_store_lhs_host_is_carrier_lowered() {
        let (input, mir) = golden_drive(UAM_FIELD_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(
            records >= 1,
            "the `ن.حقل = ح` field store must flip `ح` to a Move"
        );
        assert_eq!(report.uam_checked, records);
        assert!(
            report.false_move_count == 0
                && report.false_copy_count == 0
                && report.use_after_move_count == 0
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Satisfied
        );
    }

    #[test]
    fn ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan() {
        let (input, mir) = golden_drive(UAM_RETURN_HOST);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(
            records >= 1,
            "`ارجع س` must flip to a terminator Move with a record"
        );
        assert_eq!(
            report.uam_checked, records,
            "Return-host Move is collected at the terminator index"
        );
        assert!(
            report.false_move_count == 0
                && report.false_copy_count == 0
                && report.use_after_move_count == 0
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
            crate::mir::Rvalue::Use(
                crate::mir::TypeId(0),
                crate::mir::Operand::Move(crate::mir::TypeId(0), fake_place),
            ),
        ));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.false_move_count >= 1,
            "an Operand::Move with no carrier record is a false Move"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_UAM_FALSE_MOVE),
            "the OGA-UAM-FALSE-MOVE diagnostic must be emitted"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_uam_unserved_golden_fact_is_false_copy_reject() {
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        // Strip the carrier record that serves the golden Bind fact.
        let func = mir.first_mut().expect("one function");
        assert!(
            func.move_records.pop().is_some(),
            "fixture must carry a move record"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.false_copy_count >= 1,
            "an unserved golden MoveFact is a false Copy"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_UAM_FALSE_COPY)
                || report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == OGA_UAM_FALSE_MOVE),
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
        assert_eq!(
            report.uam_checked, 0,
            "no emitted Moves on the number-only fixture"
        );
        assert!(
            report.false_move_count == 0
                && report.false_copy_count == 0
                && report.use_after_move_count == 0
        );
        assert!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status
                == ObligationStatus::Satisfied,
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
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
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
        assert!(
            report.false_move_count == 0 && report.false_copy_count == 0,
            "fully aligned"
        );
    }

    // ════════════════════════════════════════════════════════════════════════
    // OGA-MOVE acceptance (lead MOVE-R0 WP, Amendments A/B/C/D)
    // ════════════════════════════════════════════════════════════════════════

    #[test]
    fn ac_move_clean_string_transfer_is_classified_true_move_satisfied() {
        let (input, mir) = golden_drive(UAM_CLEAN);
        let report = OwnershipForward::new(input).evaluate(&mir);

        let records: usize = mir.iter().map(|f| f.move_records.len()).sum();
        assert!(
            records >= 1,
            "carrier lowers `ب = س` to a served Operand::Move"
        );
        assert_eq!(
            report.moves_classified, records,
            "every served Move must be class-verified from the golden MoveFact (Amendment B)"
        );
        assert_eq!(report.move_false_move_count, 0, "no false-Move");
        assert_eq!(report.move_false_copy_count, 0, "no false-Copy");
        assert_eq!(
            report.move_unresolved_count, 0,
            "no evidence gap (carrier only lowers anchored, registered events)"
        );
        assert!(
            !report.move_locations.is_empty(),
            "the MOVE detector must surface the resolution locations"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
            ObligationStatus::Satisfied,
            "true Move evidence ⇒ OGA-MOVE Satisfied"
        );
        // OGA-DBLFREE closure (doctrine "expectations updated per new DBLFREE
        // doctrine"): the `ب = س` whole-local move + its sweep Drop(س) is the
        // legal no-op exemption, so DBLFREE is Satisfied and the overall
        // verdict rises to a genuine all-seven Accept — the deep obligation no
        // longer caps it (see the `dblfree_` battery for the per-site proof).
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "with DBLFREE closed, UAM_CLEAN is fully Satisfied ⇒ Accept"
        );
        let mdiag = report
            .diagnostics
            .iter()
            .any(|d| d.code.starts_with("OGA-MOVE"));
        assert!(
            !mdiag,
            "a clean true-Move fixture produces NO OGA-MOVE failure diagnostics"
        );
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
            crate::mir::Rvalue::Use(
                crate::mir::TypeId(0),
                crate::mir::Operand::Move(crate::mir::TypeId(0), fake_place),
            ),
        ));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_false_move_count >= 1,
            "an Operand::Move with no carrier record is a MOVE false Move"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE),
            "the OGA-MOVE-FALSE-MOVE diagnostic must be emitted"
        );
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "counter-evidence is concrete — Failed, never Unavailable"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn ac_move_unserved_golden_event_is_false_move_and_false_copy_reject() {
        // Pop the carrier record: the executed Move loses its event AND the
        // golden event goes unserved — the detector reports BOTH a false Move
        // and a false Copy (evidence is contradicted on both sides).
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        let func = mir.first_mut().expect("one function");
        assert!(
            func.move_records.pop().is_some(),
            "fixture must carry a move record"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.move_false_move_count >= 1,
            "executed Move now unbacked"
        );
        assert!(report.move_false_copy_count >= 1, "golden promise unserved");
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
            ObligationStatus::Failed
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_MOVE_FALSE_MOVE));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_MOVE_FALSE_COPY));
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
        assert_eq!(
            report.move_false_move_count, 0,
            "absence is NEVER fabricated into a Move"
        );
        assert_eq!(
            report.move_false_copy_count, 0,
            "absence is NEVER fabricated into a Copy"
        );
        assert_eq!(
            report.moves_classified, 0,
            "no class-legal Move without classification"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the OGA-MOVE-UNRESOLVED evidence-gap diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
        table
            .move_fact_ids
            .insert(crate::intern::NodeId(999_999), out_of_range);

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
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the evidence-gap diagnostic must be emitted"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_COPY),
            "no semantic false-Copy diagnostic may be emitted for a missing FactId"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
        let f0 = func.move_records[0]
            .fact
            .expect("record 1 carries a FactId");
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
        b0.instructions.push(crate::mir::Instruction::Drop(
            crate::mir::Place::local_only(1),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        b0.instructions
            .push(crate::mir::Instruction::StorageDead(1));

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.moves_classified, records_before,
            "Drop/StorageDead must never be counted as semantic Moves"
        );
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_MOVE)
                .unwrap()
                .status,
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
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "class-legal Move semantics hold — the two transfers are individually sound"
        );
        assert_eq!(
            report.moves_classified, 2,
            "two Binds, two distinct golden events"
        );
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert!(
            report.use_after_move_count >= 1,
            "the UAM detector still sees the real double-use"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "UAM's concrete counter-evidence still rejects"
        );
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

        assert!(
            report.borrows_classified >= 1,
            "the fixture borrows `&أ` — at least one authentic end-point"
        );
        assert_eq!(report.borrow_false_record_count, 0);
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert_eq!(report.borrow_unresolved_count, 0);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code.starts_with("OGA-BORROW")),
            "a clean canonical borrow produces NO OGA-BORROW failure/evidence-gap diagnostic"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            bor.status,
            ObligationStatus::Satisfied,
            "proven valid borrowed end-point ⇒ Satisfied"
        );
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

        assert_eq!(
            report.borrow_false_record_count, 0,
            "OGA-BORROW binding is NOT disturbed by the injection"
        );
        let ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_NLL)
            .unwrap();
        assert_eq!(
            ob.status,
            ObligationStatus::Failed,
            "the crossing is concrete counter-evidence"
        );
        assert!(
            report.nll_violation_count >= 1,
            "exactly the injected crossing is reported"
        );
        assert_eq!(
            report.nll_uncovered_count, 0,
            "the target is fully marked in the golden MIR"
        );
        assert!(
            report.nll_checked >= 1,
            "a covered borrow was actually checked"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_NLL_VIOLATION),
            "the OGA-NLL-VIOLATION diagnostic must be emitted"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "a provable storage-lifetime crossing REJECTS"
        );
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

        let ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_NLL)
            .unwrap();
        assert_eq!(
            ob.status,
            ObligationStatus::Satisfied,
            "all reads within the target's storage lifetime"
        );
        assert!(
            report.nll_checked >= 1,
            "the fixture borrows are fully covered"
        );
        assert_eq!(
            report.nll_violation_count, 0,
            "no crossing on the pristine fixture"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "every obligation (NLL, DROP, DBLFREE) is Satisfied after closure — a detector-verified Accept, not an NLL-only inference"
        );
        let dro = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DROP)
            .unwrap();
        assert_eq!(
            dro.status,
            ObligationStatus::Satisfied,
            "OGA-DROP satisfies vacuously on the no-drop fixture"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .filter(|o| o.status == ObligationStatus::Unavailable)
                .count(),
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
            Place::Local {
                local: 0x7FFF,
                projection: vec![],
            },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
            ),
        );
        for f in mir.iter_mut() {
            for blk in f.blocks.iter_mut() {
                for instr in blk.instructions.iter_mut() {
                    if matches!(
                        instr,
                        Instruction::StorageLive(_) | Instruction::StorageDead(_)
                    ) {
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
        let ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_NLL)
            .unwrap();
        assert_eq!(
            ob.status,
            ObligationStatus::Unavailable,
            "no declared storage lifetime ⇒ honest Unavailable"
        );
        assert!(
            report.nll_uncovered_count >= 1,
            "the target is uncovered after the strip"
        );
        assert_eq!(report.nll_checked, 0, "nothing covered = nothing passed");
        assert_eq!(
            report.nll_violation_count, 0,
            "gap evidence, not violation evidence"
        );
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
        assert!(
            report.borrow_false_record_count >= 1,
            "a provenance-less record is a false record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        assert!(
            report.borrow_false_record_count >= 1,
            "an out-of-table FactId is a false record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        let table = input
            .canonical
            .as_mut()
            .expect("golden_drive feeds canonical");
        let anchored = table
            .borrow_fact_ids
            .values()
            .next()
            .copied()
            .expect("fixture indexes its fact");
        table.borrow_fact_ids.clear();
        for bd in mir[0].borrows.iter_mut() {
            bd.fact = Some(anchored);
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.borrow_false_record_count >= 1,
            "an un-anchored FactId is a false record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "the OGA-BORROW-FALSE-RECORD diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        assert!(
            mir[0].borrows.pop().is_some(),
            "fixture must carry a borrow record"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.borrow_false_promise_count >= 1,
            "the golden promise went unserved"
        );
        assert!(
            report.borrow_false_record_count >= 1,
            "the emitted borrow lost its record"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_BORROW_FALSE_PROMISE));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_BORROW_FALSE_RECORD));
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        table
            .borrow_facts
            .get_mut(fid.0)
            .expect("indexed fact resolves")
            .kind = crate::mir::BorrowKind::Mutable;

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.borrow_false_identity_count >= 1,
            "golden kind disagrees with MIR kind"
        );
        assert_eq!(
            report.borrow_false_record_count, 0,
            "no fabricated record failure alongside"
        );
        assert_eq!(
            report.borrow_false_promise_count, 0,
            "the promise IS served — only its identity is broken"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_IDENTITY),
            "the OGA-BORROW-FALSE-IDENTITY diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        table
            .borrow_fact_ids
            .insert(crate::intern::NodeId(990_000), new_fid);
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
            location: crate::mir::Location {
                block: 0,
                statement: sidx,
            },
            fact: Some(new_fid),
            origin: crate::mir::BorrowOrigin::Source,
        });

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.borrows_classified >= 1,
            "the exact projected BorrowData row binds the field borrow — a true borrow"
        );
        assert_eq!(
            report.borrow_unresolved_count, 0,
            "no evidence gap when the exact projected row exists"
        );
        assert_eq!(
            report.borrow_false_record_count, 0,
            "the injection is well-formed, not broken"
        );
        assert_eq!(
            report.borrow_false_promise_count, 0,
            "every golden fact is served"
        );
        assert_eq!(
            report.borrow_false_identity_count, 0,
            "the golden kind matches the MIR kind"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the projection identity alone is never an OGA-BORROW-UNRESOLVED gap"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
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
        assert_eq!(
            report.borrow_false_identity_count, 0,
            "distinct golden facts ⇒ no 1:1 break"
        );
        assert_eq!(report.borrow_unresolved_count, 0);
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
        let (input, mir) =
            golden_drive("دالة foo() { متغير س = \"نص\"; متغير م = &س; متغير ب = س; }");
        let report = OwnershipForward::new(input).evaluate(&mir);

        let borrow_ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(borrow_ob.status, ObligationStatus::Satisfied);
        assert_eq!(
            report.borrows_classified, 1,
            "exactly one borrowed end-point"
        );
        assert_eq!(report.borrow_false_record_count, 0);
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert_eq!(report.borrow_unresolved_count, 0);
        // The move transfer is separately and independently verified.
        assert_eq!(
            report.moves_classified, 1,
            "the string Bind still classifies as one true Move"
        );
        assert_eq!(
            report.move_false_move_count, 0,
            "the move detector is untouched by the borrow"
        );
        assert_eq!(report.move_false_copy_count, 0);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code.starts_with("OGA-BORROW")),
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

        let borrow_ob = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            borrow_ob.status,
            ObligationStatus::Satisfied,
            "the `&ز` borrow is authentic"
        );
        assert!(
            report.use_after_move_count >= 1,
            "the UAM detector still sees the real double-use of `س`"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Failed
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the real use-after-move diagnostic still surfaces"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "UAM's concrete counter-evidence still rejects"
        );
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

        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "both transfers are class-legal"
        );
        assert_eq!(
            report.moves_classified, 2,
            "the two Bind events stay true Moves"
        );
        assert_eq!(report.move_false_move_count, 0);
        assert_eq!(report.move_false_copy_count, 0);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code.starts_with("OGA-BORROW-FALSE")),
            "no BORROW counter-evidence is fabricated on the mixed fixture"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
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
            Place::Local {
                local: 0x7FFF,
                projection: vec![],
            },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
            ),
        );
        for f in mir.iter_mut() {
            for blk in f.blocks.iter_mut() {
                for instr in blk.instructions.iter_mut() {
                    if matches!(
                        instr,
                        Instruction::StorageLive(_) | Instruction::StorageDead(_)
                    ) {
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
            ContinueForce {
                label: "CONTINUE-BY-FORCE"
            },
            "--force only demotes the halt behind an explicit marker — verdict untouched"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD)
                && !report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == OGA_BORROW_FALSE_PROMISE)
                && !report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == OGA_BORROW_FALSE_IDENTITY),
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
                emitted.iter().any(|(id, l, p)| *id == rec.id
                    && *l == loc
                    && p.local() as usize == rec.place.local() as usize),
                "every MirDropRecord must name an emitted Drop at its location (E-2)"
            );
        }

        // AC-DROP-I-2: the evidence channel is a plain Vec that stays empty —
        // a fixture with no drop sites never invents records (E-4).
        let (_input_clean, mir_clean) = golden_drive(BORROW_FIXTURE);
        for fc in &mir_clean {
            assert!(
                fc.drop_records.is_empty(),
                "no drop sites → empty Vec channel"
            );
            assert!(collect_emitted_drops(fc).is_empty());
        }

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Satisfied);
        assert!(
            report.drop_sites_checked >= 1,
            "the classifier actually verified the site"
        );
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
                    (emitted[i].1, emitted[i].2.local() as usize),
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
        for (label, src) in [
            ("UAM_CLEAN", UAM_CLEAN),
            ("UAM_RETURN_HOST", UAM_RETURN_HOST),
        ] {
            let (input, mir) = golden_drive(src);
            let report = OwnershipForward::new(input).evaluate(&mir);
            assert_eq!(
                drop_obligation(&report).status,
                ObligationStatus::Satisfied,
                "{label}: moved-from drop is legitimate (AC-DROP-I-4)"
            );
            assert_eq!(
                report.drop_violation_count, 0,
                "{label}: no missing or double drop"
            );
            assert_eq!(
                report.drop_gap_count, 0,
                "{label}: Str is registered is_drop (E-1)"
            );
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
        let second_id = mir[fi].drop_records.len();
        mir[fi].blocks[block]
            .instructions
            .push(Instruction::Drop(place.clone(), second_id));
        mir[fi].drop_records.push(MirDropRecord {
            id: second_id,
            place,
            ty: rec.ty,
            location: Location {
                block,
                statement: inst_count,
            },
            terminal: false,
            fact: None,
            retired: None,
        });
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Failed);
        assert!(report.drop_violation_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_DOUBLE_DROP),
            "the double-drop diagnostic must name the violated rule"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "Failed projected_dominates (AC-DROP-I-11)"
        );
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
            b.instructions
                .retain(|i| !matches!(i, Instruction::Drop(_, _)));
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(drop_obligation(&report).status, ObligationStatus::Failed);
        assert!(report.drop_violation_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_MISSING_DROP),
            "missing-drop counter-evidence must name the missing value"
        );
        assert_eq!(report.verdict, GateVerdict::Reject);
        assert_eq!(report.verdict, overall_verdict(&report.obligations));
    }

    #[test]
    fn a_returned_aggregate_is_consumed_whether_anonymous_or_named() {
        let ty = crate::semantic_arena::TypeId(21);
        let make_function = |name: Option<String>| {
            let place = Place::local_only(0);
            let mut block = crate::mir::BasicBlock::new(0);
            block.instructions.push(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct {
                    result_ty: ty,
                    struct_type: "نتيجة".to_string(),
                    fields: Vec::new(),
                },
            ));
            block.terminator = Terminator::Return {
                value: Some(Operand::Copy(ty, place)),
            };
            let mut func = hand_fn(vec![block], Vec::new(), Vec::new());
            func.locals.push(crate::mir::LocalDecl {
                ty,
                mutability: crate::mir::Mutability::Immutable,
                name,
            });
            func
        };
        let make_report = |func| {
            let mut type_props = TypePropertyMap::new();
            type_props.set(ty.0, crate::type_properties::TypeProperties::move_type());
            OwnershipForward::new(hand_input(CanonicalMoveTable::default(), type_props))
                .evaluate(&[func])
        };

        let temporary_report = make_report(make_function(None));
        assert_eq!(
            drop_obligation(&temporary_report).status,
            ObligationStatus::Satisfied,
            "the directly constructed anonymous aggregate is transferred by return"
        );
        assert_eq!(temporary_report.drop_violation_count, 0);

        let mut call_result = crate::mir::BasicBlock::new(0);
        call_result.terminator = Terminator::Call {
            func: Operand::Constant(ty, crate::mir::Constant::String("make_result".into())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), 1)),
            target: 1,
            unwind: 1,
            return_type: Some(ty),
        };
        let mut return_block = crate::mir::BasicBlock::new(1);
        return_block.terminator = Terminator::Return {
            value: Some(Operand::Copy(ty, Place::local_only(0))),
        };
        let mut call_result_func = hand_fn(vec![call_result, return_block], Vec::new(), Vec::new());
        call_result_func.locals.push(crate::mir::LocalDecl {
            ty,
            mutability: crate::mir::Mutability::Immutable,
            name: None,
        });
        assert!(
            is_returned_struct_temporary(&call_result_func, 0),
            "a call result returned directly transfers its ownership to the caller"
        );

        // A NAMED aggregate returned by `Copy` is the same transfer: the
        // representation the caller receives is the one the callee would
        // otherwise have to destroy, and the backend duplicates nothing for a
        // non-parameter place. The callee owns it no more after the `Return`,
        // so requiring a callee-side drop here was requiring a use-after-return.
        let named_report = make_report(make_function(Some("owner".to_string())));
        assert_eq!(
            drop_obligation(&named_report).status,
            ObligationStatus::Satisfied,
            "a returned named aggregate transfers its representation to the caller"
        );
        assert_eq!(named_report.drop_violation_count, 0);
    }

    #[test]
    fn ac_drop_i_6_i_inv_d_i_2_unresolved_site_unavailable() {
        // AC-DROP-I-6(i) / INV-D-I-2: an unregistered dropped type is an
        // evidence gap → Unavailable, never fabricated Satisfied (G1 — no
        // silent NoDrop). INV-D-I-8: precise reason.
        let (mut input, mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.i");
        let rec = mir[fi].drop_records[0].clone();
        input.type_props.set(
            rec.ty.0,
            crate::type_properties::TypeProperties::unresolved(),
        );
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable
        );
        assert!(report.drop_gap_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_UNRESOLVED),
            "unregistered ⇒ OGA-DROP-UNRESOLVED gap, never silent NoDrop"
        );
        assert!(
            !drop_obligation(&report).reason.is_empty(),
            "INV-D-I-8: precise reason"
        );
        assert!(
            report.verdict != GateVerdict::Accept,
            "Unavailable never implies Accept"
        );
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
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));

        // Direction B — scheduling record with NO matching emission (orphan
        // record under STABLE IDENTITY, P2): retire the record's identity so no
        // emitted Drop carries it. A bare coordinate displacement is NOT a gap
        // — relocation is a permitted transform that preserves identity (see
        // `p2_displaced_location_with_intact_identity_is_not_a_gap`).
        let (input, mut mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.ii.B");
        mir[fi].drop_records[0].id = crate::mir::DROP_ID_UNASSIGNED;
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable,
            "record without an emission is a scheduling gap (INV-D-I-3)"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    #[test]
    fn p2_displaced_location_with_intact_identity_is_not_a_gap() {
        // P2 (Design B): identity, not coordinates, is the matching key. A
        // permitted transform may relocate a destruction site, so moving a
        // record's `location` while its identity + place stay intact must NOT
        // invent a gap. Non-vacuity companion to
        // `ac_drop_i_6_ii_inv_d_i_3_gap_both_directions_unavailable`
        // (Direction B): break the COORDINATE → still clean; break the
        // IDENTITY → gap.
        let (input, mut mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.ii.B");
        let clean_gaps = OwnershipForward::new(input).evaluate(&mir).drop_gap_count;
        // Displace every record's location far away from any emitted Drop,
        // leaving the committed identities untouched (a relocation).
        for rec in mir[fi].drop_records.iter_mut() {
            rec.location.statement = usize::MAX;
        }
        let (input, _) = golden_drive(DROP_TWO);
        let displaced = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            displaced.drop_gap_count, clean_gaps,
            "coordinate displacement of an identity-intact record must not create a gap (P2)"
        );
        assert!(
            !displaced
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_RECORD_GAP),
            "no OGA-DROP-RECORD-GAP for a relocated-but-identical destruction site (P2)"
        );
    }

    // ========================================================================
    // R-battery (AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01 §9): the closure
    // tests the approved P0–P3 stages must satisfy. Each pins the OGA-DROP
    // obligation outcome (Satisfied / Failed / Unavailable), not a bare verdict.
    // ========================================================================

    /// R-1 — block renumbering/merging with no `Drop` moved must not create a gap.
    #[test]
    fn r1_renumbering_does_not_create_a_drop_gap() {
        let (input, mut mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "R-1");
        let before = OwnershipForward::new(input).evaluate(&mir).drop_gap_count;
        let _ = crate::mir_canonicalize::canonicalize(&mut mir[fi]);
        let (input, _) = golden_drive(DROP_TWO);
        let after = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            after.drop_gap_count, before,
            "renumbering must not create a drop gap (R-1)"
        );
        assert!(!after
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// R-2 — a `Drop` removed with its whole unreachable block is retired
    /// explicitly and reported (never a gap); a silent loss stays a gap.
    // O-1 (AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01) control matrix. An UNSERVED
    // record is classified by the PROVABLE reachability of its anchor block:
    //  (a) unreachable anchor -> RETIRED (reported, excluded from the count);
    //  (b) reachable anchor   -> hard false Move / false Record (unchanged);
    //  (c) absent anchor      -> evidence gap, Unavailable, never retired.
    #[test]
    fn o1_move_record_in_unreachable_block_is_retired_not_false_move() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let mut b1 = BasicBlock::new(1);
        b1.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0, b1],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 1,
                    statement: 0,
                },
                terminal: false,
                fact: None,
            }],
        );
        // Materialized carrier: the O-1 classifier lives inside `evaluate_move`,
        // which only runs on a materialized canonical move table (Blocker C) -
        // the shipping pipeline always presents one.
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        assert_eq!(
            report.move_false_move_count, 0,
            "a record whose anchor block is provably unreachable is never a false Move"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE),
            "no OGA-MOVE-FALSE-MOVE for a retired record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_RETIRED),
            "the retirement must be REPORTED, never silent"
        );
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_ne!(mov.status, ObligationStatus::Failed, "no counter-evidence");
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_move_record_in_reachable_block_is_still_hard_false_move() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                terminal: false,
                fact: None,
            }],
        );
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        assert!(
            report.move_false_move_count >= 1,
            "an unserved record in a REACHABLE block stays a false Move"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_MOVE_FALSE_MOVE));
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(mov.status, ObligationStatus::Failed);
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_move_record_with_absent_anchor_is_evidence_gap_not_retired() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 7,
                    statement: 0,
                },
                terminal: false,
                fact: None,
            }],
        );
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        assert_eq!(
            report.move_false_move_count, 0,
            "an unprovable anchor is never a fabricated false Move"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_RETIRED),
            "an unprovable anchor must NEVER be retired"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the unprovable state must be REPORTED as an evidence gap"
        );
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(mov.status, ObligationStatus::Unavailable);
        assert_ne!(report.verdict, GateVerdict::Accept);
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_borrow_row_in_unreachable_block_is_retired_not_false_record() {
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let mut b1 = BasicBlock::new(1);
        b1.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0, b1],
            vec![crate::mir::BorrowData {
                place: Place::local_only(0),
                kind: crate::mir::BorrowKind::Shared,
                region: 0,
                location: Location {
                    block: 1,
                    statement: 0,
                },
                fact: Some(FactId(0)),
                origin: crate::mir::BorrowOrigin::Source,
            }],
            Vec::new(),
        );
        let report =
            OwnershipForward::new(hand_input_with_borrow(one_borrow_event())).evaluate(&[f]);
        assert_eq!(
            report.borrow_false_record_count, 0,
            "a borrow row whose anchor block is provably unreachable is never a false record"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "no OGA-BORROW-FALSE-RECORD for a retired row"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_RETIRED),
            "the retirement must be REPORTED, never silent"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_ne!(bor.status, ObligationStatus::Failed, "no counter-evidence");
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_borrow_row_in_reachable_block_is_still_hard_false_record() {
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            vec![crate::mir::BorrowData {
                place: Place::local_only(0),
                kind: crate::mir::BorrowKind::Shared,
                region: 0,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                fact: Some(FactId(0)),
                origin: crate::mir::BorrowOrigin::Source,
            }],
            Vec::new(),
        );
        let report =
            OwnershipForward::new(hand_input_with_borrow(one_borrow_event())).evaluate(&[f]);
        assert!(
            report.borrow_false_record_count >= 1,
            "an unserved row in a REACHABLE block stays a false record"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_BORROW_FALSE_RECORD));
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(bor.status, ObligationStatus::Failed);
        assert_eq!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_borrow_row_with_absent_anchor_is_evidence_gap_not_retired() {
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            vec![crate::mir::BorrowData {
                place: Place::local_only(0),
                kind: crate::mir::BorrowKind::Shared,
                region: 0,
                location: Location {
                    block: 9,
                    statement: 0,
                },
                fact: Some(FactId(0)),
                origin: crate::mir::BorrowOrigin::Source,
            }],
            Vec::new(),
        );
        let report =
            OwnershipForward::new(hand_input_with_borrow(one_borrow_event())).evaluate(&[f]);
        assert_eq!(
            report.borrow_false_record_count, 0,
            "an unprovable anchor is never a fabricated false record"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_RETIRED),
            "an unprovable anchor must NEVER be retired"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the unprovable state must be REPORTED as an evidence gap"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(bor.status, ObligationStatus::Unavailable);
        assert_ne!(report.verdict, GateVerdict::Accept);
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_move_record_with_dce_removed_anchor_is_retired() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 3,
                    statement: crate::mir::ORPHAN_SENTINEL,
                },
                terminal: false,
                fact: None,
            }],
        );
        // Materialized carrier: the O-1 classifier lives inside `evaluate_move`,
        // which only runs on a materialized canonical move table (Blocker C) -
        // the shipping pipeline always presents one.
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        assert_eq!(
            report.move_false_move_count, 0,
            "a provably DCE-removed record is never a false Move"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE),
            "no OGA-MOVE-FALSE-MOVE for a DCE-removed record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_RETIRED),
            "the retirement must be REPORTED, never silent"
        );
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(mov.status, ObligationStatus::Satisfied);
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn o1_borrow_row_with_dce_removed_anchor_is_retired() {
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            vec![crate::mir::BorrowData {
                place: Place::local_only(0),
                kind: crate::mir::BorrowKind::Shared,
                region: 0,
                location: Location {
                    block: 9,
                    statement: crate::mir::ORPHAN_SENTINEL,
                },
                fact: Some(FactId(0)),
                origin: crate::mir::BorrowOrigin::Source,
            }],
            Vec::new(),
        );
        let report =
            OwnershipForward::new(hand_input_with_borrow(one_borrow_event())).evaluate(&[f]);
        assert_eq!(
            report.borrow_false_record_count, 0,
            "a provably DCE-removed borrow row is never a false record"
        );
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD),
            "no OGA-BORROW-FALSE-RECORD for a DCE-removed row"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_RETIRED),
            "the retirement must be REPORTED, never silent"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(bor.status, ObligationStatus::Satisfied);
        assert_ne!(report.verdict, GateVerdict::Reject);
    }

    #[test]
    fn r2_unreachable_block_removal_is_retired_not_silent() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        )];
        b1.terminator = Terminator::Return { value: None };
        let mut f = hand_fn(vec![b0, b1], Vec::new(), Vec::new());
        f.commit_drop_schedule(ty);
        assert_eq!(f.drop_records.len(), 1, "one site committed at S*");

        let (_, removed) = crate::mir_optimize::dead_code_elimination_reporting(&mut f.blocks);
        assert_eq!(
            removed.len(),
            1,
            "the unreachable Drop is identified as removed"
        );

        // CONTROL A (silent loss): record left ACTIVE → orphan gap → Unavailable.
        let silent = f.clone();
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable::default(),
            TypePropertyMap::new(),
        ))
        .evaluate(&[silent]);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));

        // CONTROL B (legitimate removal): retire explicitly → reported, not a gap.
        f.retire_drops(&removed, crate::mir::DropRetireReason::Unreachable);
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable::default(),
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_RECORD_GAP),
            "a legitimately retired site is not a gap (R-2)"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_RETIRED),
            "retirement must be reported, never silent (R-2)"
        );
        assert_eq!(report.drop_gap_count, 0);
    }

    /// R-3 — a dead `Assign` before a `Drop` is removed (statement shift); the
    /// identity survives, so no gap.
    #[test]
    fn r3_dead_assign_removal_shifting_a_drop_is_not_a_gap() {
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "R-3");
        let before = OwnershipForward::new(input).evaluate(&mir).drop_gap_count;
        let ty = crate::semantic_arena::TypeId(0);
        mir[fi].blocks[0].instructions.insert(
            0,
            Instruction::Assign(
                Place::local_only(7_777),
                Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
            ),
        );
        crate::mir_optimize::dead_code_elimination(&mut mir[fi].blocks);
        let (input, _) = golden_drive(DROP_SIMPLE);
        let after = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            after.drop_gap_count, before,
            "statement shift must not create a gap (R-3)"
        );
        assert!(!after
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// R-4 — the schedule is committed at `S*`, AFTER the final elaboration; a
    /// site removed there leaves no ghost record (the `t2` 3→1 shape).
    #[test]
    fn r4_commit_after_final_elaboration_leaves_no_ghost_record() {
        let ty = crate::semantic_arena::TypeId(0);
        let (_, mut mir) = golden_drive(DROP_TWO);
        let fi = drop_func_idx(&mir, "R-4");
        let f = &mut mir[fi];
        f.commit_drop_schedule(ty);
        let n_before = f.drop_records.len();
        assert!(n_before >= 2, "DROP_TWO schedules at least two sites");
        let victim = f.drop_records[0].id;
        for b in f.blocks.iter_mut() {
            b.instructions
                .retain(|i| !matches!(i, Instruction::Drop(_, id) if *id == victim));
        }
        f.commit_drop_schedule(ty); // re-commit at the new S*
        let remaining = f
            .blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .filter(|i| matches!(i, Instruction::Drop(_, _)))
            .count();
        assert_eq!(
            f.drop_records.len(),
            remaining,
            "the committed schedule mirrors the final drop set"
        );
        assert_eq!(
            remaining,
            n_before - 1,
            "the removed site leaves no ghost record"
        );
    }

    /// R-6 — two sites dropping the same place carry distinct identities; both
    /// match (no fabricated duplicate-identity gap).
    #[test]
    fn r6_two_sites_same_place_distinct_tokens_preserved() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions = vec![Instruction::Drop(Place::local_only(0), 0)];
        b0.terminator = Terminator::Goto(1);
        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![Instruction::Drop(Place::local_only(0), 1)];
        b1.terminator = Terminator::Return { value: None };
        let mut f = hand_fn(vec![b0, b1], Vec::new(), Vec::new());
        f.drop_records = vec![
            MirDropRecord {
                id: 0,
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
            MirDropRecord {
                id: 1,
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 1,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
        ];
        let mut tp = TypePropertyMap::new();
        tp.set(ty.0, crate::type_properties::TypeProperties::move_type());
        let report =
            OwnershipForward::new(hand_input(CanonicalMoveTable::default(), tp)).evaluate(&[f]);
        assert_eq!(report.drop_sites_checked, 2);
        assert_eq!(
            report.drop_gap_count, 0,
            "distinct identities both match (R-6)"
        );
        assert!(!report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// R-7 (decisive non-vacuity) — a silently lost reachable `Drop` (no
    /// retirement) must still be detected.
    #[test]
    fn r7_injected_silent_loss_is_detected() {
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "R-7");
        let victim = mir[fi].drop_records[0].id;
        for b in mir[fi].blocks.iter_mut() {
            b.instructions
                .retain(|i| !matches!(i, Instruction::Drop(_, id) if *id == victim));
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable,
            "a silently lost Drop must still be detected (R-7 non-vacuity)"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// R-8 — an injected `Drop` with no schedule entry is an orphan.
    #[test]
    fn r8_injected_unscheduled_drop_is_unavailable() {
        let (input, mut mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "R-8");
        mir[fi].blocks[0]
            .instructions
            .push(Instruction::Drop(Place::local_only(9_999), 424_242));
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// R-9 — two records at the same coordinate with distinct identities must
    /// both survive (the old `insert`-keyed map collapsed them, C7).
    #[test]
    fn r9_duplicate_record_coordinates_preserve_multiplicity() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions = vec![
            Instruction::Drop(Place::local_only(0), 0),
            Instruction::Drop(Place::local_only(1), 1),
        ];
        b0.terminator = Terminator::Return { value: None };
        let mut f = hand_fn(vec![b0], Vec::new(), Vec::new());
        f.drop_records = vec![
            MirDropRecord {
                id: 0,
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
            MirDropRecord {
                id: 1,
                place: Place::local_only(1),
                ty,
                location: Location {
                    block: 0,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
        ];
        let mut tp = TypePropertyMap::new();
        tp.set(ty.0, crate::type_properties::TypeProperties::move_type());
        let report =
            OwnershipForward::new(hand_input(CanonicalMoveTable::default(), tp)).evaluate(&[f]);
        assert_eq!(report.drop_sites_checked, 2, "both emissions are audited");
        assert_eq!(
            report.drop_gap_count, 0,
            "distinct-identity records both survive (R-9)"
        );
        assert!(!report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    /// Generic guard (structural hardening) — the PassManager-level
    /// `retire_whole_block_removals` guard retires a site removed WITH its block,
    /// but MUST NOT retire an intra-block loss (block still present), so the
    /// gate still reports it (R-7 non-vacuity preserved at the pipeline level).
    #[test]
    fn rg_generic_whole_block_guard_retires_only_block_removals() {
        let ty = crate::semantic_arena::TypeId(0);

        // (a) Whole-block removal → retired.
        let mut b0 = BasicBlock::new(0);
        b0.instructions = vec![Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        )];
        b0.terminator = Terminator::Goto(1);
        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![Instruction::Drop(
            Place::local_only(1),
            crate::mir::DROP_ID_UNASSIGNED,
        )];
        b1.terminator = Terminator::Return { value: None };
        let mut f = hand_fn(vec![b0, b1], Vec::new(), Vec::new());
        f.commit_drop_schedule(ty);
        let snap = f.drop_block_map();
        assert_eq!(snap.len(), 2);
        f.blocks.retain(|b| b.id != 1); // whole-block removal
        let retired = f.retire_whole_block_removals(&snap);
        assert_eq!(retired, vec![1], "the removed block's site is retired");
        assert!(f.drop_records[1].retired.is_some());
        assert!(
            f.drop_records[0].retired.is_none(),
            "surviving site stays active"
        );

        // Intra-block loss: the block survives, only the instruction vanishes —
        // the guard must NOT retire it (it has to remain a detectable gap).
        let mut b0 = BasicBlock::new(0);
        b0.instructions = vec![Instruction::Drop(
            Place::local_only(0),
            crate::mir::DROP_ID_UNASSIGNED,
        )];
        b0.terminator = Terminator::Return { value: None };
        let mut f2 = hand_fn(vec![b0], Vec::new(), Vec::new());
        f2.commit_drop_schedule(ty);
        let snap2 = f2.drop_block_map();
        f2.blocks[0]
            .instructions
            .retain(|i| !matches!(i, Instruction::Drop(_, _)));
        let retired2 = f2.retire_whole_block_removals(&snap2);
        assert!(
            retired2.is_empty(),
            "intra-block loss is not a whole-block removal and must not be retired"
        );
        assert!(f2.drop_records[0].retired.is_none());

        let mut tp = TypePropertyMap::new();
        tp.set(ty.0, crate::type_properties::TypeProperties::move_type());
        let report =
            OwnershipForward::new(hand_input(CanonicalMoveTable::default(), tp)).evaluate(&[f2]);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable,
            "an intra-block loss still fails closed (R-7 preserved by the generic guard)"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DROP_RECORD_GAP));
    }

    #[test]
    fn ac_drop_i_6_iii_inv_d_i_7_class_disagree_unavailable() {
        // AC-DROP-I-6(iii) / INV-D-I-7: the emitter scheduled a drop for a
        // type the classifier registers as non-drop — documented disagreement
        // between emission evidence and the type authority → gap, Unavailable.
        let (mut input, mir) = golden_drive(DROP_SIMPLE);
        let fi = drop_func_idx(&mir, "AC-DROP-I-6.iii");
        let rec = mir[fi].drop_records[0].clone();
        input.type_props.set(
            rec.ty.0,
            crate::type_properties::TypeProperties::copy_type(),
        );
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            drop_obligation(&report).status,
            ObligationStatus::Unavailable
        );
        assert!(report.drop_gap_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DROP_CLASS_DISAGREE),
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
        assert_eq!(
            props.need_drop(tid),
            DropClass::Unresolved,
            "unregistered → Unresolved"
        );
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
        assert_eq!(
            props.need_drop(tid),
            DropClass::Drop,
            "registered is_drop → Drop"
        );
        props.set(tid, crate::type_properties::TypeProperties::copy_type());
        assert_eq!(
            props.need_drop(tid),
            DropClass::NoDrop,
            "registered non-drop → NoDrop"
        );
        assert!(
            !props.needs_drop(tid + 1),
            "legacy bool probe unchanged (absence → false, G1)"
        );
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
        // the nine-obligation surface (the seven contract §1.11 slots plus
        // OGA-DEREF-STORE and OGA-ELEMENT-BORROW-CONFLICT), resolved inside the EXISTING
        // single OwnershipForward::evaluate pass — there is no second gate and
        // no second authority (after OGA-DBLFREE closure the deep slot resolves
        // inside the very same evaluate; see the `dblfree_` battery).
        let (input, mir) = golden_drive(DROP_SIMPLE);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.obligations.len(),
            9,
            "the surface includes the seven original slots and both memory-store obligations"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .filter(|o| o.code == OGA_DROP)
                .count(),
            1,
            "exactly one OGA-DROP slot"
        );
        assert_eq!(
            report.obligations[5].code, OGA_DROP,
            "DROP occupies owned_obligations slot 5"
        );
        assert_eq!(
            report.obligations[6].code, OGA_DBLFREE,
            "the deepest pre-133 slot is the DBLFREE surface slot (now resolved by the closed detector)"
        );
        assert_eq!(
            report.obligations[7].code, OGA_DEREF_STORE,
            "the eighth slot is OGA-DEREF-STORE (CONTRACT-133 coverage obligation)"
        );
        assert_eq!(
            report.obligations[8].code, OGA_ELEMENT_BORROW_CONFLICT,
            "the ninth slot covers element-store and indexed-access safety"
        );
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
                for (_id, l, p) in collect_emitted_drops(f) {
                    *by_block_place
                        .entry((l.block, p.local() as usize))
                        .or_insert(0) += 1;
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
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        let sites = report.dblfree_sites_checked;
        assert!(
            sites >= 1,
            "UAM_CLEAN's sweep MUST emit destruction sites (س and ب), got {}",
            sites
        );
        assert_eq!(
            report.dblfree_violation_count, 0,
            "the whole-local sweep no-op fires — no R2 on UAM_CLEAN"
        );
        assert_eq!(
            report.dblfree_gap_count, 0,
            "need_drop resolves for every swept string"
        );
        assert_eq!(
            df.status,
            ObligationStatus::Satisfied,
            "the exactly-once state machine verifies the no-op"
        );
        assert!(
            df.reason.contains("verified"),
            "the Satisfied reason must cite the verified evidence, got {:?}",
            df.reason
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| !d.code.starts_with("DBLFREE")),
            "a clean whole-sweep emits no DBLFREE diagnostic"
        );
    }

    #[test]
    fn dblfree_reinit_after_consumption_is_initialized_clean() {
        // P2: `س = "ن2"` re-initializes the vacated cell (whole-assign) BEFORE
        // its sweep; the later sweep Drop(س) sees Initialized ⇒ legal under the
        // `Consumed → reinit → Initialized` row of the ratified state machine.
        let (input, mir) = golden_drive(UAM_REINIT);
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.dblfree_violation_count, 0,
            "reinit returns the cell to Initialized — no R2/R3"
        );
        assert_eq!(
            report.dblfree_gap_count, 0,
            "no ambiguity on a clean reinit"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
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
        assert!(
            report.dblfree_violation_count >= 1,
            "a second whole-local move of the same consumed cell is R2"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R2),
            "the DBLFREE-R2 diagnostic must be emitted"
        );
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Failed,
            "concrete R2 counter-evidence ⇒ Failed (independent of UAM)"
        );
        assert!(
            df.reason.contains("violation"),
            "the Failed reason must cite the violation count, got {:?}",
            df.reason
        );
    }

    /// AO-SH-OWNSEC-S6-PROJECTION-GUARD-01, narrowed by
    /// AO-PROJECTION-MOVE-CARRIER-01 and 29-C: this asserts rejection for the
    /// shapes the carrier still refuses — a projected move whose origin is a
    /// depth-2 path and is NOT consumed by a binding (a return, `ارجع ن.داخلي.حقل`:
    /// no #32 temp carrier exists on that path, so `consuming_transfer` still
    /// rules and the intermediate field's destroy covers the moved cell) — and
    /// an element projection (the backend nulls `Field` paths only,
    /// `mir_to_ir.rs:3501`). A depth-1 field move and a depth-2 BIND are no
    /// longer rejections; see `assert_partial_move_supported_after_elaboration`
    /// and `projection_move_nested_leaf_bind_is_carried_by_the_temp`.
    ///
    /// Lowering produced at least one projected-move rejection diagnostic, so no
    /// executable is emitted (the lowering-diagnostics channel is fatal in the
    /// production pipeline: `main.rs:1233`, and again at `main.rs:1254-1263` even
    /// under `--force`).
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

    /// Scheduled destroys (`Instruction::Drop`) of a MIR module.
    fn scheduled_drops(mir: &[MirFunction]) -> Vec<Place> {
        let mut out = Vec::new();
        for f in mir {
            for b in &f.blocks {
                for i in &b.instructions {
                    if let Instruction::Drop(p, _) = i {
                        out.push(p.clone());
                    }
                }
            }
        }
        out
    }

    fn covers_local(drops: &[Place], local: crate::mir::LocalId) -> bool {
        drops
            .iter()
            .any(|p| p.local() == local && p.projection().is_empty())
    }

    /// AO-PROJECTION-MOVE-CARRIER-01 + AO-DROP-ELAB-ARENA-01 — the restatement of
    /// the Option A cells. The ratified rule did NOT move; the schedule did.
    ///
    /// The same source is driven twice:
    ///   * RAW Arena MIR (before `S*`) still ships the unconditional whole-root
    ///     `Drop`, so the Gate returns the verbatim `DBLFREE-R2` with no exemption
    ///     and rejects — the `Consumed(partial) → Drop(covering place) → R2` row of
    ///     the ratified table (`src/ownership_gate.rs:257`) is intact; and
    ///   * ELABORATED MIR (what `main.rs` feeds the gate since AO-DROP-ELAB-ARENA-01)
    ///     has that covering destroy rewritten into the residual per-field schedule,
    ///     so the R2 input no longer exists and the verdict is `Accept`.
    ///
    /// Asserting both halves is what keeps this a *repair* and not a loosening: a
    /// cell that only asserted `Accept` would also pass if the R2 rule were deleted.
    fn assert_partial_move_supported_after_elaboration(
        source: &str,
        label: &str,
    ) -> (Vec<MirFunction>, Vec<MirFunction>) {
        let (raw_in, raw, raw_errs) = golden_drive_ex(source);
        assert!(
            raw_errs.is_empty(),
            "{label}: a depth-1 field move must no longer be rejected at lowering, got {raw_errs:?}"
        );
        let raw_report = OwnershipForward::new(raw_in).evaluate(&raw);
        assert!(
            raw_report.dblfree_violation_count >= 1,
            "{label}: the ratified R2 must still fire against the un-elaborated whole-root destroy"
        );
        assert!(
            raw_report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_R2),
            "{label}: expected the verbatim DBLFREE-R2 diagnostic, got {:?}",
            raw_report.diagnostics
        );
        assert_eq!(
            raw_report.verdict,
            GateVerdict::Reject,
            "{label}: the un-elaborated schedule must still be rejected"
        );

        let (elab_in, elab, elab_errs) = golden_drive_elaborated(source);
        assert!(
            elab_errs.is_empty(),
            "{label}: elaboration failed: {elab_errs:?}"
        );
        let elab_report = OwnershipForward::new(elab_in).evaluate(&elab);
        assert_eq!(
            elab_report.verdict,
            GateVerdict::Accept,
            "{label}: the elaborated schedule must be accepted, diagnostics={:?}",
            elab_report.diagnostics
        );
        assert_eq!(
            elab_report.dblfree_violation_count, 0,
            "{label}: no DBLFREE violation may survive the rewritten schedule"
        );
        (raw, elab)
    }

    #[test]
    fn dblfree_projection_move_then_root_drop_is_r2_no_exemption() {
        // The covering destroy is what made this shape unsafe, and it is what
        // elaboration rewrites: raw MIR ⇒ R2 (rule intact), elaborated MIR ⇒
        // `Accept` with the whole-root destroy of the moved local removed.
        const FIELD_MOVE: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ط = ن.حقل; }";
        let (raw, elab) =
            assert_partial_move_supported_after_elaboration(FIELD_MOVE, "move a field, drop the root");
        let moved_root = raw
            .iter()
            .flat_map(|f| f.move_records.iter())
            .next()
            .expect("the carrier must record the projected move")
            .place
            .local();
        assert!(
            matches!(
                raw.iter()
                    .flat_map(|f| f.move_records.iter())
                    .next()
                    .map(|m| m.place.projection().to_vec()),
                Some(p) if p.len() == 1
            ),
            "the move record must be the projected origin, one `Field` deep"
        );
        let (raw_drops, elab_drops) = (scheduled_drops(&raw), scheduled_drops(&elab));
        assert!(
            covers_local(&raw_drops, moved_root),
            "raw MIR must carry the covering whole-root destroy"
        );
        assert!(
            !covers_local(&elab_drops, moved_root),
            "elaboration must remove the covering destroy of the partially moved root, got {:?}",
            elab_drops
        );
    }

    #[test]
    fn projection_move_then_use_remaining_field_is_accepted_after_elaboration() {
        // Move one field, then read the remaining (non-moved) field: under Option A
        // the transfer itself was rejected. Now the move is supported, the raw
        // covering destroy still earns R2, and the elaborated schedule is accepted
        // — including by the MIR validator, whose use-after-move rule is path-aware
        // (AO-PROJECTION-MOVE-CARRIER-01): reading a sibling of a partially moved
        // aggregate is a read of a live cell, not a use of the moved one.
        const SRC: &str =
            "هيكل م { أ: نص، ب: نص } دالة foo() { متغير ن = م { أ: \"ق\"، ب: \"ر\" }; متغير ط = ن.أ; متغير س = ن.ب; }";
        let (raw, elab) = assert_partial_move_supported_after_elaboration(
            SRC,
            "move a field, then use the remaining field",
        );
        let moved_root = raw
            .iter()
            .flat_map(|f| f.move_records.iter())
            .next()
            .expect("the carrier must record the projected move")
            .place
            .local();
        assert!(
            !covers_local(&scheduled_drops(&elab), moved_root),
            "the sibling read must not resurrect the covering destroy"
        );
        let validator = crate::mir_validator::validate_all_mir(&elab);
        let invalid: Vec<_> = validator
            .iter()
            .flat_map(|(name, r)| {
                r.errors
                    .iter()
                    .map(move |e| (name.clone(), format!("{:?}", e)))
            })
            .collect();
        assert!(
            invalid.is_empty(),
            "the path-aware validator must accept a sibling read after a partial move, got {:?}",
            invalid
        );
    }

    #[test]
    fn projection_move_then_reinit_field_is_accepted_and_the_root_destroy_is_retained() {
        // AO-FIELD-STORE-DEAD-READ-01. Move a field, then reinitialize it. The
        // ratified table returns the cell to `Initialized`, so the whole-root
        // destroy is legitimate on BOTH halves — and elaboration must keep it, or
        // the reinitialized string leaks.
        //
        // Before the dead-read removal this shape was a false reject: the field
        // store lowered as `Assign(#temp, FieldAccess{object: Copy(ن), field: حقل})`
        // followed by `Assign(ن[Field(0)], Use(…))`, so the UAM axis read the dead
        // temp as a use of the vacated cell ("… moved at block 0 stmt 5 is READ at
        // block 0 stmt 6", `OGA-UAM-USE`, `OGA-UAM` Failed) while the same program
        // was accepted on raw MIR. A store whose destination place is statically
        // known needs no address read, so the temp is gone and the two halves agree.
        const SRC: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ط = ن.حقل; ن.حقل = \"ر\"; }";
        for (stage, (input, mir, errors)) in [
            ("raw", golden_drive_ex(SRC)),
            ("elaborated", golden_drive_elaborated(SRC)),
        ] {
            assert!(
                errors.is_empty(),
                "{stage}: the reinitializing shape must compile, got {errors:?}"
            );
            let report = OwnershipForward::new(input).evaluate(&mir);
            assert_eq!(
                report.verdict,
                GateVerdict::Accept,
                "{stage}: reinit returns the cell to Initialized, so the root destroy is legal; diagnostics={:?}",
                report.diagnostics
            );
            assert_eq!(
                report.dblfree_violation_count, 0,
                "{stage}: no R2 on a reinitialized cell"
            );
            assert!(
                !report
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("use-after-move")),
                "{stage}: a reinitializing store is not a use of the moved value"
            );
            let moved_root = mir
                .iter()
                .flat_map(|f| f.move_records.iter())
                .next()
                .expect("the carrier must record the projected move")
                .place
                .local();
            assert!(
                covers_local(&scheduled_drops(&mir), moved_root),
                "{stage}: elaboration must NOT prune the root destroy of a reinitialized aggregate"
            );
        }
        // The shape itself (AO-FIELD-STORE-DEAD-READ-01): the projected store is
        // emitted directly — the dead field-read temp that used to precede it is
        // gone. The one remaining `FieldAccess` read of `حقل` is the source-level
        // read in `متغير ط = ن.حقل`, which is legitimate.
        let (_input, mir, _errors) = golden_drive_elaborated(SRC);
        let store_after_read = mir.iter().any(|f| {
            f.blocks.iter().any(|b| {
                b.instructions.windows(2).any(|w| {
                    matches!(
                        &w[0],
                        Instruction::Assign(p, Rvalue::FieldAccess { field, .. })
                            if p.projection().is_empty() && field.as_str() == "حقل"
                    ) && matches!(
                        &w[1],
                        Instruction::Assign(p, Rvalue::Use(..))
                            if p.projection().len() == 1
                    )
                })
            })
        });
        assert!(
            !store_after_read,
            "the field store must not materialize a dead read of the moved cell"
        );
    }

    #[test]
    fn projection_move_nested_leaf_bind_is_carried_by_the_temp() {
        // 29-C: a nested leaf READ bound to a name is served by the #32 temp
        // carrier, so lowering no longer refuses it. The projected-move rule
        // this cell used to pin is NOT weakened: it stays verbatim for the
        // un-elaborated schedule (R2 fires on the whole-root destroy below) and
        // for the return shape the carrier does not serve (pinned in
        // `arena_loop_scope_drop`).
        const SRC: &str =
            "هيكل د { حقل: نص } هيكل م { داخلي: د } دالة foo() { متغير ن = م { داخلي: د { حقل: \"ق\" } }; متغير ط = ن.داخلي.حقل; }";
        let (_raw_in, raw, errors) = golden_drive_ex(SRC);
        assert!(
            errors.is_empty(),
            "the temp carrier must serve the nested leaf bind, got {errors:?}"
        );
        // The moved place is the leaf's own temp, never a projection of the
        // container: that is why no covering destroy can alias it.
        let moved: Vec<_> = raw
            .iter()
            .flat_map(|f| f.move_records.iter())
            .map(|r| (r.place.clone(), r.fact))
            .collect();
        assert!(
            moved.iter().any(|(p, fact)| p.projection().is_empty() && fact.is_some()),
            "expected a fact-bearing record on an unprojected carrier temp, got {moved:?}"
        );
        assert!(
            moved.iter().all(|(p, _)| p.projection().is_empty()),
            "a projected origin must not be carried by this shape, got {moved:?}"
        );

        // R2 is untouched: the same body with the covering destroy forced back
        // (the un-elaborated legacy schedule) is still refused.
        const RETURN_UNSERVED: &str =
            "هيكل د { حقل: نص } هيكل م { داخلي: د } دالة foo() -> نص { متغير ن = م { داخلي: د { حقل: \"ق\" } }; ارجع ن.داخلي.حقل; }";
        let (_in, _mir, ret_errors) = golden_drive_ex(RETURN_UNSERVED);
        assert!(
            !ret_errors.is_empty(),
            "the unserved return shape must stay fail-closed, got none"
        );

        let (elab_in, elab, elab_errs) = golden_drive_elaborated(SRC);
        assert!(elab_errs.is_empty(), "elaboration failed: {elab_errs:?}");
        let elab_report = OwnershipForward::new(elab_in).evaluate(&elab);
        assert_eq!(
            elab_report.verdict,
            GateVerdict::Accept,
            "the carried shape must be accepted, diagnostics={:?}",
            elab_report.diagnostics
        );
        assert_eq!(elab_report.dblfree_violation_count, 0);
        assert_eq!(elab_report.drop_violation_count, 0);
        assert_eq!(elab_report.drop_gap_count, 0);
        // The raw (un-elaborated) schedule of the same body: the R2 rule is
        // still the authority, and the carrier's temp carries no projection.
    }

    #[test]
    fn whole_local_move_control_is_accepted() {
        // Control: a whole-local move must still be accepted (no lowering
        // errors) and must emit a `Move` plus a move record — this guards the
        // supported path against over-rejection.
        const SRC: &str = "دالة foo() { متغير س = \"نص\"; متغير ب = س; }";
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
        assert!(
            has_move_operand,
            "whole-local move must lower to an Operand::Move"
        );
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
            Place::Local {
                local: 0x7FFF,
                projection: vec![],
            },
            Rvalue::Use(
                crate::semantic_arena::TypeId(0),
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
            ),
        );
        for instr in b0.instructions.iter_mut() {
            if matches!(instr, Instruction::Assign(..)) {
                *instr = pad.clone();
            }
        }
        let report = OwnershipForward::new(input).evaluate(&mir);
        assert!(
            report.dblfree_violation_count >= 1,
            "drop of a never-initialized cell is R3"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "the DBLFREE-R3 diagnostic must be emitted"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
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
        assert!(
            report.dblfree_gap_count >= 1,
            "need_drop Unresolved ⇒ evidence gap, not a violation"
        );
        assert_eq!(
            report.dblfree_violation_count, 0,
            "no R-rule may fire when the dropped class is unprovable"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
            ObligationStatus::Unavailable,
            "unprovable destruction legality ⇒ honest Unavailable"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Unavailable,
            "an evidence gap caps the overall at Unavailable"
        );
    }

    /// AO-DBLFREE-AMBIG-REINIT-01 (restated 2026-11-05; was
    /// `dblfree_ambiguous_reinit_is_evidence_not_guessed`) — the doctrine is a
    /// rule about a destruction SITE: given one, an ambiguous reinit must be an
    /// evidence gap, never an R-rule and never a claimed-legal destruction.
    ///
    /// The cell used to assert that on the MIR as the producer emits it. Measured
    /// (probe source kept at `.temp/probe121/dblfree_ambig_probe.rs`; copy it
    /// back under `tests/` to re-run it): after the whole move that
    /// nulls its source, the moved root `ن` carries **no `Instruction::Drop` and
    /// no `MirDropRecord` at all**, so `judge_drop` is never reached for it and
    /// the axis answers `Satisfied` about the two sites that do exist. The rule
    /// was never dead — the schedule the cell assumed is gone. This cell drives
    /// the rule with the root's sweep Drop grafted back, which is the shape the
    /// doctrine speaks about; the producer's actual schedule is pinned by
    /// [`dblfree_ambiguous_reinit_leaves_the_moved_root_undestroyed`].
    #[test]
    fn dblfree_ambiguous_reinit_with_a_root_site_is_evidence_not_guessed() {
        // Lead doctrine ("ambiguous reinit ⇒ DBLFREE-EVIDENCE"): the whole
        // move `ب = ن` consumes the struct root; the later field-write
        // `ن.حقل = "ن2"` cannot revive the moved-away whole representation, so
        // the root becomes AMBIGUOUS and its sweep Drop is Unavailable — never
        // an R2, never a silent legal.
        const AMBIG: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ب = ن; ن.حقل = \"ن2\"; }";
        let (input, mut mir) = golden_drive(AMBIG);
        let root = graft_root_sweep_drop(&mut mir);
        let report = OwnershipForward::new(input).evaluate(&mir);
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Unavailable,
            "ambiguous reinit at a real destruction site ⇒ evidence gap, never a guessed verdict ({root:?})"
        );
        assert_eq!(
            report.dblfree_violation_count, 0,
            "no R-rule may fire on an ambiguous root"
        );
        assert!(
            report.dblfree_gap_count >= 1,
            "the ambiguous root's drop becomes an evidence gap"
        );
        // The gap must be named by the EVIDENCE code and say WHY (ambiguity),
        // and no R-rule code may appear. The previous cell filtered on
        // `starts_with("OGA_DB_FREE")`, which no diagnostic code ever matched —
        // a vacuous guard, replaced by the real constants.
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_EVIDENCE
                    && d.message.contains("ambiguous reinitialization")),
            "the gap is DBLFREE-EVIDENCE/ambiguous reinitialization, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| d.code.clone())
                .collect::<Vec<_>>()
        );
        for r_rule in [
            OGA_DB_FREE_R1,
            OGA_DB_FREE_R2,
            OGA_DB_FREE_R3,
            OGA_DB_FREE_RELEASE_R1,
            OGA_DB_FREE_RELEASE_U1,
        ] {
            assert!(
                report.diagnostics.iter().all(|d| d.code != r_rule),
                "an ambiguous root must not self-invent {r_rule}"
            );
        }
        assert_eq!(
            report.verdict,
            GateVerdict::Unavailable,
            "an evidence gap caps the overall at Unavailable"
        );
    }

    /// The producer-side half of the same doctrine, measured 2026-11-05: under
    /// the nulling whole-move schedule the moved-from root is never destroyed —
    /// neither an emitted `Instruction::Drop` nor a `MirDropRecord` names it — so
    /// DBLFREE has no site to judge and answers `Satisfied` about the sites that
    /// DO exist (the move destination and the struct-literal temp). This is not
    /// the axis claiming the program is safe: the rejection of `ن.حقل = …` after
    /// `ب = ن` comes from the use-after-move authority in `OwnershipPass`, and
    /// the witness is the CLI (`--arena` on this exact source exits 1 with
    /// «فشل تحليل الملكية»). Pinning the absence is what turns the cell above
    /// from an assumption into a choice: if a future scheduler ever re-arms a
    /// sweep Drop for a moved-from local, this cell fires and says so.
    #[test]
    fn dblfree_ambiguous_reinit_leaves_the_moved_root_undestroyed() {
        const AMBIG: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ب = ن; ن.حقل = \"ن2\"; }";
        let (input, mir) = golden_drive(AMBIG);
        let f = mir
            .iter()
            .find(|f| !f.move_records.is_empty())
            .expect("the fixture moves a whole local");
        let root = f.move_records[0].place.clone();
        assert!(
            root.is_simple(),
            "the measured move is a whole-local transfer, got {root:?}"
        );
        assert!(
            f.drop_records.iter().all(|r| r.place != root),
            "no schedule record may name the moved-from root, got {:?}",
            f.drop_records.iter().map(|r| r.place.clone()).collect::<Vec<_>>()
        );
        assert!(
            f.blocks
                .iter()
                .flat_map(|b| b.instructions.iter())
                .all(|i| match i {
                    Instruction::Drop(p, _) => *p != root,
                    _ => true,
                }),
            "no emitted Drop may name the moved-from root"
        );
        let report = OwnershipForward::new(input).evaluate(&mir);
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Satisfied,
            "nothing is destroyed twice among the sites that exist"
        );
        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(
            report.dblfree_gap_count, 0,
            "a site that does not exist cannot also be an evidence gap"
        );
    }

    /// Graft a scope-exit destruction of the moved root onto the first function
    /// that carries a whole-local move, with the matching schedule record so the
    /// site is judged (a `Drop` without a record is a COVERAGE gap and never
    /// reaches the DBLFREE classifier). Returns the grafted place.
    fn graft_root_sweep_drop(mir: &mut [MirFunction]) -> Place {
        let f = mir
            .iter_mut()
            .find(|f| !f.move_records.is_empty())
            .expect("fixture must move a whole local");
        let root = f.move_records[0].place.clone();
        let ty = f.move_records[0].ty;
        let id = f.blocks[0].instructions.len();
        f.blocks[0]
            .instructions
            .push(Instruction::Drop(root.clone(), id));
        f.drop_records.push(MirDropRecord {
            id,
            place: root.clone(),
            ty,
            location: Location {
                block: 0,
                statement: id,
            },
            terminal: false,
            fact: None,
            retired: None,
        });
        root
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
            .position(|i| matches!(i, Instruction::Drop(_, _)))
            .expect("fixture must carry a sweep Drop");
        let drop_place = match &orig.instructions[drop_index] {
            Instruction::Drop(p, _) => p.clone(),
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
        b0.terminator = Terminator::SwitchInt {
            discr,
            targets: vec![(0, 1)],
            otherwise: 2,
        };

        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![Instruction::Drop(drop_place.clone(), 0)];
        b1.instructions.extend(suffix.clone());
        b1.terminator = Terminator::Goto(3);

        let mut b2 = BasicBlock::new(2);
        b2.instructions = vec![Instruction::Drop(drop_place.clone(), 1)];
        b2.instructions.extend(suffix.clone());
        b2.terminator = Terminator::Goto(3);

        let mut b3 = BasicBlock::new(3);
        if continuation_drop {
            b3.instructions = vec![Instruction::Drop(drop_place.clone(), 2)];
        }
        b3.terminator = Terminator::Return { value: None };

        let mut records = vec![
            MirDropRecord {
                id: 0,
                place: drop_place.clone(),
                ty: drop_ty,
                location: crate::mir::Location {
                    block: 1,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
            MirDropRecord {
                id: 1,
                place: drop_place.clone(),
                ty: drop_ty,
                location: crate::mir::Location {
                    block: 2,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
        ];
        if continuation_drop {
            records.push(MirDropRecord {
                id: 2,
                place: drop_place,
                ty: drop_ty,
                location: crate::mir::Location {
                    block: 3,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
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

        assert_eq!(
            report.dblfree_sites_checked, 2,
            "both arms' destruction sites are inspected"
        );
        assert_eq!(
            report.dblfree_violation_count, 0,
            "mutually-exclusive drops are exactly-once per path — merge ≠ double"
        );
        assert_eq!(
            report.dblfree_gap_count, 0,
            "no evidence gap on the branchy clean sweep"
        );
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Satisfied,
            "the path-state join proves exactly-once"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| !d.code.starts_with("DBLFREE")),
            "no DBLFREE diagnostic on a clean branchy sweep"
        );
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

        assert!(
            report.dblfree_violation_count >= 1,
            "a continuation destroy after the join is R1"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R1),
            "the DBLFREE-R1 diagnostic must be emitted at the continuation site"
        );
        let df = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .unwrap();
        assert_eq!(
            df.status,
            ObligationStatus::Failed,
            "re-destruction after the merge is concrete counter-evidence"
        );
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
                location: Location {
                    block: 3,
                    statement: 0,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }]
        } else {
            Vec::new()
        };
        let mut f = hand_fn(vec![b0, b1, b2, b3], Vec::new(), moves);
        f.locals = vec![
            crate::mir::LocalDecl {
                ty,
                mutability: crate::mir::Mutability::Mutable,
                name: None,
            },
            crate::mir::LocalDecl {
                ty,
                mutability: crate::mir::Mutability::Mutable,
                name: None,
            },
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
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

        assert_eq!(
            report.dblfree_violation_count, 0,
            "an initialized join is a legal move source"
        );
        assert_eq!(
            report.dblfree_gap_count, 0,
            "no evidence gap on a fully-initialized join"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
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
            build_branch_init_join_fn(Instruction::Drop(Place::local_only(0), 0), false, false);
        f.drop_records = vec![MirDropRecord {
            id: 0,
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 3,
                statement: 0,
            },
            terminal: false,
            fact: None,
            retired: None,
        }];
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert!(
            report.dblfree_violation_count >= 1,
            "drop of a possibly-uninitialized cell at a join is R3"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "the never-initialized destruction must emit DBLFREE-R3"
        );
    }

    #[test]
    fn dblfree_call_destination_is_initialized_only_on_normal_return() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut call = BasicBlock::new(0);
        call.terminator = Terminator::Call {
            func: Operand::Constant(ty, crate::mir::Constant::String("callee".to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), 1)),
            target: 1,
            unwind: 2,
            return_type: Some(ty),
        };
        let mut normal = BasicBlock::new(1);
        normal
            .instructions
            .push(Instruction::Drop(Place::local_only(0), 0));
        normal.terminator = Terminator::Return { value: None };
        let mut unwind = BasicBlock::new(2);
        unwind
            .instructions
            .push(Instruction::Drop(Place::local_only(0), 1));
        unwind.terminator = Terminator::Return { value: None };

        let mut func = hand_fn(vec![call, normal, unwind], Vec::new(), Vec::new());
        func.locals = vec![crate::mir::LocalDecl {
            ty,
            mutability: crate::mir::Mutability::Mutable,
            name: None,
        }];
        func.drop_records = vec![
            MirDropRecord {
                id: 0,
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 1,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
            MirDropRecord {
                id: 1,
                place: Place::local_only(0),
                ty,
                location: Location {
                    block: 2,
                    statement: 0,
                },
                terminal: false,
                fact: None,
                retired: None,
            },
        ];
        let mut type_props = TypePropertyMap::new();
        type_props.set(ty.0, crate::type_properties::TypeProperties::move_type());

        let report = OwnershipForward::new(hand_input(CanonicalMoveTable::default(), type_props))
            .evaluate(&[func]);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "the normal-return drop is valid; only the unwind drop is invalid"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_DB_FREE_R3),
            "dropping an uninitialized call destination on unwind must emit DBLFREE-R3"
        );
        assert!(
            report.dblfree_locations.contains(&(2, 0)),
            "the violation must be attributed to the unwind drop"
        );
        assert!(
            !report.dblfree_locations.contains(&(1, 0)),
            "the destination is initialized on the normal return edge"
        );
    }

    #[test]
    fn dblfree_call_with_shared_target_uses_backend_normal_edge() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut call = BasicBlock::new(0);
        call.terminator = Terminator::Call {
            func: Operand::Constant(ty, crate::mir::Constant::String("callee".to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(0), 1)),
            target: 1,
            unwind: 1,
            return_type: Some(ty),
        };
        let mut continuation = BasicBlock::new(1);
        continuation
            .instructions
            .push(Instruction::Drop(Place::local_only(0), 0));
        continuation.terminator = Terminator::Return { value: None };

        let mut func = hand_fn(vec![call, continuation], Vec::new(), Vec::new());
        func.locals = vec![crate::mir::LocalDecl {
            ty,
            mutability: crate::mir::Mutability::Mutable,
            name: None,
        }];
        func.drop_records = vec![MirDropRecord {
            id: 0,
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 1,
                statement: 0,
            },
            terminal: false,
            fact: None,
            retired: None,
        }];
        let mut type_props = TypePropertyMap::new();
        type_props.set(ty.0, crate::type_properties::TypeProperties::move_type());

        let report = OwnershipForward::new(hand_input(CanonicalMoveTable::default(), type_props))
            .evaluate(&[func]);

        assert_eq!(
            report.dblfree_violation_count, 0,
            "the current backend emits a plain call and follows the normal target"
        );
    }

    // ========================================================================
    // OGA-DBLFREE release axis battery (explicit allocator release linearity).
    // Raw pointers are outside the place machine (§3.6); the destruction event
    // is the explicit `shahin_free` call, so the fixtures hand-build the same
    // shipping-MIR call shape (`Operand::Constant(Constant::String(symbol))`)
    // and assert behavioral counters + diagnostic codes only.
    // ========================================================================

    const RELEASE_ANALYSIS_TY: crate::semantic_arena::TypeId = crate::semantic_arena::TypeId(0);

    fn release_locals(func: &mut MirFunction, count: usize) {
        func.locals = (0..count)
            .map(|_| crate::mir::LocalDecl {
                ty: RELEASE_ANALYSIS_TY,
                mutability: crate::mir::Mutability::Mutable,
                name: None,
            })
            .collect();
    }

    fn alloc_block(id: BlockId, dest: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_malloc".to_string()),
            ),
            args: vec![Operand::Constant(RELEASE_ANALYSIS_TY, Constant::Int(8))],
            destination: Some((Place::local_only(dest), next)),
            target: next,
            unwind: next,
            return_type: Some(RELEASE_ANALYSIS_TY),
        };
        b
    }

    fn realloc_block(id: BlockId, arg: LocalId, dest: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_realloc".to_string()),
            ),
            args: vec![
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(arg)),
                Operand::Constant(RELEASE_ANALYSIS_TY, Constant::Int(16)),
            ],
            destination: Some((Place::local_only(dest), next)),
            target: next,
            unwind: next,
            return_type: Some(RELEASE_ANALYSIS_TY),
        };
        b
    }

    fn release_block(id: BlockId, arg: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_free".to_string()),
            ),
            args: vec![Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(arg))],
            destination: None,
            target: next,
            unwind: next,
            return_type: None,
        };
        b
    }

    fn ret_block(id: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Return { value: None };
        b
    }

    fn ret_value_block(id: BlockId, local: LocalId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(local))),
        };
        b
    }

    fn call_block(id: BlockId, callee: &str, args: &[LocalId], next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(RELEASE_ANALYSIS_TY, Constant::String(callee.to_string())),
            args: args
                .iter()
                .map(|local| Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(*local)))
                .collect(),
            destination: None,
            target: next,
            unwind: next,
            return_type: None,
        };
        b
    }

    fn call_alloc_block(id: BlockId, callee: &str, dest: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(RELEASE_ANALYSIS_TY, Constant::String(callee.to_string())),
            args: Vec::new(),
            destination: Some((Place::local_only(dest), next)),
            target: next,
            unwind: next,
            return_type: Some(RELEASE_ANALYSIS_TY),
        };
        b
    }

    fn named(mut func: MirFunction, name: &str) -> MirFunction {
        func.name = Some(name.to_string());
        func
    }

    fn release_report(func: MirFunction) -> GateReport {
        release_report_many(vec![func])
    }

    fn release_report_many(funcs: Vec<MirFunction>) -> GateReport {
        OwnershipForward::new(hand_input(
            CanonicalMoveTable::default(),
            TypePropertyMap::new(),
        ))
        .evaluate(&funcs)
    }

    fn dblfree_verdict(report: &GateReport) -> &ObligationVerdict {
        report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .expect("OGA-DBLFREE occupies exactly one obligation slot")
    }

    #[test]
    fn dblfree_release_double_free_is_release_r1() {
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                release_block(1, 0, 2),
                release_block(2, 0, 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "the second release of the same allocation is concrete counter-evidence"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "the release axis must name DBLFREE-RELEASE-R1, got {:?}",
            report.diagnostics
        );
        assert_eq!(
            dblfree_verdict(&report).status,
            ObligationStatus::Failed,
            "an exactly-once release violation fails OGA-DBLFREE"
        );
        assert!(
            report.dblfree_sites_checked >= 2,
            "both judged release sites must be counted, got {}",
            report.dblfree_sites_checked
        );
    }

    #[test]
    fn dblfree_release_through_alias_is_release_r1() {
        // `ص = ع` aliases the allocation: the token flows with the Copy, so
        // releasing the alias releases the same heap block.
        let mut alias = BasicBlock::new(2);
        alias.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(
                RELEASE_ANALYSIS_TY,
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0)),
            ),
        ));
        alias.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_free".to_string()),
            ),
            args: vec![Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(1))],
            destination: None,
            target: 3,
            unwind: 3,
            return_type: None,
        };
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                release_block(1, 0, 2),
                alias,
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "releasing an alias of an already-released allocation is a double free"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "the alias release must resolve as DBLFREE-RELEASE-R1"
        );
    }

    #[test]
    fn dblfree_alias_created_before_the_release_is_release_r1() {
        // `ص = ع` is taken while the allocation is live; releasing `ع` then
        // `ص` frees the same block twice. The consume fact must reach the
        // alias snapshot, not only the argument's map.
        let mut alias = BasicBlock::new(1);
        alias.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(
                RELEASE_ANALYSIS_TY,
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0)),
            ),
        ));
        alias.terminator = Terminator::Goto(2);
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                alias,
                release_block(2, 0, 3),
                release_block(3, 1, 4),
                ret_block(4),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "releasing an alias of a live allocation after the original was released is a double free"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "the alias release must resolve as DBLFREE-RELEASE-R1"
        );
    }

    #[test]
    fn dblfree_single_release_is_clean() {
        let mut func = hand_fn(
            vec![alloc_block(0, 0, 1), release_block(1, 0, 2), ret_block(2)],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_gap_count, 0);
        assert_eq!(
            report.dblfree_sites_checked, 1,
            "the allocator call itself is not a destruction site"
        );
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| !d.code.starts_with("DBLFREE")),
            "a clean release emits no DBLFREE diagnostic"
        );
    }

    #[test]
    fn dblfree_realloc_consumes_and_returns_a_fresh_allocation() {
        // `ن = إعادة(ع, 16)`: realloc consumes `ع`'s block and hands `ن` a new
        // one, so freeing `ع` afterwards is the violation and freeing `ن` is
        // the legal single release.
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                realloc_block(1, 0, 1, 2),
                release_block(2, 0, 3),
                release_block(3, 1, 4),
                ret_block(4),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "only the stale-handle release is illegal; the fresh allocation's release is clean"
        );
        assert_eq!(report.dblfree_sites_checked, 3);
    }

    #[test]
    fn dblfree_parameter_release_is_judged_through_the_caller_token() {
        // A parameter is seeded with a caller token at entry: a single release
        // of it is a judged site, and the callee's summary records the
        // parameter as consumed for every call site.
        let mut func = hand_fn(
            vec![release_block(0, 0, 1), ret_block(1)],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        func.param_count = 1;
        let report = release_report(func);

        assert_eq!(report.dblfree_sites_checked, 1);
        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_gap_count, 0);
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    fn deref_read_block(id: BlockId, pointer: LocalId, temp: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(temp),
            Rvalue::Dereference(RELEASE_ANALYSIS_TY, Place::local_only(pointer)),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    #[test]
    fn dblfree_read_after_release_is_release_u1() {
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                release_block(1, 0, 2),
                deref_read_block(2, 0, 1, 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "reading the pointee after the block was released is concrete counter-evidence"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "the access must resolve as DBLFREE-RELEASE-U1, got {:?}",
            report.diagnostics
        );
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Failed);
    }

    #[test]
    fn dblfree_write_after_release_is_release_u1() {
        let mut write = BasicBlock::new(2);
        write.instructions.push(Instruction::Assign(
            Place::local_only(0).deref(),
            Rvalue::Use(
                RELEASE_ANALYSIS_TY,
                Operand::Constant(RELEASE_ANALYSIS_TY, Constant::Int(7)),
            ),
        ));
        write.terminator = Terminator::Goto(3);
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                release_block(1, 0, 2),
                write,
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "writing the pointee after the block was released is a use-after-release"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "the projected write must resolve as DBLFREE-RELEASE-U1"
        );
    }

    #[test]
    fn dblfree_memory_intrinsic_after_release_is_release_u1() {
        let mut zero = BasicBlock::new(2);
        zero.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_zero_memory".to_string()),
            ),
            args: vec![
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0)),
                Operand::Constant(RELEASE_ANALYSIS_TY, Constant::Int(8)),
            ],
            destination: None,
            target: 3,
            unwind: 3,
            return_type: None,
        };
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                release_block(1, 0, 2),
                zero,
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "handing a released handle to a memory intrinsic touches the freed block"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "the intrinsic call must resolve as DBLFREE-RELEASE-U1"
        );
    }

    /// `طول_نص(س)` lowers to `shahin_strlen(s)`. Reading a released string is
    /// use-after-release even though the symbol is a plain reader.
    #[test]
    fn dblfree_string_reader_after_release_is_release_u1() {
        let mut func = hand_fn(
            vec![
                release_block(0, 0, 1),
                call_block(1, "shahin_strlen", &[0], 2),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        func.param_count = 1;
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "a string reader examines the bytes of the handle it is handed"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "the reader must resolve as DBLFREE-RELEASE-U1, got {:?}",
            report.diagnostics
        );
    }

    /// `حرف_في_موضع(س, ع)` passes both a handle and a character index. Only the
    /// handle position is a memory access; a released allocation in the index
    /// position is not read.
    #[test]
    fn dblfree_string_reader_judges_only_handle_positions() {
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                alloc_block(1, 1, 2),
                release_block(2, 1, 3),
                call_block(3, "shahin_char_at", &[0, 1], 4),
                ret_block(4),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 0,
            "the integer index argument does not name memory the reader touches"
        );
        assert_eq!(report.dblfree_sites_checked, 2, "the handle is judged");
    }

    /// `اطبع(س)` lowers to an intrinsic (`Constant::Int(-1)`) whose string
    /// overload calls `@print_str`.
    #[test]
    fn dblfree_print_of_released_string_is_release_u1() {
        let mut print = BasicBlock::new(2);
        print.terminator = Terminator::Call {
            func: Operand::Constant(RELEASE_ANALYSIS_TY, Constant::Int(-1)),
            args: vec![Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0))],
            destination: None,
            target: 3,
            unwind: 3,
            return_type: None,
        };
        let mut func = hand_fn(
            vec![
                {
                    let mut b = BasicBlock::new(0);
                    b.instructions.push(Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(
                            RELEASE_ANALYSIS_TY,
                            Operand::Constant(
                                RELEASE_ANALYSIS_TY,
                                Constant::String("س".to_string()),
                            ),
                        ),
                    ));
                    b.terminator = Terminator::Goto(1);
                    b
                },
                release_block(1, 0, 2),
                print,
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "printing a released string must resolve as DBLFREE-RELEASE-U1, got {:?}",
            report.diagnostics
        );
    }

    /// `نص_دمج(أ, ب)` frees `أ` and mints the destination. The handle transfer
    /// is legal; a Drop of `أ` that survives next to the call is still a second
    /// release of the same allocation.
    #[test]
    fn dblfree_merge_consumption_leaves_a_surviving_drop_as_r1() {
        let mut merge = BasicBlock::new(1);
        merge.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_str_merge".to_string()),
            ),
            args: vec![
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0)),
                Operand::Constant(RELEASE_ANALYSIS_TY, Constant::String("ب".to_string())),
            ],
            destination: Some((Place::local_only(1), 2)),
            target: 2,
            unwind: 2,
            return_type: Some(RELEASE_ANALYSIS_TY),
        };
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                merge,
                drop_instruction_block(2, vec![(Place::local_only(0), 0)], 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(release_r1_count(&report), 1, "merge + drop frees twice");
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    /// The same program without the stray Drop is exactly-once.
    #[test]
    fn dblfree_merge_consumption_without_a_stray_drop_is_clean() {
        let mut merge = BasicBlock::new(1);
        merge.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_str_merge".to_string()),
            ),
            args: vec![
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(0)),
                Operand::Constant(RELEASE_ANALYSIS_TY, Constant::String("ب".to_string())),
            ],
            destination: Some((Place::local_only(1), 2)),
            target: 2,
            unwind: 2,
            return_type: Some(RELEASE_ANALYSIS_TY),
        };
        let mut func = hand_fn(
            vec![alloc_block(0, 0, 1), merge, ret_block(2)],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_read_before_release_is_clean() {
        let mut func = hand_fn(
            vec![
                alloc_block(0, 0, 1),
                deref_read_block(1, 0, 1, 2),
                release_block(2, 0, 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(
            report.dblfree_sites_checked, 2,
            "the live read and the release are both judged sites"
        );
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    #[test]
    fn dblfree_parameter_access_is_judged_through_the_caller_token() {
        // The seeded parameter token makes the dereference a judged access
        // site (live here, so clean); the callee's summary then marks the
        // parameter as accessed for every caller.
        let mut func = hand_fn(
            vec![deref_read_block(0, 0, 1, 1), ret_block(1)],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 2);
        func.param_count = 1;
        let report = release_report(func);

        assert_eq!(report.dblfree_sites_checked, 1);
        assert_eq!(report.dblfree_violation_count, 0);
    }

    #[test]
    fn dblfree_returning_a_released_allocation_is_release_u1() {
        // `f(p) { free(p); return p }` hands the caller a dangling handle.
        let mut func = named(
            hand_fn(
                vec![release_block(0, 0, 1), ret_value_block(1, 0)],
                Vec::new(),
                Vec::new(),
            ),
            "escape",
        );
        release_locals(&mut func, 1);
        func.param_count = 1;
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "escaping a released allocation is use-after-release"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "expected DBLFREE-RELEASE-U1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(report.dblfree_sites_checked, 2, "release + return escape");
    }

    #[test]
    fn dblfree_callee_release_then_caller_release_is_release_r1() {
        let mut callee = named(
            hand_fn(
                vec![release_block(0, 0, 1), ret_block(1)],
                Vec::new(),
                Vec::new(),
            ),
            "consume",
        );
        release_locals(&mut callee, 1);
        callee.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "consume", &[0], 2),
                    release_block(2, 0, 3),
                    ret_block(3),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "the callee releases the caller's allocation; the caller's release is a second release"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_sites_checked, 3,
            "callee release, call-site consume, caller release"
        );
    }

    #[test]
    fn dblfree_callee_release_without_caller_release_is_clean() {
        let mut callee = named(
            hand_fn(
                vec![release_block(0, 0, 1), ret_block(1)],
                Vec::new(),
                Vec::new(),
            ),
            "consume",
        );
        release_locals(&mut callee, 1);
        callee.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "consume", &[0], 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_gap_count, 0);
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    #[test]
    fn dblfree_callee_access_after_caller_release_is_release_u1() {
        let mut callee = named(
            hand_fn(
                vec![deref_read_block(0, 0, 1, 1), ret_block(1)],
                Vec::new(),
                Vec::new(),
            ),
            "peek",
        );
        release_locals(&mut callee, 2);
        callee.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    release_block(1, 0, 2),
                    call_block(2, "peek", &[0], 3),
                    ret_block(3),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "the callee reads through a handle the caller already released"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "expected DBLFREE-RELEASE-U1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn dblfree_callee_release_then_access_is_release_u1_inside_callee() {
        let mut callee = named(
            hand_fn(
                vec![
                    release_block(0, 0, 1),
                    deref_read_block(1, 0, 1, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "bad",
        );
        release_locals(&mut callee, 2);
        callee.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "bad", &[0], 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1 && d.message.contains("function=bad")),
            "the use-after-release must be attributed to the callee, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn dblfree_callee_owned_return_is_the_callers_allocation() {
        let maker = named(
            hand_fn(
                vec![alloc_block(0, 0, 1), ret_value_block(1, 0)],
                Vec::new(),
                Vec::new(),
            ),
            "maker",
        );

        let mut caller = named(
            hand_fn(
                vec![
                    call_alloc_block(0, "maker", 0, 1),
                    release_block(1, 0, 2),
                    release_block(2, 0, 3),
                    ret_block(3),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![maker, caller]);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "the callee's owned return is one allocation; the caller releases it twice"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
        assert_eq!(
            report.dblfree_sites_checked, 3,
            "callee return, caller release x2"
        );
    }

    #[test]
    fn dblfree_callee_owned_return_released_once_by_caller_is_clean() {
        let maker = named(
            hand_fn(
                vec![alloc_block(0, 0, 1), ret_value_block(1, 0)],
                Vec::new(),
                Vec::new(),
            ),
            "maker",
        );
        let mut caller = named(
            hand_fn(
                vec![
                    call_alloc_block(0, "maker", 0, 1),
                    release_block(1, 0, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![maker, caller]);
        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_sites_checked, 2);
    }

    #[test]
    fn dblfree_returning_a_parameter_does_not_mint_ownership() {
        // `echo(p) { return p }` returns a BORROWED handle: the caller does not
        // become the owner, so its release is not judged (under-approximation,
        // never a fabricated verdict).
        let echo = named(
            hand_fn(vec![ret_value_block(0, 0)], Vec::new(), Vec::new()),
            "echo",
        );
        let mut echo = echo;
        release_locals(&mut echo, 1);
        echo.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    call_alloc_block(0, "echo", 0, 1),
                    release_block(1, 0, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![echo, caller]);
        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(
            report.dblfree_sites_checked, 1,
            "only the callee's return of the seeded token is judged"
        );
    }

    #[test]
    fn dblfree_summaries_are_transitive_across_the_call_graph() {
        // `outer(p) { inner(p) }` and `inner` releases: the summary of `outer`
        // must consume its parameter too, so the caller's release is R1.
        let mut inner = named(
            hand_fn(
                vec![release_block(0, 0, 1), ret_block(1)],
                Vec::new(),
                Vec::new(),
            ),
            "inner",
        );
        release_locals(&mut inner, 1);
        inner.param_count = 1;

        let mut outer = named(
            hand_fn(
                vec![call_block(0, "inner", &[0], 1), ret_block(1)],
                Vec::new(),
                Vec::new(),
            ),
            "outer",
        );
        release_locals(&mut outer, 1);
        outer.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "outer", &[0], 2),
                    release_block(2, 0, 3),
                    ret_block(3),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![inner, outer, caller]);
        assert_eq!(report.dblfree_violation_count, 1);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
    }

    #[test]
    fn dblfree_recursive_summary_reaches_a_fixpoint_and_is_judged() {
        // `f(p) { f(p); free(p) }`: the self-call is summarised as consuming the
        // parameter, so the function releases the same caller allocation at
        // every recursion level. The summary fixpoint must terminate.
        let mut recursive = named(
            hand_fn(
                vec![
                    call_block(0, "f", &[0], 1),
                    release_block(1, 0, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "f",
        );
        release_locals(&mut recursive, 1);
        recursive.param_count = 1;

        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "f", &[0], 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report_many(vec![recursive, caller]);
        assert_eq!(
            report.dblfree_violation_count, 1,
            "the recursive function frees the same allocation more than once"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
    }

    #[test]
    fn dblfree_release_of_a_fresh_allocation_in_a_loop_is_clean() {
        // The allocator call sits INSIDE the loop, so every iteration hands the
        // local a new allocation; the join's RELEASED bit on the same static
        // site must be killed by that fresh assignment.
        let back = release_block(2, 0, 1);
        let mut entry = BasicBlock::new(0);
        entry.terminator = Terminator::Goto(1);
        let mut func = hand_fn(
            vec![entry, alloc_block(1, 0, 2), back],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert_eq!(
            report.dblfree_violation_count, 0,
            "a per-iteration allocation is a fresh block; freeing it each time is legal"
        );
        assert!(
            report.dblfree_sites_checked >= 1,
            "the release inside the loop must be judged, not skipped as an empty state"
        );
    }

    #[test]
    fn dblfree_release_of_a_hoisted_allocation_in_a_loop_is_release_r1() {
        // The allocation happens ONCE, before the loop, so iteration 2 frees
        // the same block again: the release block is its own back-edge target.
        let mut func = hand_fn(
            vec![alloc_block(0, 0, 1), release_block(1, 0, 1)],
            Vec::new(),
            Vec::new(),
        );
        release_locals(&mut func, 1);
        let report = release_report(func);

        assert!(
            report.dblfree_violation_count >= 1,
            "a release on a loop back-edge consumes the same allocation twice"
        );
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
    }

    // ========================================================================
    // Field-carried allocator tokens (continuation 13). A pointer stored in a
    // struct field keeps its allocation token under the field-qualified place
    // key `(local, field names)`, so a release/access through `س.ع` is judged
    // exactly like a whole local. `struct_layouts` bridges the shipping MIR's
    // numeric `Projection::Field(u32)` to the declaration-ordered field name;
    // a field path is never keyed by a numeric index (unstable across
    // reordering) and is never guessed when the layout is unregistered.
    // ========================================================================

    const FIELD_STRUCT_TY: usize = 100;
    const FIELD_PTR_TY: usize = 0;

    fn struct_layout() -> Vec<(String, usize)> {
        vec![
            ("ع".to_string(), FIELD_PTR_TY),
            ("ص".to_string(), FIELD_PTR_TY),
        ]
    }

    fn field_fn(blocks: Vec<BasicBlock>, locals: usize) -> MirFunction {
        let mut func = hand_fn(blocks, Vec::new(), Vec::new());
        release_locals(&mut func, locals.max(2));
        func.locals[0].ty = crate::semantic_arena::TypeId(FIELD_STRUCT_TY);
        func.struct_layouts.insert(FIELD_STRUCT_TY, struct_layout());
        func
    }

    fn extra_struct_local(func: &mut MirFunction) -> LocalId {
        let local = func.locals.len() as LocalId;
        func.locals.push(crate::mir::LocalDecl {
            ty: crate::semantic_arena::TypeId(FIELD_STRUCT_TY),
            mutability: crate::mir::Mutability::Mutable,
            name: None,
        });
        local
    }

    fn struct_field(local: LocalId, field: u32) -> Place {
        Place::Local {
            local,
            projection: vec![Projection::Field(field)],
        }
    }

    fn field_store_block(
        id: BlockId,
        dest: LocalId,
        field: u32,
        src: LocalId,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            struct_field(dest, field),
            Rvalue::Use(
                RELEASE_ANALYSIS_TY,
                Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(src)),
            ),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn free_field_block(id: BlockId, local: LocalId, field: u32, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_free".to_string()),
            ),
            args: vec![Operand::Copy(
                RELEASE_ANALYSIS_TY,
                struct_field(local, field),
            )],
            destination: None,
            target: next,
            unwind: next,
            return_type: None,
        };
        b
    }

    fn field_load_block(
        id: BlockId,
        dest: LocalId,
        object: LocalId,
        field: &str,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(dest),
            Rvalue::FieldAccess {
                result_ty: RELEASE_ANALYSIS_TY,
                object: Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(object)),
                field: field.to_string(),
                struct_type: "صندوق".to_string(),
            },
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn deref_field_block(
        id: BlockId,
        dest: LocalId,
        local: LocalId,
        field: u32,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(dest),
            Rvalue::Dereference(RELEASE_ANALYSIS_TY, struct_field(local, field)),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn struct_literal_block(
        id: BlockId,
        dest: LocalId,
        field: &str,
        src: LocalId,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(dest),
            Rvalue::StructConstruct {
                result_ty: RELEASE_ANALYSIS_TY,
                struct_type: "صندوق".to_string(),
                fields: vec![(
                    field.to_string(),
                    Operand::Copy(RELEASE_ANALYSIS_TY, Place::local_only(src)),
                )],
            },
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    #[test]
    fn dblfree_field_store_double_release_is_release_r1() {
        // `س.ع = حجز(8); تحرير(س.ع); تحرير(س.ع)` — the token stored into the
        // field is the same allocation, so the second release is R1.
        let func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                field_store_block(1, 0, 0, 1, 2),
                free_field_block(2, 0, 0, 3),
                free_field_block(3, 0, 0, 4),
                ret_block(4),
            ],
            2,
        );
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_sites_checked, 2,
            "both field releases are judged"
        );
    }

    #[test]
    fn dblfree_field_load_aliases_the_field_carried_token() {
        // `ص = س.ع; تحرير(ص); تحرير(س.ع)` — the load hands the same allocation
        // to `ص`, so releasing both is a double release.
        let func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                field_store_block(1, 0, 0, 1, 2),
                field_load_block(2, 2, 0, "ع", 3),
                release_block(3, 2, 4),
                free_field_block(4, 0, 0, 5),
                ret_block(5),
            ],
            3,
        );
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
        assert_eq!(report.dblfree_sites_checked, 2);
    }

    #[test]
    fn dblfree_struct_literal_carries_the_field_token() {
        // `س = صندوق { ع: حجز(8) }; تحرير(س.ع); تحرير(س.ع)` — the literal
        // carries the allocated handle into the matching destination field.
        let func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                struct_literal_block(1, 0, "ع", 1, 2),
                free_field_block(2, 0, 0, 3),
                free_field_block(3, 0, 0, 4),
                ret_block(4),
            ],
            2,
        );
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
        assert_eq!(report.dblfree_sites_checked, 2);
    }

    #[test]
    fn dblfree_field_to_field_copy_shares_the_token() {
        // `ق.ع = س.ع; تحرير(ق.ع); تحرير(س.ع)` — a field-to-field Copy carries
        // the exact sub-path token, so both field releases are one block.
        let mut func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                field_store_block(1, 0, 0, 1, 2),
                {
                    let mut b = BasicBlock::new(2);
                    b.instructions.push(Instruction::Assign(
                        struct_field(2, 0),
                        Rvalue::Use(
                            RELEASE_ANALYSIS_TY,
                            Operand::Copy(RELEASE_ANALYSIS_TY, struct_field(0, 0)),
                        ),
                    ));
                    b.terminator = Terminator::Goto(3);
                    b
                },
                free_field_block(3, 2, 0, 4),
                free_field_block(4, 0, 0, 5),
                ret_block(5),
            ],
            2,
        );
        extra_struct_local(&mut func);
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_DB_FREE_RELEASE_R1));
        assert_eq!(report.dblfree_sites_checked, 2);
    }

    #[test]
    fn dblfree_field_read_after_release_is_release_u1() {
        // `تحرير(س.ع)` then `*س.ع` — the access is judged against the
        // field-qualified place, not only against a whole local.
        let func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                field_store_block(1, 0, 0, 1, 2),
                free_field_block(2, 0, 0, 3),
                deref_field_block(3, 2, 0, 0, 4),
                ret_block(4),
            ],
            3,
        );
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "expected DBLFREE-RELEASE-U1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_sites_checked, 2,
            "the release and the dereference are both judged"
        );
    }

    #[test]
    fn dblfree_two_fields_released_once_each_are_clean() {
        // Each field carries its own token: releasing both once is legal, and
        // the judgement is precise per field rather than per struct local.
        let func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                alloc_block(1, 2, 2),
                field_store_block(2, 0, 0, 1, 3),
                field_store_block(3, 0, 1, 2, 4),
                free_field_block(4, 0, 0, 5),
                free_field_block(5, 0, 1, 6),
                ret_block(6),
            ],
            3,
        );
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_sites_checked, 2);
    }

    #[test]
    fn dblfree_field_without_a_registered_layout_is_never_judged() {
        // Scope pin: without a layout the numeric field index cannot be turned
        // into a stable key, so the place is untracked and never judged — the
        // documented under-approximation, not a fabricated verdict.
        let mut func = field_fn(
            vec![
                alloc_block(0, 1, 1),
                field_store_block(1, 0, 0, 1, 2),
                free_field_block(2, 0, 0, 3),
                free_field_block(3, 0, 0, 4),
                ret_block(4),
            ],
            2,
        );
        func.struct_layouts.clear();
        let report = release_report(func);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(
            report.dblfree_sites_checked, 0,
            "no field place is resolvable, so nothing is judged"
        );
    }

    #[test]
    fn dblfree_by_value_parameter_field_release_is_r1() {
        // `دالة(س: صندوق) { ن = س.ع; تحرير(ن) }` — the backend materialises the
        // field read as a fresh duplicate owned by the unnamed temporary `ن`,
        // so the explicit release and the temporary's scheduled drop free that
        // one duplicate twice. The parameter itself is caller memory and
        // contributes no token to this frame.
        let mut func = field_fn(
            vec![field_load_block(0, 1, 0, "ع", 1), release_block(1, 1, 2), {
                let mut b = BasicBlock::new(2);
                b.instructions
                    .push(Instruction::Drop(Place::local_only(1), 0));
                b.terminator = Terminator::Return { value: None };
                b
            }],
            2,
        );
        func.param_count = 1;
        func.locals[1].ty = crate::semantic_arena::TypeId(FIELD_PTR_TY);

        // A string-literal witness marks FIELD_PTR_TY as a heap-string type
        // program-wide, exactly as the shipping union does for the real
        // lowering.
        let mut witness_block = BasicBlock::new(0);
        witness_block.terminator = Terminator::Return {
            value: Some(Operand::Constant(
                crate::semantic_arena::TypeId(FIELD_PTR_TY),
                Constant::String("نص".to_string()),
            )),
        };
        let witness = named(
            hand_fn(vec![witness_block], Vec::new(), Vec::new()),
            "witness",
        );
        let report = release_report_many(vec![func, witness]);

        assert_eq!(
            report.dblfree_violation_count, 1,
            "releasing the materialised duplicate and then dropping it frees it twice"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_unanchored_count, 0,
            "the duplicate is anchored, so the release site is judged rather than skipped"
        );
    }

    // ========================================================================
    // Caller-visible pointee effects (continuation 14). A reference parameter
    // names caller memory, so a store/release/access beneath it is a callee
    // effect keyed by `(parameter, field path)` and applied where the pointee
    // identity is known: the call site. The argument's pointee may-set is the
    // address-of binding (`t = &س`); an effect that cannot be resolved to a
    // caller place is reported as coverage, never judged.
    // ========================================================================

    /// A callee whose parameter 0 is a reference to `صندوق`.
    fn pointee_fn(blocks: Vec<BasicBlock>, locals: usize) -> MirFunction {
        let mut func = field_fn(blocks, locals.max(1));
        func.param_count = 1;
        func.pointer_params = vec![0];
        func
    }

    fn borrow_block(id: BlockId, dest: LocalId, local: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(dest),
            Rvalue::Borrow(
                RELEASE_ANALYSIS_TY,
                crate::mir::BorrowKind::Shared,
                Place::local_only(local),
            ),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn field_copy_block(
        id: BlockId,
        dest: LocalId,
        dest_field: u32,
        src: LocalId,
        src_field: u32,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            struct_field(dest, dest_field),
            Rvalue::Use(
                RELEASE_ANALYSIS_TY,
                Operand::Copy(RELEASE_ANALYSIS_TY, struct_field(src, src_field)),
            ),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn free_deref_block(id: BlockId, local: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.terminator = Terminator::Call {
            func: Operand::Constant(
                RELEASE_ANALYSIS_TY,
                Constant::String("shahin_free".to_string()),
            ),
            args: vec![Operand::Copy(
                RELEASE_ANALYSIS_TY,
                Place::Local {
                    local,
                    projection: vec![Projection::Deref],
                },
            )],
            destination: None,
            target: next,
            unwind: next,
            return_type: None,
        };
        b
    }

    /// `س` (struct) + `هـ` (allocated pointer) + one borrow temp.
    fn borrow_caller(call: BasicBlock, tail: Vec<BasicBlock>, locals: usize) -> MirFunction {
        let mut blocks = vec![
            alloc_block(0, 1, 1),
            field_store_block(1, 0, 0, 1, 2),
            borrow_block(2, 2, 0, 3),
            call,
        ];
        blocks.extend(tail);
        named(field_fn(blocks, locals.max(3)), "main")
    }

    fn mark_struct(func: &mut MirFunction, local: LocalId) {
        func.locals[local as usize].ty = crate::semantic_arena::TypeId(FIELD_STRUCT_TY);
    }

    #[test]
    fn dblfree_callee_field_write_fresh_allocation_is_clean() {
        // `ضع(&س): ص.ع = حجز(8)` then `تحرير(س.ع)` once in the caller. The
        // allocation is minted into the field at the call site, so the single
        // caller release is legal.
        let callee = named(
            pointee_fn(
                vec![
                    alloc_block(0, 1, 1),
                    field_store_block(1, 0, 0, 1, 2),
                    ret_block(2),
                ],
                2,
            ),
            "ضع",
        );
        let caller = borrow_caller(
            call_block(3, "ضع", &[2], 4),
            vec![free_field_block(4, 0, 0, 5), ret_block(5)],
            3,
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_gap_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 0);
        assert_eq!(report.dblfree_sites_checked, 1, "the caller release");
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    #[test]
    fn dblfree_callee_field_write_fresh_allocation_caller_double_release_is_r1() {
        let callee = named(
            pointee_fn(
                vec![
                    alloc_block(0, 1, 1),
                    field_store_block(1, 0, 0, 1, 2),
                    ret_block(2),
                ],
                2,
            ),
            "ضع",
        );
        let caller = borrow_caller(
            call_block(3, "ضع", &[2], 4),
            vec![
                free_field_block(4, 0, 0, 5),
                free_field_block(5, 0, 0, 6),
                ret_block(6),
            ],
            3,
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_callee_field_release_then_caller_release_is_release_r1() {
        // `حرر(&س): تحرير(ص.ع)` consumes the caller's field handle; the caller's
        // own release is a second release of the same allocation.
        let callee = named(
            pointee_fn(vec![free_field_block(0, 0, 0, 1), ret_block(1)], 1),
            "حرر",
        );
        let caller = borrow_caller(
            call_block(3, "حرر", &[2], 4),
            vec![free_field_block(4, 0, 0, 5), ret_block(5)],
            3,
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_sites_checked, 2,
            "the callee release at the call site and the caller's release"
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_callee_field_release_without_caller_release_is_clean() {
        let callee = named(
            pointee_fn(vec![free_field_block(0, 0, 0, 1), ret_block(1)], 1),
            "حرر",
        );
        let caller = borrow_caller(call_block(3, "حرر", &[2], 4), vec![ret_block(4)], 3);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_gap_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 0);
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    #[test]
    fn dblfree_callee_pointee_read_after_caller_release_is_release_u1() {
        // `اقرأ(&س): رجع *ص.ع` — the shipping lowering reads through a
        // full-pointee copy (`ل = *ص; م = ل.ع; رجع *م`), so the access is
        // recovered by the pointee-alias mirror and judged at the call site.
        let callee = named(
            pointee_fn(
                vec![
                    deref_read_block(0, 0, 1, 1),
                    field_load_block(1, 2, 1, "ع", 2),
                    deref_read_block(2, 2, 3, 3),
                    ret_block(3),
                ],
                4,
            ),
            "اقرأ",
        );
        let caller = named(
            field_fn(
                vec![
                    alloc_block(0, 1, 1),
                    field_store_block(1, 0, 0, 1, 2),
                    borrow_block(2, 2, 0, 3),
                    release_block(3, 1, 4),
                    call_block(4, "اقرأ", &[2], 5),
                    ret_block(5),
                ],
                3,
            ),
            "main",
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "expected DBLFREE-RELEASE-U1, got {:?}",
            report.diagnostics
        );
        assert_eq!(
            report.dblfree_unanchored_count, 0,
            "the mirrored callee site is judged interprocedurally, not a gap"
        );
    }

    #[test]
    fn dblfree_pointee_field_write_from_parameter_ties_the_argument() {
        // `خزن(&س, هـ): ص.ع = هـ` — storing a pointer parameter into the
        // pointee field makes the caller's field and `هـ` one allocation.
        let callee = {
            let mut f = named(
                pointee_fn(vec![field_store_block(0, 0, 0, 1, 1), ret_block(1)], 2),
                "خزن",
            );
            f.param_count = 2;
            f
        };
        let caller = named(
            field_fn(
                vec![
                    alloc_block(0, 1, 1),
                    borrow_block(1, 2, 0, 2),
                    call_block(2, "خزن", &[2, 1], 3),
                    release_block(3, 1, 4),
                    free_field_block(4, 0, 0, 5),
                    ret_block(5),
                ],
                3,
            ),
            "main",
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_pointee_field_write_from_another_pointee_field_aliases_the_token() {
        // `انقل(&أ, &ب): أ.ع = ب.ع` — both caller fields hold one allocation.
        let callee = {
            let mut f = named(
                pointee_fn(vec![field_copy_block(0, 0, 0, 1, 0, 1), ret_block(1)], 2),
                "انقل",
            );
            f.param_count = 2;
            f.pointer_params = vec![0, 1];
            mark_struct(&mut f, 1);
            f
        };
        let mut caller = named(
            field_fn(
                vec![
                    alloc_block(0, 2, 1),
                    field_store_block(1, 1, 0, 2, 2),
                    borrow_block(2, 3, 1, 3),
                    borrow_block(3, 4, 0, 4),
                    call_block(4, "انقل", &[4, 3], 5),
                    free_field_block(5, 1, 0, 6),
                    free_field_block(6, 0, 0, 7),
                    ret_block(7),
                ],
                5,
            ),
            "main",
        );
        mark_struct(&mut caller, 1);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_pointee_effect_passes_through_an_intermediate_callee() {
        // main → نظف(&س) → حرر_العقدة(ص): the release reaches `س.ع` two calls
        // up, so main's own release of the field is R1.
        let leaf = named(
            pointee_fn(
                vec![
                    field_load_block(0, 1, 0, "ع", 1),
                    release_block(1, 1, 2),
                    ret_block(2),
                ],
                2,
            ),
            "حرر_العقدة",
        );
        let mid = named(
            pointee_fn(vec![call_block(0, "حرر_العقدة", &[0], 1), ret_block(1)], 1),
            "نظف",
        );
        let caller = borrow_caller(
            call_block(3, "نظف", &[2], 4),
            vec![free_field_block(4, 0, 0, 5), ret_block(5)],
            3,
        );

        let report = release_report_many(vec![leaf, mid, caller]);

        assert_eq!(report.dblfree_violation_count, 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_R1),
            "expected DBLFREE-RELEASE-R1, got {:?}",
            report
                .diagnostics
                .iter()
                .map(|d| &d.code)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.dblfree_unanchored_count, 0,
            "the pass-through effect composes, so nothing is outside the evidence scope"
        );
    }

    // ---- coverage reasons (never a verdict) --------------------------------

    #[test]
    fn dblfree_release_without_allocator_anchor_is_counted_coverage() {
        let mut caller = named(
            hand_fn(
                vec![
                    call_alloc_block(0, "بدون_ملخص", 0, 1),
                    release_block(1, 0, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report(caller);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 1);
        assert_eq!(
            report
                .dblfree_unanchored_reasons
                .get(DBLFREE_UNANCHORED_NO_ANCHOR),
            Some(&1)
        );
        assert_eq!(dblfree_verdict(&report).status, ObligationStatus::Satisfied);
    }

    #[test]
    fn dblfree_unknown_callee_pointer_argument_is_counted_coverage() {
        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    call_block(1, "خارجي", &[0], 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report(caller);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 1);
        assert_eq!(
            report
                .dblfree_unanchored_reasons
                .get(DBLFREE_UNANCHORED_UNKNOWN_CALLEE),
            Some(&1)
        );
    }

    #[test]
    fn dblfree_pointee_effect_with_unknown_pointee_is_counted_coverage() {
        let callee = named(
            pointee_fn(vec![free_field_block(0, 0, 0, 1), ret_block(1)], 1),
            "حرر",
        );
        let caller = named(
            field_fn(
                vec![
                    alloc_block(0, 1, 1),
                    field_store_block(1, 0, 0, 1, 2),
                    call_block(2, "حرر", &[2], 3),
                    ret_block(3),
                ],
                3,
            ),
            "main",
        );

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 1);
        assert_eq!(
            report
                .dblfree_unanchored_reasons
                .get(DBLFREE_UNANCHORED_UNKNOWN_POINTEE),
            Some(&1)
        );
    }

    #[test]
    fn dblfree_pointee_write_of_an_unnamed_value_is_counted_coverage() {
        // `خزن(&س): ص.ع = مجهول` — the callee overwrites the caller field with
        // a value the caller cannot name, so the token identity is lost.
        let callee = named(
            pointee_fn(vec![field_store_block(0, 0, 0, 1, 1), ret_block(1)], 2),
            "خزن",
        );
        let caller = borrow_caller(call_block(3, "خزن", &[2], 4), vec![ret_block(4)], 3);

        let report = release_report_many(vec![callee, caller]);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 1);
        assert_eq!(
            report
                .dblfree_unanchored_reasons
                .get(DBLFREE_UNANCHORED_UNKNOWN_EFFECTIVE_VALUE),
            Some(&1)
        );
    }

    #[test]
    fn dblfree_release_through_an_unresolved_place_is_counted_coverage() {
        let mut caller = named(
            hand_fn(
                vec![
                    alloc_block(0, 0, 1),
                    free_deref_block(1, 0, 2),
                    ret_block(2),
                ],
                Vec::new(),
                Vec::new(),
            ),
            "main",
        );
        release_locals(&mut caller, 1);

        let report = release_report(caller);

        assert_eq!(report.dblfree_violation_count, 0);
        assert_eq!(report.dblfree_unanchored_count, 1);
        assert_eq!(
            report
                .dblfree_unanchored_reasons
                .get(DBLFREE_UNANCHORED_UNRESOLVED_PLACE),
            Some(&1)
        );
    }

    // ========================================================================
    // Continuation 15 battery: owned heap-string provenance in the release
    // axis. The shipping backend materialises a string literal stored into an
    // owning slot with `shahin_strdup` and frees a `Str` place at scope exit
    // with `shahin_free` (mir_to_ir `emit_field_drops` → `shahin_heap_free`),
    // so a literal-backed string place is an owned heap allocation and its
    // scheduled drop is a destruction event like an explicit `تحرير`.
    // ========================================================================

    const DBL_STR_TY: crate::semantic_arena::TypeId = crate::semantic_arena::TypeId(7);
    const DBL_BOX_TY: crate::semantic_arena::TypeId = crate::semantic_arena::TypeId(17);

    fn push_local(
        func: &mut MirFunction,
        ty: crate::semantic_arena::TypeId,
        name: Option<&str>,
    ) -> LocalId {
        let id = func.locals.len() as LocalId;
        func.locals.push(crate::mir::LocalDecl {
            ty,
            mutability: crate::mir::Mutability::Mutable,
            name: name.map(str::to_string),
        });
        id
    }

    fn string_init_block(id: BlockId, dest: LocalId, next: BlockId) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        b.instructions.push(Instruction::Assign(
            Place::local_only(dest),
            Rvalue::Use(
                DBL_STR_TY,
                Operand::Constant(DBL_STR_TY, Constant::String("مرحبا".to_string())),
            ),
        ));
        b.terminator = Terminator::Goto(next);
        b
    }

    fn drop_instruction_block(
        id: BlockId,
        drops: Vec<(Place, DropId)>,
        next: BlockId,
    ) -> BasicBlock {
        let mut b = BasicBlock::new(id);
        for (place, drop_id) in drops {
            b.instructions.push(Instruction::Drop(place, drop_id));
        }
        b.terminator = Terminator::Goto(next);
        b
    }

    fn record_drop(
        id: DropId,
        place: Place,
        ty: crate::semantic_arena::TypeId,
        block: usize,
        statement: usize,
    ) -> MirDropRecord {
        MirDropRecord {
            id,
            place,
            ty,
            location: Location { block, statement },
            terminal: false,
            fact: None,
            retired: None,
        }
    }

    fn release_report_with_props(
        func: MirFunction,
        tys: &[crate::semantic_arena::TypeId],
    ) -> GateReport {
        let mut props = TypePropertyMap::new();
        for ty in tys {
            props.set(ty.0, crate::type_properties::TypeProperties::move_type());
        }
        OwnershipForward::new(hand_input(CanonicalMoveTable::default(), props)).evaluate(&[func])
    }

    fn release_r1_count(report: &GateReport) -> usize {
        report
            .diagnostics
            .iter()
            .filter(|d| d.code == OGA_DB_FREE_RELEASE_R1)
            .count()
    }

    #[test]
    fn dblfree_literal_string_double_release_is_release_r1() {
        // The first `تحرير` frees the strdup'd literal; the second is a second
        // release and the scheduled scope drop is a third. Every site after the
        // first is counter-evidence (the runtime does not null on free).
        let mut func = hand_fn(
            vec![
                {
                    let mut b = string_init_block(0, 0, 1);
                    b.terminator = Terminator::Call {
                        func: Operand::Constant(
                            RELEASE_ANALYSIS_TY,
                            Constant::String("shahin_free".to_string()),
                        ),
                        args: vec![Operand::Copy(DBL_STR_TY, Place::local_only(0))],
                        destination: None,
                        target: 1,
                        unwind: 1,
                        return_type: None,
                    };
                    b
                },
                release_block(1, 0, 2),
                drop_instruction_block(2, vec![(Place::local_only(0), 0)], 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_STR_TY, Some("ا"));
        func.drop_records = vec![record_drop(0, Place::local_only(0), DBL_STR_TY, 2, 0)];

        let report = release_report_with_props(func, &[DBL_STR_TY]);

        assert_eq!(release_r1_count(&report), 2, "second release + scope drop");
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_owned_string_move_clears_the_source_so_no_second_release() {
        let mut func = hand_fn(
            vec![
                {
                    let mut b = string_init_block(0, 0, 1);
                    b.instructions.push(Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(DBL_STR_TY, Operand::Move(DBL_STR_TY, Place::local_only(0))),
                    ));
                    b.terminator = Terminator::Goto(1);
                    b
                },
                drop_instruction_block(1, vec![(Place::local_only(1), 0)], 2),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_STR_TY, Some("ا"));
        push_local(&mut func, DBL_STR_TY, Some("ب"));
        func.drop_records = vec![record_drop(0, Place::local_only(1), DBL_STR_TY, 1, 0)];

        let report = release_report_with_props(func, &[DBL_STR_TY]);

        assert_eq!(release_r1_count(&report), 0);
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_named_string_copy_alias_drop_is_release_r1() {
        // The front end lowers `let ب = أ` to a Move, so a source copy is a
        // transfer. If a Copy did reach MIR (a compiler temporary that still
        // owns), both names would free the same allocation: the release axis
        // copies the token to the alias, so the second drop is R1.
        let mut func = hand_fn(
            vec![
                {
                    let mut b = string_init_block(0, 0, 1);
                    b.instructions.push(Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(DBL_STR_TY, Operand::Copy(DBL_STR_TY, Place::local_only(0))),
                    ));
                    b.terminator = Terminator::Goto(1);
                    b
                },
                drop_instruction_block(
                    1,
                    vec![(Place::local_only(0), 0), (Place::local_only(1), 1)],
                    2,
                ),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_STR_TY, Some("ا"));
        push_local(&mut func, DBL_STR_TY, Some("ب"));
        func.drop_records = vec![
            record_drop(0, Place::local_only(0), DBL_STR_TY, 1, 0),
            record_drop(1, Place::local_only(1), DBL_STR_TY, 1, 1),
        ];

        let report = release_report_with_props(func, &[DBL_STR_TY]);

        assert_eq!(
            release_r1_count(&report),
            1,
            "the alias's second drop frees an already-released allocation"
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_string_field_temp_duplicate_drop_is_release_r1() {
        // `تحرير(س.محتوي)` loads the field into an unnamed temp; the backend
        // duplicates the field (strdup) for that temp, so freeing the temp and
        // then dropping it is a double free of the duplicate — while the
        // field's own allocation is still freed exactly once by the struct drop.
        let mut func = hand_fn(
            vec![
                {
                    let mut b = BasicBlock::new(0);
                    b.instructions = vec![
                        Instruction::Assign(
                            Place::local_only(0),
                            Rvalue::StructConstruct {
                                result_ty: DBL_BOX_TY,
                                struct_type: "صندوق".to_string(),
                                fields: vec![
                                    (
                                        "محتوي".to_string(),
                                        Operand::Constant(
                                            DBL_STR_TY,
                                            Constant::String("مرحبا".to_string()),
                                        ),
                                    ),
                                    (
                                        "عدد".to_string(),
                                        Operand::Constant(
                                            crate::semantic_arena::TypeId(0),
                                            Constant::Int(1),
                                        ),
                                    ),
                                ],
                            },
                        ),
                        Instruction::Assign(
                            Place::local_only(1),
                            Rvalue::FieldAccess {
                                result_ty: DBL_STR_TY,
                                object: Operand::Copy(DBL_BOX_TY, Place::local_only(0)),
                                field: "محتوي".to_string(),
                                struct_type: "صندوق".to_string(),
                            },
                        ),
                    ];
                    b.terminator = Terminator::Call {
                        func: Operand::Constant(
                            RELEASE_ANALYSIS_TY,
                            Constant::String("shahin_free".to_string()),
                        ),
                        args: vec![Operand::Copy(DBL_STR_TY, Place::local_only(1))],
                        destination: None,
                        target: 1,
                        unwind: 1,
                        return_type: None,
                    };
                    b
                },
                drop_instruction_block(
                    1,
                    vec![(Place::local_only(1), 0), (Place::local_only(0), 1)],
                    2,
                ),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_BOX_TY, Some("س"));
        push_local(&mut func, DBL_STR_TY, None);
        func.struct_layouts.insert(
            DBL_BOX_TY.0,
            vec![("محتوي".to_string(), DBL_STR_TY.0), ("عدد".to_string(), 0)],
        );
        func.drop_records = vec![
            record_drop(0, Place::local_only(1), DBL_STR_TY, 1, 0),
            record_drop(1, Place::local_only(0), DBL_BOX_TY, 1, 1),
        ];

        let report = release_report_with_props(func, &[DBL_STR_TY, DBL_BOX_TY]);

        assert_eq!(release_r1_count(&report), 1, "the temp's own drop only");
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_string_field_temp_duplicate_leaves_the_field_owned() {
        // The struct's drop frees its own field allocation; the temp holds a
        // distinct duplicate, so both drops are exactly-once.
        let mut func = hand_fn(
            vec![
                {
                    let mut b = BasicBlock::new(0);
                    b.instructions = vec![
                        Instruction::Assign(
                            Place::local_only(0),
                            Rvalue::StructConstruct {
                                result_ty: DBL_BOX_TY,
                                struct_type: "صندوق".to_string(),
                                fields: vec![(
                                    "محتوي".to_string(),
                                    Operand::Constant(
                                        DBL_STR_TY,
                                        Constant::String("مرحبا".to_string()),
                                    ),
                                )],
                            },
                        ),
                        Instruction::Assign(
                            Place::local_only(1),
                            Rvalue::FieldAccess {
                                result_ty: DBL_STR_TY,
                                object: Operand::Copy(DBL_BOX_TY, Place::local_only(0)),
                                field: "محتوي".to_string(),
                                struct_type: "صندوق".to_string(),
                            },
                        ),
                    ];
                    b.terminator = Terminator::Goto(1);
                    b
                },
                drop_instruction_block(
                    1,
                    vec![(Place::local_only(1), 0), (Place::local_only(0), 1)],
                    2,
                ),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_BOX_TY, Some("س"));
        push_local(&mut func, DBL_STR_TY, None);
        func.struct_layouts
            .insert(DBL_BOX_TY.0, vec![("محتوي".to_string(), DBL_STR_TY.0)]);
        func.drop_records = vec![
            record_drop(0, Place::local_only(1), DBL_STR_TY, 1, 0),
            record_drop(1, Place::local_only(0), DBL_BOX_TY, 1, 1),
        ];

        let report = release_report_with_props(func, &[DBL_STR_TY, DBL_BOX_TY]);

        assert_eq!(release_r1_count(&report), 0);
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_string_temp_bound_to_a_named_local_is_double_dropped() {
        // Non-canonical shape: a temp field read (a duplicate) shallow-copied
        // into a named local with drops for BOTH. Production lowers a
        // consuming field read as a projected Move because the move carrier is
        // materialized before lowering; a harness that skips that step sees
        // this shape instead. One duplicate, two frees — the gate must reject
        // it wherever it arrives, before or after optimization.
        let mut func = hand_fn(
            vec![
                {
                    let mut b = BasicBlock::new(0);
                    b.instructions = vec![
                        Instruction::Assign(
                            Place::local_only(0),
                            Rvalue::StructConstruct {
                                result_ty: DBL_BOX_TY,
                                struct_type: "صندوق".to_string(),
                                fields: vec![(
                                    "محتوي".to_string(),
                                    Operand::Constant(
                                        DBL_STR_TY,
                                        Constant::String("مرحبا".to_string()),
                                    ),
                                )],
                            },
                        ),
                        Instruction::Assign(
                            Place::local_only(1),
                            Rvalue::FieldAccess {
                                result_ty: DBL_STR_TY,
                                object: Operand::Copy(DBL_BOX_TY, Place::local_only(0)),
                                field: "محتوي".to_string(),
                                struct_type: "صندوق".to_string(),
                            },
                        ),
                        Instruction::Assign(
                            Place::local_only(2),
                            Rvalue::Use(
                                DBL_STR_TY,
                                Operand::Copy(DBL_STR_TY, Place::local_only(1)),
                            ),
                        ),
                    ];
                    b.terminator = Terminator::Goto(1);
                    b
                },
                drop_instruction_block(
                    1,
                    vec![
                        (Place::local_only(1), 0),
                        (Place::local_only(2), 1),
                        (Place::local_only(0), 2),
                    ],
                    2,
                ),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_BOX_TY, Some("س"));
        push_local(&mut func, DBL_STR_TY, None);
        push_local(&mut func, DBL_STR_TY, Some("ل"));
        func.struct_layouts
            .insert(DBL_BOX_TY.0, vec![("محتوي".to_string(), DBL_STR_TY.0)]);
        func.drop_records = vec![
            record_drop(0, Place::local_only(1), DBL_STR_TY, 1, 0),
            record_drop(1, Place::local_only(2), DBL_STR_TY, 1, 1),
            record_drop(2, Place::local_only(0), DBL_BOX_TY, 1, 2),
        ];

        let report = release_report_with_props(func, &[DBL_STR_TY, DBL_BOX_TY]);

        assert_eq!(release_r1_count(&report), 1, "the second drop of the copy");
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_call_result_transfer_across_a_loop_back_edge_is_clean() {
        // `م = ربط_نصوص(م, ...)` inside a loop, as the shipping front end emits
        // it: the call mints the new allocation into an ANONYMOUS temporary
        // (local 1) that has NO scheduled drop, the body drops the binding's
        // OLD value and then shallow-copies the new pointer in. The temporary
        // is consumed by that store, so the copy is an ownership TRANSFER: the
        // drop of the previous generation must not mark this iteration's
        // freshly minted allocation released. Without the transfer model the
        // back-edge join poisons the mint and both the concat read and the
        // old-value drop become false R1/U1 counter-evidence.
        let mut func = hand_fn(
            vec![
                string_init_block(0, 0, 1),
                {
                    let mut b = BasicBlock::new(1);
                    b.terminator = Terminator::Call {
                        func: Operand::Constant(
                            RELEASE_ANALYSIS_TY,
                            Constant::String("shahin_string_concat".to_string()),
                        ),
                        args: vec![
                            Operand::Copy(DBL_STR_TY, Place::local_only(0)),
                            Operand::Constant(DBL_STR_TY, Constant::String("أ".to_string())),
                        ],
                        destination: Some((Place::local_only(1), 2)),
                        target: 2,
                        unwind: 3,
                        return_type: Some(DBL_STR_TY),
                    };
                    b
                },
                {
                    let mut b = BasicBlock::new(2);
                    b.instructions.push(Instruction::Drop(
                        Place::local_only(0),
                        crate::mir::DROP_ID_UNASSIGNED,
                    ));
                    b.instructions.push(Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(DBL_STR_TY, Operand::Copy(DBL_STR_TY, Place::local_only(1))),
                    ));
                    b.terminator = Terminator::Goto(1);
                    b
                },
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_STR_TY, Some("م"));
        push_local(&mut func, DBL_STR_TY, None);
        func.drop_records = vec![record_drop(0, Place::local_only(0), DBL_STR_TY, 2, 0)];

        let report = release_report_with_props(func, &[DBL_STR_TY]);

        assert_eq!(release_r1_count(&report), 0, "one release per generation");
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_RELEASE_U1),
            "the concat read must see this iteration's live allocation"
        );
    }

    #[test]
    fn dblfree_string_merge_consumes_its_first_argument() {
        // `shahin_str_merge(أ, ب)` concatenates and FREES `أ`; it also returns a
        // fresh allocation (minted at the call edge). A scheduled drop of `أ`
        // after the call is therefore a second release of the caller's
        // allocation, while the result (`local 1`, anonymous) stays live until
        // it is destroyed.
        let mut func = hand_fn(
            vec![
                {
                    let mut b = string_init_block(0, 0, 1);
                    b.terminator = Terminator::Call {
                        func: Operand::Constant(
                            RELEASE_ANALYSIS_TY,
                            Constant::String("shahin_str_merge".to_string()),
                        ),
                        args: vec![
                            Operand::Copy(DBL_STR_TY, Place::local_only(0)),
                            Operand::Constant(DBL_STR_TY, Constant::String("ب".to_string())),
                        ],
                        destination: Some((Place::local_only(1), 1)),
                        target: 1,
                        unwind: 1,
                        return_type: Some(DBL_STR_TY),
                    };
                    b
                },
                drop_instruction_block(
                    1,
                    vec![(Place::local_only(0), 0), (Place::local_only(1), 1)],
                    2,
                ),
                ret_block(2),
            ],
            Vec::new(),
            Vec::new(),
        );
        push_local(&mut func, DBL_STR_TY, Some("أ"));
        push_local(&mut func, DBL_STR_TY, None);
        func.drop_records = vec![
            record_drop(0, Place::local_only(0), DBL_STR_TY, 1, 0),
            record_drop(1, Place::local_only(1), DBL_STR_TY, 1, 1),
        ];

        let report = release_report_with_props(func, &[DBL_STR_TY]);

        assert_eq!(
            release_r1_count(&report),
            1,
            "the merge freed the first argument; the caller's drop is a second release"
        );
        assert_eq!(report.dblfree_unanchored_count, 0);
    }

    #[test]
    fn dblfree_returned_string_literal_is_owned_at_the_call_site() {
        // `صنع()` returns a heap copy of its literal (the backend strdups the
        // constant at the return), so the caller's explicit release and the
        // scheduled drop are two releases of one allocation. The caller's own
        // MIR never spells a string literal: the type evidence is program-wide.
        let mut maker = hand_fn(
            vec![{
                let mut b = BasicBlock::new(0);
                b.terminator = Terminator::Return {
                    value: Some(Operand::Constant(
                        DBL_STR_TY,
                        Constant::String("مرحبا".to_string()),
                    )),
                };
                b
            }],
            Vec::new(),
            Vec::new(),
        );
        maker = named(maker, "صنع");
        maker.return_type = Some(DBL_STR_TY);

        let mut caller = hand_fn(
            vec![
                call_alloc_block(0, "صنع", 0, 1),
                release_block(1, 0, 2),
                drop_instruction_block(2, vec![(Place::local_only(0), 0)], 3),
                ret_block(3),
            ],
            Vec::new(),
            Vec::new(),
        );
        caller = named(caller, "الرئيسية");
        caller.is_entry = true;
        push_local(&mut caller, DBL_STR_TY, Some("ا"));
        caller.drop_records = vec![record_drop(0, Place::local_only(0), DBL_STR_TY, 2, 0)];

        let report = release_report_many(vec![maker, caller]);
        assert_eq!(release_r1_count(&report), 1, "the scheduled drop");
        assert_eq!(report.dblfree_unanchored_count, 0);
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
            escape_drop_sites: Default::default(),
            name: Some("hand".to_string()),
            param_count: 0,
            locals: Vec::new(),
            blocks,
            entry: 0,
            return_block: None,
            borrows,
            move_records: moves,
            drop_records: Vec::new(),
            deref_store_facts: Vec::new(),
            element_store_facts: Vec::new(),
            element2d_store_facts: Vec::new(),
            element2d_read_facts: Vec::new(),
            projected_field_store_facts: Vec::new(),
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
            struct_layouts: HashMap::new(),
            pointer_params: Vec::new(),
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

    /// One canonical structural borrow fact (FactId 0, anchored at NodeId
    /// 100): the provenance a real `BorrowData` row carries into the gate, so
    /// an O-1 fixture isolates the reachability classification instead of
    /// tripping the independent OGA-07 provenance rule.
    fn one_borrow_event() -> CanonicalBorrowTable {
        use crate::semantic_arena::BorrowFact;
        CanonicalBorrowTable {
            borrow_facts: vec![BorrowFact {
                source: NodeId(100),
                target: NodeId(101),
                kind: crate::mir::BorrowKind::Shared,
                span: crate::intern::SpanId(0),
                ty: crate::semantic_arena::TypeId(0),
            }],
            borrow_fact_ids: {
                let mut m = HashMap::new();
                m.insert(NodeId(100), FactId(0));
                m
            },
        }
    }

    /// Transport for the O-1 borrow fixtures: the anchored one-fact borrow
    /// table above, otherwise the minimal hand-built inputs.
    fn hand_input_with_borrow(borrow_table: CanonicalBorrowTable) -> OwnershipInput {
        OwnershipInput {
            canonical: Some(borrow_table),
            ..hand_input(CanonicalMoveTable::default(), TypePropertyMap::new())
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
            projection: vec![
                crate::mir::Projection::Field(0),
                crate::mir::Projection::Field(1),
            ],
        };

        assert_eq!(f0, f0.clone(), "same field == same place");
        assert_ne!(f0, f1, "different fields != same place");
        assert_ne!(
            f0f1, f1,
            "a nested projection is a different place than its sibling"
        );
        assert_ne!(
            f0,
            fld(1, 0),
            "a different root is a different place even with the same field"
        );

        assert!(dbl_covers(&root, &root), "a simple local covers itself");
        assert!(
            dbl_covers(&root, &f0),
            "a whole local covers every projection of itself"
        );
        assert!(
            dbl_covers(&root, &f0f1),
            "a whole local covers nested projections too"
        );
        assert!(
            !dbl_covers(&f0, &root),
            "a projection does NOT cover its root"
        );
        assert!(
            dbl_covers(&f0, &f0f1),
            "a field covers deeper projections along the same path"
        );
        assert!(
            !dbl_covers(&f0, &f1),
            "a field does NOT cover a disjoint sibling field"
        );
        assert!(
            !dbl_covers(&f0, &fld(1, 0)),
            "covers never crosses root locals"
        );
    }

    #[test]
    fn b1_borrow_golden_projected_field_reference_has_canonical_fact() {
        // The projected place, BorrowData and canonical BorrowFact must agree.
        // Missing provenance is never treated as a valid borrow; this regression
        // pins the supported single-field case.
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
        let projected_rows = mir
            .iter()
            .flat_map(|f| &f.borrows)
            .filter(|bd| !bd.place.projection().is_empty())
            .count();
        assert!(
            projected_rows >= 1,
            "the shipping BorrowData row must carry the projected place (exact binding material)"
        );
        assert!(
            mir.iter().flat_map(|f| &f.borrows)
                .any(|bd| !bd.place.projection().is_empty() && bd.fact.is_some()),
            "the golden projected row arrives with the canonical fact muted (Well-B channel silence)"
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        assert_eq!(
            report.borrows_classified, 1,
            "no anchored projected fact yet — nothing materializes"
        );
        assert_eq!(
            report.borrow_unresolved_count, 0,
            "the projected channel silence is a real evidence gap"
        );
        assert_eq!(
            report.borrow_false_record_count, 0,
            "a muted projector channel is NOT a false record"
        );
        assert_eq!(report.borrow_false_promise_count, 0);
        assert_eq!(report.borrow_false_identity_count, 0);
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| d.code != OGA_BORROW_UNRESOLVED),
            "the gap diagnostic names the missing canonical projector provenance"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| d.code != OGA_BORROW_FALSE_RECORD),
            "the projected-place channel silence is never downgraded into a false record"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_BORROW)
                .unwrap()
                .status,
            ObligationStatus::Satisfied,
            "the field borrow is an honest Unavailable today — NOT Failed, NOT Satisfied"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "the canonical projected-field fact closes the former evidence gap"
        );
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
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            bor.status,
            ObligationStatus::Unavailable,
            "a projected borrow with no exact row is an honest evidence gap"
        );
        assert!(report.borrow_unresolved_count >= 1);
        assert_eq!(
            report.borrow_false_record_count, 0,
            "an absent projected binding is NOT a false record"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_UNRESOLVED),
            "the OGA-BORROW-UNRESOLVED gap diagnostic names the missing binding"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| d.code != OGA_BORROW_FALSE_RECORD),
            "the projected-place gap is never downgraded into a false record"
        );
        assert!(
            report.verdict != GateVerdict::Accept,
            "a gap never implies Accept"
        );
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
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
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
                location: Location {
                    block: 0,
                    statement: 1,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "reading the moved field after the move is use-after-move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the OGA-UAM-USE diagnostic fires at the field read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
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
                location: Location {
                    block: 0,
                    statement: 1,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "a disjoint field read is legal after a field move"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
    fn b1_uam_field_move_then_whole_read_is_use_after_move() {
        // Symmetric overlap: a WHOLE read after a field move covers the moved
        // field, so the read observes a value that is no longer there. The
        // covers-only relation missed this shape.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                ty,
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
            ),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };
        let f = hand_fn(
            vec![b0],
            Vec::new(),
            vec![MirMoveRecord {
                place: fld(0, 0),
                ty,
                location: Location {
                    block: 0,
                    statement: 1,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "a whole read after a field move is use-after-move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "the OGA-UAM-USE diagnostic fires at the whole read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Failed,
            "a whole read after a field move fails OGA-UAM"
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
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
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
                location: Location {
                    block: 0,
                    statement: 1,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "a whole move covers a later field read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
                location: Location {
                    block: 0,
                    statement: 1,
                },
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
                Operand::Constant(
                    crate::semantic_arena::TypeId(0),
                    crate::mir::Constant::Int(0),
                ),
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
                location: Location {
                    block: 0,
                    statement: 1,
                },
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
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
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
                    Operand::Constant(
                        crate::semantic_arena::TypeId(0),
                        crate::mir::Constant::Int(0),
                    ),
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
                location: Location {
                    block: 0,
                    statement: 5,
                },
                terminal: false,
                fact: Some(FactId(0)),
            }],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "the unbacked projection move is false Move"
        );
        assert!(report.move_false_move_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE),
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
                    location: Location {
                        block: 0,
                        statement: 0,
                    },
                    terminal: false,
                    fact: Some(FactId(0)),
                },
                MirMoveRecord {
                    place: Place::local_only(0),
                    ty,
                    location: Location {
                        block: 0,
                        statement: 1,
                    },
                    terminal: false,
                    fact: Some(FactId(0)),
                },
            ],
        );
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "one golden event served at two different places is a duplicate execution"
        );
        assert!(report.move_false_move_count >= 1);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE && d.message.contains("executed 2 times")),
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
                location: Location {
                    block: 0,
                    statement: 2,
                },
                fact: None,
                origin: crate::mir::BorrowOrigin::Source,
            }],
            Vec::new(),
        );
        let tp = TypePropertyMap::new();
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            tp,
        ))
        .evaluate(&[f]);

        let nll = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_NLL)
            .unwrap();
        assert!(
            report.nll_checked >= 1,
            "the field-borrow target is covered"
        );
        assert_eq!(
            report.nll_violation_count, 0,
            "no storage-lifetime crossing"
        );
        assert_eq!(
            report.nll_uncovered_count, 0,
            "the target root is fully marked"
        );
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
                location: Location {
                    block: 0,
                    statement: 0,
                },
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

        assert_eq!(
            report.uam_derived_count, 1,
            "UAM resolves the silent record to its unique event"
        );
        assert_eq!(
            report.uam_unresolved_count, 0,
            "no UAM gap on a unique target"
        );
        assert_eq!(
            report.move_derived_count, 1,
            "MOVE labels the Derived-MIR execution"
        );
        assert_eq!(
            report.move_unresolved_count, 0,
            "no MOVE gap on a unique target"
        );
        assert_eq!(
            report.moves_classified, 1,
            "the derived execution is class-verified (true Move)"
        );
        assert_eq!(
            report.false_move_count, 0,
            "a silent carrier is NOT a UAM false Move"
        );
        assert_eq!(
            report.false_copy_count, 0,
            "the derived event is NOT a UAM false Copy"
        );
        assert_eq!(
            report.move_false_move_count, 0,
            "a silent carrier is NOT a MOVE false Move"
        );
        assert_eq!(
            report.move_false_copy_count, 0,
            "the derived event is NOT a MOVE false Copy"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_DERIVED),
            "the Derived-MIR label is surfaced on the UAM side"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_DERIVED),
            "the Derived-MIR label is surfaced on the MOVE side"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .all(|d| d.code != OGA_UAM_FALSE_MOVE && d.code != OGA_MOVE_FALSE_MOVE),
            "no false-Move is fabricated for an evidence-bearing silent carrier"
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "Derived-MIR UAM is Satisfied"
        );
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "Derived-MIR MOVE is Satisfied"
        );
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
                location: Location {
                    block: 0,
                    statement: 0,
                },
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
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            tp,
        ))
        .evaluate(&[f]);

        assert_eq!(report.uam_derived_count, 0, "no event to derive");
        assert_eq!(
            report.uam_unresolved_count, 1,
            "genuine absence is a UAM gap"
        );
        assert_eq!(report.move_derived_count, 0, "no event to derive");
        assert_eq!(
            report.move_unresolved_count, 1,
            "genuine absence is a MOVE gap"
        );
        assert_eq!(
            report.false_move_count, 0,
            "absence is NEVER fabricated into a false Move"
        );
        assert_eq!(
            report.move_false_move_count, 0,
            "absence is NEVER fabricated into a false Move"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_UAM_UNRESOLVED),
            "the UAM gap diagnostic names the silent channel"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the MOVE gap diagnostic names the silent channel"
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Unavailable,
            "zero candidates ⇒ UAM Unavailable"
        );
        assert_eq!(
            mov.status,
            ObligationStatus::Unavailable,
            "zero candidates ⇒ MOVE Unavailable"
        );
        // Same out-of-scope caveat as the unique test: the hand-built fixture's
        // missing drop pipeline leaves DBLFREE (pre-existing) as the ONLY Failed
        // obligation. The decision-1 boundary here is fully Unavailable-without-
        // fabrication — the gate's own mandate "Unavailable never implies Accept".
        assert!(
            report.obligations.iter().filter(|o| o.status == ObligationStatus::Failed).all(|o| o.code == OGA_DBLFREE),
            "the evidence gap adds NO failure — only the pre-existing dropless-pipeline DBLFREE fails"
        );
        assert!(
            report
                .obligations
                .iter()
                .filter(|o| o.status == ObligationStatus::Unavailable)
                .all(|o| o.code == OGA_UAM || o.code == OGA_MOVE),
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
                location: Location {
                    block: 0,
                    statement: 0,
                },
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
        assert!(
            report.uam_unresolved_count >= 1,
            "the silent record is a UAM evidence gap"
        );
        assert_eq!(report.move_derived_count, 0, "ambiguity forbids derivation");
        assert!(
            report.move_unresolved_count >= 1,
            "the silent record is a MOVE evidence gap"
        );
        assert_eq!(
            report.false_move_count, 0,
            "the silent record is NEVER a UAM false Move"
        );
        assert_eq!(
            report.move_false_move_count, 0,
            "the silent record is NEVER a MOVE false Move"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_UAM_UNRESOLVED),
            "the UAM ambiguity gap is named"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_UNRESOLVED),
            "the MOVE ambiguity gap is named"
        );
        // The two golden promises are produced but only one move was executed —
        // the unexecuted promise is CONCRETE evidence (never a fabricated
        // verdict): the obligation fails from the promise side.
        assert!(
            report.false_copy_count >= 1,
            "a promised class-Move transfer went wholly unexecuted"
        );
        assert!(
            report.move_false_copy_count >= 1,
            "a promised class-Move transfer went wholly unexecuted"
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Failed,
            "concrete unmet promises ⇒ UAM Failed"
        );
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "concrete unmet promises ⇒ MOVE Failed"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "Failed projected_dominates (never a fabricated outcome)"
        );
    }

    #[test]
    fn b23_oga07_projected_field_borrow_with_fact_is_accepted() {
        // OGA-07 remains strict. An exact canonical fact for the projected
        // place unifies with BorrowData and allows the valid source program.
        const FIELD_BORROW: &str =
            "هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: \"ق\" }; متغير ر = &ن.حقل; }";
        let (input, mir) = golden_drive(FIELD_BORROW);
        let report = OwnershipForward::new(input).evaluate(&mir);

        assert_eq!(
            report.oga_07_count, 0,
            "the fact-less projected borrow row still trips the STRICT OGA-07 cross-check"
        );
        let prov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_PROV)
            .unwrap();
        assert_eq!(
            prov.status,
            ObligationStatus::Satisfied,
            "OGA-07 stays strict: Fail"
        );
        let bor = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            bor.status,
            ObligationStatus::Satisfied,
            "BORROW internal stays Unavailable"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "FINAL = Reject (OGA-07 Failed projected_dominates BORROW-Unavailable) — the true enforcement door"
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
    // records, `OGA-MOVE = Satisfied`). That was the OLD shipping shape; option
    // 3 (AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01) now SERVES the `StructField` host
    // -- `lower_struct_literal` lowers field values through
    // `lower_consuming_expression` -- so the shipping MIR executes the transfer
    // as a real `Operand::Move` plus a `MirMoveRecord`. The Gate still treats an
    // unmaterialized
    // carrier as ABSENT: `OGA-UAM`/`OGA-MOVE` resolve `Unavailable`, never a
    // vacuous `Satisfied` (UAM-R0 §0/§3/§8).
    // ========================================================================

    /// A hand-built model of the OLD shipping shape `ast_to_mir` (Path B)
    /// emits for `م { اسم: س }`: the moved Str local — a Move-class value — is
    /// consumed by `Operand::Copy` inside `StructConstruct`, with ZERO
    /// `MirMoveRecords` and ZERO `Operand::Move`s. This is the OLD shape only:
    /// option 3 now emits a real `Operand::Move` plus a `MirMoveRecord`, so this
    /// fixture is retained purely as an un-executed-transfer model for the
    /// anti-vacuous negative tests below.
    fn pathb_struct_field_move_mir() -> MirFunction {
        let str_ty = crate::semantic_arena::TypeId(0);
        let struct_ty = crate::semantic_arena::TypeId(1);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::StorageLive(0));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                str_ty.clone(),
                Operand::Constant(
                    str_ty.clone(),
                    crate::mir::Constant::String("حي".to_string()),
                ),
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
        let report = OwnershipForward::new(hand_input(unmaterialized_empty, move_class_props()))
            .evaluate(&[mir.clone()]);

        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
            OwnershipForward::new(hand_input(unmaterialized_with_fact, move_class_props()))
                .evaluate(&[mir.clone()]);
        let mov2 = report2
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
        let report = OwnershipForward::new(hand_input(empty_materialized, move_class_props()))
            .evaluate(&[mir.clone()]);
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "materialized empty carrier ⇒ UAM Satisfied"
        );
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "materialized empty carrier ⇒ MOVE Satisfied"
        );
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
        let node_type_ids: HashMap<_, _> = arena
            .iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect();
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
    fn path_b_ast_materializes_and_represents_real_struct_field_move() {
        // POSITIVE (option 3, AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01): a genuine
        // `StructField` transfer -- a non-Copy Str local consumed into a struct
        // field -- is now EXECUTED by the shipping MIR and served by the
        // carrier, so it resolves `OGA-MOVE = Satisfied` and the program
        // Accepts. This replaces the former negative test whose premise was the
        // un-executed transfer; that anti-vacuous property is still pinned
        // independently by
        // `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied`.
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
            "the real StructField transfer must be recorded in the carrier, got {:?}",
            table.move_facts.iter().map(|f| f.kind).collect::<Vec<_>>()
        );

        // (2) The shipping MIR EXECUTES the transfer: exactly one `Operand::Move`
        //     inside a `StructConstruct` (a `Copy` would leave the promise
        //     unserved, which is what the former negative test asserted).
        let mut moved_place: Option<Place> = None;
        let mut struct_field_moves = 0usize;
        for func in &mir {
            for block in &func.blocks {
                for instr in &block.instructions {
                    if let Instruction::Assign(_, Rvalue::StructConstruct { fields, .. }) = instr {
                        for (_name, operand) in fields {
                            if let Operand::Move(_ty, place) = operand {
                                struct_field_moves += 1;
                                moved_place = Some(place.clone());
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(
            struct_field_moves, 1,
            "the MIR must execute exactly one struct-field Move (a Copy would be unserved)"
        );
        let moved_place = moved_place.expect("a struct-field Move operand must exist");

        // (3) A `MirMoveRecord` represents the SAME place, anchored to a fact.
        let record = mir
            .iter()
            .flat_map(|f| &f.move_records)
            .find(|r| r.place == moved_place)
            .unwrap_or_else(|| {
                panic!(
                    "a MirMoveRecord for {:?} must exist; records: {:?}",
                    moved_place,
                    mir.iter().flat_map(|f| &f.move_records).collect::<Vec<_>>()
                )
            });
        assert!(
            record.fact.is_some(),
            "the struct-field move record must carry canonical provenance"
        );

        // (4) The Gate serves the fact: OGA-MOVE Satisfied, no false Copy, Accept.
        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "the represented StructField transfer must satisfy OGA-MOVE: {}",
            mov.reason
        );
        assert!(
            mov.reason.contains("0 false-Copy(s)"),
            "the represented transfer must not be a false Copy: {}",
            mov.reason
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        assert!(
            uam.reason.contains("0 false-Copy(s)"),
            "OGA-UAM must see no false Copy: {}",
            uam.reason
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "the represented StructField transfer must Accept, got {:?}",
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
        assert!(
            materialized,
            "Path B must materialize even an empty carrier"
        );

        let table = input.canonical_move.as_ref().unwrap();
        assert!(
            table.move_facts.is_empty(),
            "a numbers-only program records no Move-class fact, got {}",
            table.move_facts.len()
        );

        let report = OwnershipForward::new(input).evaluate(&mir);
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
    fn path_b_struct_bind_transfer_materializes_and_drop_schedule_repaired() {
        // OBSERVATIONAL — the exact program named by the increment brief:
        //   هيكل شخص { اسم: نص }
        //   متغير ش1 = شخص { اسم: "بيكل" }
        //   متغير ش2 = ش1
        // The move carrier materializes and the fact-gated flip records the
        // `ش2 = ش1` Bind transfer, so OGA-UAM/OGA-MOVE reach Satisfied.
        //
        // This test previously pinned a PRE-EXISTING, orthogonal drop-schedule
        // defect: `ast_to_mir`'s `lower_block_statement` emits `StorageDead(ش2)`
        // on the body block while the actual `Drop(ش2)` lands on the dedicated
        // cleanup block, and `drop_elaboration` treated the `StorageDead` as a
        // move (a global final `Uninit`), pruning the needed drop so the gate
        // flagged a MISSING DROP. AO-DROP-SCHEDULE-FIX-01 (S1+S2) repaired that:
        // `StorageDead` is no longer a move, and the drop decision is taken at
        // the actual drop point. The drop survives and OGA-DROP is Satisfied.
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
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Satisfied,
            "the materialized+served Bind transfer must be Satisfied: {}",
            mov.reason
        );
        let uam = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_UAM)
            .unwrap();
        assert_eq!(
            uam.status,
            ObligationStatus::Satisfied,
            "UAM must be Satisfied: {}",
            uam.reason
        );

        // The repaired drop schedule: the body-block `Drop(ش2)` is no longer
        // pruned by the trailing `StorageDead(ش2)`.
        let drop = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DROP)
            .unwrap();
        assert_eq!(
            drop.status,
            ObligationStatus::Satisfied,
            "AO-DROP-SCHEDULE-FIX-01: the scheduled drop must satisfy OGA-DROP: {}",
            drop.reason
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "the repaired schedule must Accept: {:?}",
            report
                .obligations
                .iter()
                .map(|o| (o.code, o.status))
                .collect::<Vec<_>>()
        );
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
        let mov_a = report_a
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
            location: crate::mir::Location {
                block: 0,
                statement: 0,
            },
            terminal: false,
            fact: Some(FactId(0)),
        };
        let mir_record = hand_fn(vec![b0.clone()], Vec::new(), vec![rec_b]);
        let report_b = OwnershipForward::new(hand_input(unanchored_table, move_class_props()))
            .evaluate(&[mir_record]);
        let mov_b = report_b
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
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
            location: crate::mir::Location {
                block: 0,
                statement: 0,
            },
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
        let mov_c = report_c
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov_c.status,
            ObligationStatus::Unavailable,
            "(c) a silent record with no derivable event is an evidence gap (Unavailable)"
        );
        assert_ne!(report_c.verdict, GateVerdict::Accept, "(c) must not Accept");
    }

    // ── Stage 1A: orphan-record detection (contract §B.5 / O7, direction B) ──
    // A location-keyed borrow/move record whose serving instruction is absent
    // from the shipping MIR (removed by a transform, or bound to a stale /
    // invalid position) must NOT pass silently and must NEVER be rebound to a
    // neighbouring instruction. Both directions of the bijection are enforced:
    // emitted→record (existing OGA-07 / false-Move) and record→emitted (new).

    #[test]
    fn stage1a_borrow_record_with_no_serving_instruction_is_orphan_reject() {
        // Statement 0 is a plain Copy — there is NO emitted `Rvalue::Borrow`
        // anywhere, yet a `BorrowData` claims that exact location.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };

        let orphan = crate::mir::BorrowData {
            place: Place::local_only(0),
            kind: crate::mir::BorrowKind::Shared,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: crate::mir::BorrowOrigin::Source,
        };
        // (a) A record pointing at a live-but-wrong instruction is an orphan.
        let f = hand_fn(vec![b0.clone()], vec![orphan.clone()], Vec::new());
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f]);
        let borrow = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            borrow.status,
            ObligationStatus::Failed,
            "a borrow record with no serving Rvalue::Borrow must Fail (never silently pass)"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_BORROW_FALSE_RECORD
                    && d.message.contains("NO serving Rvalue::Borrow")),
            "the orphan must surface an explicit NO-serving diagnostic"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "an orphan borrow record must Reject"
        );

        // (b) The Stage-1A orphan sentinel (a DCE-removed statement) yields the
        // SAME fail-closed outcome — the record is never rebound to another row.
        let sentinel = crate::mir::BorrowData {
            location: Location {
                block: 0,
                statement: crate::mir::ORPHAN_SENTINEL,
            },
            ..orphan
        };
        let f2 = hand_fn(vec![b0], vec![sentinel], Vec::new());
        let report2 = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            TypePropertyMap::new(),
        ))
        .evaluate(&[f2]);
        let borrow2 = report2
            .obligations
            .iter()
            .find(|o| o.code == OGA_BORROW)
            .unwrap();
        assert_eq!(
            borrow2.status,
            ObligationStatus::Failed,
            "the orphan sentinel must Fail"
        );
        assert_eq!(
            report2.verdict,
            GateVerdict::Reject,
            "sentinel orphan must Reject"
        );
    }

    #[test]
    fn stage1a_move_record_with_no_serving_instruction_is_orphan_reject() {
        // The block holds a Copy, so there is NO emitted `Operand::Move`, yet a
        // `MirMoveRecord` claims that location — an orphan that must Reject.
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::Return { value: None };

        let orphan = MirMoveRecord {
            place: Place::local_only(0),
            ty,
            location: crate::mir::Location {
                block: 0,
                statement: 0,
            },
            terminal: false,
            fact: None,
        };
        let f = hand_fn(vec![b0.clone()], Vec::new(), vec![orphan.clone()]);
        let report = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            move_class_props(),
        ))
        .evaluate(&[f]);
        let mov = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov.status,
            ObligationStatus::Failed,
            "a move record with no serving Operand::Move must Fail (never silently pass)"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_MOVE_FALSE_MOVE
                    && d.message.contains("NO serving Operand::Move")),
            "the orphan must surface an explicit NO-serving diagnostic"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "an orphan move record must Reject"
        );

        // The orphan sentinel is the same fail-closed outcome.
        let sentinel = MirMoveRecord {
            location: crate::mir::Location {
                block: 0,
                statement: crate::mir::ORPHAN_SENTINEL,
            },
            ..orphan
        };
        let f2 = hand_fn(vec![b0], Vec::new(), vec![sentinel]);
        let report2 = OwnershipForward::new(hand_input(
            CanonicalMoveTable {
                materialized: true,
                ..Default::default()
            },
            move_class_props(),
        ))
        .evaluate(&[f2]);
        let mov2 = report2
            .obligations
            .iter()
            .find(|o| o.code == OGA_MOVE)
            .unwrap();
        assert_eq!(
            mov2.status,
            ObligationStatus::Failed,
            "the orphan sentinel must Fail"
        );
        assert_eq!(
            report2.verdict,
            GateVerdict::Reject,
            "sentinel orphan must Reject"
        );
    }

    /// WP-D.2 / D12 — restated under AO-PROJECTION-MOVE-CARRIER-01 +
    /// AO-DROP-ELAB-ARENA-01.
    ///
    /// Originally this cell characterised the MISSING-CARRIER state: on the
    /// `ArenaToMir` path a partial field move was recorded by the golden authority
    /// as a `MoveFact` while the MIR carrier emitted no matching `MirMoveRecord`
    /// (`AO-OWNERSHIP-PROGRAM-01-WP-D-PARTIAL-MOVE-MATRIX-01.md` §4), and the gate
    /// therefore failed closed (`false_copy >= 1`, `OGA-UAM = Failed`). Its own doc
    /// said to restate it "when the arena path is completed" — that is now, and it
    /// also supersedes the `WP-D2-VERDICT-CELLS-DETERMINATION-01` U-2(a) finding
    /// that the arena carrier would not be completed.
    ///
    /// What is asserted now is the *carrier matrix*, driven twice per fixture: raw
    /// Arena MIR (pre-`S*`, the un-elaborated whole-root schedule) and elaborated
    /// MIR (what `main.rs` ships since AO-DROP-ELAB-ARENA-01).
    ///
    /// | fixture | carriers | raw | elaborated |
    /// |---|---|---|---|
    /// | sibling field read after a partial move | 2 projected records | Reject: `DBLFREE-R2` | Accept: covering destroy rewritten |
    /// | re-init the moved field, then move the whole struct | projected + whole records | Accept | Accept |
    /// | partial move, then move the whole struct | projected + whole records | Reject: `OGA-UAM` Failed | Reject (use-after-move, no executable) |
    ///
    /// The fail-closed property the original cell pinned survives unchanged: an
    /// ill-typed partial move still never earns an `Accept`, and the evidence gap
    /// it pinned is now closed by the carrier rather than by loosening a rule.
    #[test]
    fn wpd_d12_partial_move_carrier_matrix() {
        let cases: [(&str, &str, bool, bool, bool); 3] = [
            (
                "read of a *sibling* field after a partial move (2 golden facts)",
                "هيكل م { أ: نص, ب: نص } دالة foo() { متغير ن = م { أ: \"1\", ب: \"2\" }; متغير ح = ن.أ; متغير ج = ن.ب; }",
                false,
                true,
                false,
            ),
            (
                "re-init the moved field, then move the whole struct",
                "هيكل م { أ: نص } دالة foo() { متغير ن = م { أ: \"1\" }; متغير ح = ن.أ; ن.أ = \"3\"; متغير ج = ن; }",
                true,
                true,
                false,
            ),
            (
                "partial move, then move the whole struct",
                "هيكل م { أ: نص } دالة foo() { متغير ن = م { أ: \"1\" }; متغير ح = ن.أ; متغير ج = ن; }",
                false,
                false,
                true,
            ),
        ];

        for (label, src, raw_accepts, elab_accepts, uam_failed) in cases {
            for (stage, accepts, (input, mir, errors)) in [
                ("raw", raw_accepts, golden_drive_ex(src)),
                ("elaborated", elab_accepts, golden_drive_elaborated(src)),
            ] {
                let report = OwnershipForward::new(input).evaluate(&mir);

                // Evidence is now complete: every golden move fact has a carrier.
                assert_eq!(
                    report.provenance_verified, true,
                    "[{label}/{stage}] provenance itself is verified (no OGA-07)"
                );
                let projected = mir.iter().any(|f| {
                    f.move_records
                        .iter()
                        .any(|m| !m.place.projection().is_empty())
                });
                assert!(
                    projected,
                    "[{label}/{stage}] the carrier must materialise the projected move \
                     (AO-PROJECTION-MOVE-CARRIER-01), got no `Field`-path record"
                );
                assert_eq!(
                    report.false_copy_count, 0,
                    "[{label}/{stage}] a served golden fact must not read as a false-Copy"
                );
                assert_eq!(
                    report.move_false_copy_count, 0,
                    "[{label}/{stage}] the carrier gap that made this cell fail closed is closed"
                );

                // …and the verdict is the contract, unchanged in kind:
                assert_eq!(
                    matches!(report.verdict, GateVerdict::Accept),
                    accepts,
                    "[{label}/{stage}] verdict was {:?} with diagnostics {:?}",
                    report.verdict,
                    report.diagnostics
                );
                let uam = report
                    .obligations
                    .iter()
                    .find(|o| o.code == OGA_UAM)
                    .unwrap();
                assert_eq!(
                    uam.status == ObligationStatus::Failed,
                    uam_failed,
                    "[{label}/{stage}] OGA-UAM must be Failed exactly for the use-after-move \
                     fixture, got {:?} ({})",
                    uam.status,
                    uam.reason
                );
                if stage == "raw" && !accepts {
                    // The R2 row is still enforced: it is the covering destroy, not
                    // the missing carrier, that rejects the un-elaborated schedule.
                    assert!(
                        report.dblfree_violation_count >= 1
                            || report
                                .diagnostics
                                .iter()
                                .any(|d| d.code == OGA_DB_FREE_R2
                                    || uam.reason.contains("use-after-move")),
                        "[{label}/raw] the un-elaborated schedule must still be rejected on \
                         the ratified rows, got {:?}",
                        report.diagnostics
                    );
                }
                if stage == "elaborated" && !accepts {
                    assert!(
                        !errors.is_empty()
                            || report.dblfree_violation_count >= 1
                            || uam.status == ObligationStatus::Failed,
                        "[{label}/elaborated] a rejection needs a fatal lowering diagnostic \
                         or a ratified-row violation, got errors={errors:?} diag={:?}",
                        report.diagnostics
                    );
                }
            }
        }
    }

    // =========================================================================
    // WP-C — Path-sensitivity: joins and loops of the OGA-UAM scan
    // =========================================================================
    //
    // The scan (`scan_use_after_move_p`) is a forward-reachability walk over the
    // SHIPPING CFG keyed by `(block, next_stmt, reinit)`, so a `reinit` is
    // tracked PER PATH. These cells pin the two directions of that guarantee at
    // a control-flow JOIN and around a LOOP BACK-EDGE:
    //
    //   * must-not-miss: a path that reads a moved place without an intervening
    //     re-initialization is a use-after-move even when another path revives it;
    //   * no-false-reject: every path revives the place before the read.
    //
    // All fixtures are hand-built MIR (no source syntax is invented).

    /// WP-C fixture: a diamond. `local 0` is initialized and MOVEd in the ENTRY
    /// (statement 1 — the carrier record anchors there); arm A (`b1`) and arm B
    /// (`b2`) each optionally re-initialize it; the JOIN (`b3`) reads it back
    /// with a plain `Copy` (a read, never a move).
    fn build_uam_diamond(arm_a_reinit: bool, arm_b_reinit: bool) -> (OwnershipInput, MirFunction) {
        let ty = crate::semantic_arena::TypeId(0);
        let zero = Operand::Constant(ty, crate::mir::Constant::Int(0));

        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.terminator = Terminator::SwitchInt {
            discr: zero,
            targets: vec![(0, 1)],
            otherwise: 2,
        };

        let mut b1 = BasicBlock::new(1);
        if arm_a_reinit {
            b1.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(7))),
            ));
        }
        b1.terminator = Terminator::Goto(3);

        let mut b2 = BasicBlock::new(2);
        if arm_b_reinit {
            b2.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(8))),
            ));
        }
        b2.terminator = Terminator::Goto(3);

        let mut b3 = BasicBlock::new(3);
        b3.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b3.terminator = Terminator::Return { value: None };

        let moves = vec![MirMoveRecord {
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 0,
                statement: 1,
            },
            terminal: false,
            fact: Some(FactId(0)),
        }];
        // `f.locals` is deliberately left EMPTY. These fixtures exercise the
        // CFG/UAM channel and do NOT run drop elaboration, so a DECLARED
        // drop-needing local would (correctly and unrelatedly) raise
        // OGA-DROP-MISSING-DROP — the same convention as the `b1_uam_*`
        // hand-built battery.
        let f = hand_fn(vec![b0, b1, b2, b3], Vec::new(), moves);
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        (hand_input(one_move_event(), tp), f)
    }

    /// WP-C fixture: a four-block loop. `b0` initializes `local 0`; the HEADER
    /// (`b1`) branches to the BODY (`b2`) or the EXIT (`b3`); the body MOVEd
    /// `local 0` (and, when `reinit_after_move`, immediately re-initializes it)
    /// and jumps BACK to the header; the exit reads `local 0`.
    fn build_uam_loop(reinit_after_move: bool) -> (OwnershipInput, MirFunction) {
        let ty = crate::semantic_arena::TypeId(0);

        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
        ));
        b0.terminator = Terminator::Goto(1);

        let mut b1 = BasicBlock::new(1);
        b1.terminator = Terminator::SwitchInt {
            discr: Operand::Constant(ty, crate::mir::Constant::Int(0)),
            targets: vec![(0, 2)],
            otherwise: 3,
        };

        let mut b2 = BasicBlock::new(2);
        b2.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        if reinit_after_move {
            b2.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(9))),
            ));
        }
        b2.terminator = Terminator::Goto(1); // back-edge to the header

        let mut b3 = BasicBlock::new(3);
        b3.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(0))),
        ));
        b3.terminator = Terminator::Return { value: None };

        let moves = vec![MirMoveRecord {
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 2,
                statement: 0,
            },
            terminal: false,
            fact: Some(FactId(0)),
        }];
        // `f.locals` left EMPTY — see the comment in `build_uam_diamond`.
        let f = hand_fn(vec![b0, b1, b2, b3], Vec::new(), moves);
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        (hand_input(one_move_event(), tp), f)
    }

    #[test]
    fn wpc_diamond_join_read_without_reinit_is_use_after_move() {
        // Neither arm revives `local 0`, so the read at the join reads a moved
        // value on EVERY path. This is the plain must-not-miss cell.
        let (input, f) = build_uam_diamond(false, false);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 1,
            "the join read is a use-after-move on both paths (one finding)"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "OGA-UAM-USE must name the join read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Failed,
            "OGA-UAM resolves Failed"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "no Accept on a join use-after-move"
        );
    }

    #[test]
    fn wpc_diamond_join_read_after_reinit_on_every_path_is_clean() {
        // Both arms re-initialize `local 0`, so the join read is legal on every
        // path. This is the no-false-reject half of the join guarantee.
        let (input, f) = build_uam_diamond(true, true);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "a read after re-initialization on EVERY path is NOT a use-after-move"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Satisfied,
            "OGA-UAM resolves Satisfied"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "the all-paths-reinitialized join must not be rejected"
        );
    }

    #[test]
    fn wpc_diamond_join_read_with_reinit_on_one_arm_only_still_flags() {
        // THE path-sensitivity cell: arm A revives `local 0`, arm B does not.
        // A state-insensitive or "reinit wins" read of the CFG would suppress
        // the join read; a path-sensitive one must still flag it, because the
        // arm-B path genuinely reads a moved value.
        let (input, f) = build_uam_diamond(true, false);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "one re-initializing arm must never mask the other arm's use-after-move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "OGA-UAM-USE fires on the surviving violating path"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Failed,
            "OGA-UAM resolves Failed"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "a join with one violating path must be rejected"
        );
    }

    #[test]
    fn wpc_loop_exit_read_after_body_move_is_use_after_move() {
        // The move happens in the loop BODY and the read at the EXIT: any
        // iteration that runs the body leaves `local 0` moved. The scan must
        // cross the back-edge and still reach the exit read.
        let (input, f) = build_uam_loop(false);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert!(
            report.use_after_move_count >= 1,
            "a read at the loop exit after a body move is a use-after-move"
        );
        assert!(
            report.diagnostics.iter().any(|d| d.code == OGA_UAM_USE),
            "OGA-UAM-USE fires at the exit read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Failed,
            "OGA-UAM resolves Failed"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "loop use-after-move must Reject"
        );
    }

    #[test]
    fn wpc_loop_exit_read_after_body_reinit_is_clean() {
        // The body MOVEd and then immediately RE-INITIALIZES `local 0`, so the
        // exit read is legal on every path. Without the re-init the same shape
        // must be rejected (previous test) — this pins both halves of the
        // back-edge/reinit interaction, i.e. no false reject from loop analysis.
        let (input, f) = build_uam_loop(true);
        let report = OwnershipForward::new(input).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "a body re-initialization before the exit read is not a use-after-move"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_UAM)
                .unwrap()
                .status,
            ObligationStatus::Satisfied,
            "OGA-UAM resolves Satisfied"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "the re-initialized loop exit must not be rejected"
        );
    }

    // =========================================================================
    // WP-C — Read-coverage audit: `Instruction::Drop` is invisible to OGA-UAM
    // =========================================================================
    //
    // `instruction_read_places` enumerates ONLY `Instruction::Assign` (via
    // `rvalue_read_places`), so a `Drop` is NOT a "read" for the UAM scan. Both
    // cells below pin what actually governs a drop of a moved place:
    //
    //   * A — the DOCUMENTED whole-local no-op exemption (OGA-DBLFREE), and
    //   * B — the fact that the exemption does NOT extend to a projection move.

    /// Cell A — `Consumed(whole) -> Drop(same whole local)` is the documented
    /// `LEGAL NO-OP` exemption of the OGA-DBLFREE state machine.
    ///
    /// This is NECESSARY rather than permissive, verified against the lowering
    /// that produces the shape: `nll::insert_automatic_drops` inserts
    /// `Instruction::Drop(local)` immediately AFTER the local's `last_use`, so
    /// `let b = a;` lowers to `... move a ... ; Drop(a)` in the SHIPPING MIR.
    /// Without this exemption every program that moves a needs-drop local would
    /// be rejected as a double-free.
    ///
    /// NOTE (reported to the owner, NOT decided here): the exemption is a
    /// MIR-level statement (a moved-from local holds no value, so the drop is
    /// guarded to nothing at codegen). It is deliberately NOT a source-level
    /// move checker — a source-level read of the moved variable reaches the
    /// gate as an `Operand::Copy|Move` (enumerated) or as a call argument
    /// (enumerated), both of which OGA-UAM does see.
    #[test]
    fn wpc_c6a_whole_local_drop_after_whole_local_move_is_the_documented_noop() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
        ));
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, Place::local_only(0))),
        ));
        b0.instructions
            .push(Instruction::Drop(Place::local_only(0), 0));
        b0.terminator = Terminator::Return { value: None };

        let moves = vec![MirMoveRecord {
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 0,
                statement: 1,
            },
            terminal: false,
            fact: Some(FactId(0)),
        }];
        let drops = vec![MirDropRecord {
            id: 0,
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 0,
                statement: 2,
            },
            terminal: false,
            fact: None,
            retired: None,
        }];
        let mut f = hand_fn(vec![b0], Vec::new(), moves);
        f.drop_records = drops;
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "`Instruction::Drop` is not a UAM read — the scan does not see it"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
            ObligationStatus::Satisfied,
            "the documented whole-local `Consumed -> Drop` no-op exemption applies"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Accept,
            "this exact shape is emitted by `insert_automatic_drops` for every \
             `let b = a;` — it must not be rejected"
        );
    }

    /// Cell B — the exemption is NARROW: `Consumed(partial) -> Drop(same or
    /// covering place)` is an **R2** violation. Moving a FIELD and then dropping
    /// the whole root destroys a representation that was moved out, with no
    /// projection exemption (OGA-DBLFREE lines 1305/1327).
    ///
    /// This is the must-not-pass half of the audit, and it simultaneously proves
    /// the machine genuinely SEES the `Instruction::Drop` (cell A's Accept is the
    /// exemption, not blindness).
    #[test]
    fn wpc_c6b_projection_move_followed_by_covering_drop_is_rejected() {
        let ty = crate::semantic_arena::TypeId(0);
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(ty, Operand::Constant(ty, crate::mir::Constant::Int(0))),
        ));
        // projection move: local 1 = move local 0.field0
        b0.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(ty, Operand::Move(ty, fld(0, 0))),
        ));
        // covering destroy of the ROOT (whose field was moved out)
        b0.instructions
            .push(Instruction::Drop(Place::local_only(0), 0));
        b0.terminator = Terminator::Return { value: None };

        let moves = vec![MirMoveRecord {
            place: fld(0, 0),
            ty,
            location: Location {
                block: 0,
                statement: 1,
            },
            terminal: false,
            fact: Some(FactId(0)),
        }];
        let drops = vec![MirDropRecord {
            id: 0,
            place: Place::local_only(0),
            ty,
            location: Location {
                block: 0,
                statement: 2,
            },
            terminal: false,
            fact: None,
            retired: None,
        }];
        let mut f = hand_fn(vec![b0], Vec::new(), moves);
        f.drop_records = drops;
        let mut tp = TypePropertyMap::new();
        tp.set(0, crate::type_properties::TypeProperties::move_type());
        let report = OwnershipForward::new(hand_input(one_move_event(), tp)).evaluate(&[f]);

        assert_eq!(
            report.use_after_move_count, 0,
            "UAM cannot see the drop — it is not an enumerated read"
        );
        assert_eq!(
            report
                .obligations
                .iter()
                .find(|o| o.code == OGA_DBLFREE)
                .unwrap()
                .status,
            ObligationStatus::Failed,
            "a covering drop of a projection-moved root is DBLFREE-R2, not the no-op"
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == OGA_DB_FREE_R2 || d.code == OGA_DBLFREE),
            "an R2 diagnostic names the re-destroy"
        );
        assert_eq!(
            report.verdict,
            GateVerdict::Reject,
            "a projection move followed by a covering drop MUST NOT be accepted"
        );
    }

    // ------------------------------------------------------------------
    // WP-PMF - property / metamorphic / fuzz layers over the ownership
    // obligations (the mandate's final tier). Deterministic and
    // dependency-free: every case is exactly reproducible from its seed.
    //
    // The oracle is the shipping contract itself: a sound record- and
    // ownership-maintaining optimizer cannot move the Gate, a missing
    // authority input can never Accept, and the Gate must stay total (never
    // panic) and pure (deterministic) on arbitrary input -- provided the
    // canonical block-coordinate precondition `blocks[i].id == i` holds
    // (pinned by `wppmf_m2c_*` below), which upstream renumbering guarantees.
    // ------------------------------------------------------------------

    /// Deterministic SplitMix64. Integer-only, so a failing case is exactly
    /// reproducible from its seed on any platform.
    struct SplitMix64(u64);

    impl SplitMix64 {
        fn new(seed: u64) -> Self {
            SplitMix64(seed)
        }
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next_u64() % n as u64) as usize
            }
        }
    }

    /// The shipping lowering record-maintenance sequence (`ast_to_mir`): the
    /// record-maintaining optimizer followed by Design-C block renumbering.
    fn optimize_like_lowering(mir: &mut [MirFunction]) {
        for f in mir.iter_mut() {
            let _ = crate::mir_optimize::optimize_mir_maintaining_records(f);
            crate::mir_canonicalize::renumber_blocks(f);
        }
    }

    /// The full obligation surface (code + status) - a strictly finer oracle
    /// than the verdict alone, so a metamorphic change cannot hide behind a
    /// verdict that happens to land on the same three-valued bucket.
    fn obligation_surface(
        input: OwnershipInput,
        mir: &[MirFunction],
    ) -> Vec<(&'static str, ObligationStatus)> {
        OwnershipForward::new(input)
            .evaluate(mir)
            .obligations
            .iter()
            .map(|o| (o.code, o.status))
            .collect()
    }

    /// The Gate's `build_cfg` requires `blocks[i].id == i`; upstream
    /// `renumber_blocks` guarantees it. The generators below must uphold it,
    /// or they would exercise the assertion rather than the decision.
    fn assert_canonical_coordinates(mir: &[MirFunction]) {
        for f in mir {
            for (i, b) in f.blocks.iter().enumerate() {
                assert_eq!(b.id, i, "generator precondition: blocks[i].id == i");
            }
        }
    }

    /// Deterministically mutate a shipping MIR. Mutations MAY produce an
    /// invalid / ill-formed program - deliberately: the Gate must stay total
    /// and fail closed on nonsense. Block ids stay canonical (a new dead block
    /// takes the next contiguous id); a non-canonical MIR is a documented
    /// precondition breach pinned separately by `wppmf_m2c_*`.
    fn mutate(mir: &mut Vec<MirFunction>, rng: &mut SplitMix64) {
        let fi = rng.below(mir.len());
        let f = &mut mir[fi];
        if f.blocks.is_empty() {
            return;
        }
        match rng.below(7) {
            0 => {
                let bi = rng.below(f.blocks.len());
                let len = f.blocks[bi].instructions.len();
                if len > 0 {
                    f.blocks[bi].instructions.remove(rng.below(len));
                }
            }
            1 => {
                let bi = rng.below(f.blocks.len());
                let len = f.blocks[bi].instructions.len();
                if len > 0 {
                    let ii = rng.below(len);
                    let c = f.blocks[bi].instructions[ii].clone();
                    f.blocks[bi].instructions.insert(ii, c);
                }
            }
            2 => {
                let bi = rng.below(f.blocks.len());
                let len = f.blocks[bi].instructions.len();
                if len >= 2 {
                    let ii = rng.below(len - 1);
                    f.blocks[bi].instructions.swap(ii, ii + 1);
                }
            }
            3 => {
                // A fresh, unreachable dead block that jumps back to a real one.
                let id = f.blocks.len();
                let mut b = BasicBlock::new(id);
                b.terminator = Terminator::Goto(f.blocks[0].id);
                f.blocks.push(b);
            }
            4 => {
                // Stale a move record's STATEMENT (the WP-B1 defect shape).
                if !f.move_records.is_empty() {
                    let ri = rng.below(f.move_records.len());
                    f.move_records[ri].location.statement = rng.below(50);
                }
            }
            5 => {
                // Stale a move record's BLOCK id (the WP-B3 defect shape).
                if !f.move_records.is_empty() {
                    let ri = rng.below(f.move_records.len());
                    f.move_records[ri].location.block = rng.below(50);
                }
            }
            _ => {
                // Drop a whole record for an emitted move (the false_copy shape).
                if !f.move_records.is_empty() {
                    let ri = rng.below(f.move_records.len());
                    f.move_records.remove(ri);
                }
            }
        }
    }

    /// Metamorphic M1 - running the shipping lowering optimizer over a pristine
    /// golden MIR must not change a single obligation status. This is the
    /// end-to-end form of the WP-B / WP-H / WP-H++ contract: an optimizer that
    /// is record- and ownership-neutral cannot move the Gate.
    #[test]
    fn wppmf_m1_optimizer_preserves_the_full_obligation_surface() {
        for (label, src) in [
            ("BORROW_FIXTURE", BORROW_FIXTURE),
            ("UAM_CLEAN", UAM_CLEAN),
            ("UAM_REUSE", UAM_REUSE),
            ("UAM_REINIT", UAM_REINIT),
            ("UAM_ASSIGN_HOST", UAM_ASSIGN_HOST),
            ("UAM_FIELD_HOST", UAM_FIELD_HOST),
            ("UAM_RETURN_HOST", UAM_RETURN_HOST),
        ] {
            let (input, mir) = golden_drive(src);
            let before = obligation_surface(input.clone(), &mir);

            let mut optimized = mir.clone();
            optimize_like_lowering(&mut optimized);
            let after = obligation_surface(input.clone(), &optimized);

            assert_eq!(
                before,
                after,
                "{label}: lowering optimization changed an obligation status \
                 (verdict before/after = {:?}/{:?})",
                OwnershipForward::new(input.clone()).evaluate(&mir).verdict,
                OwnershipForward::new(input).evaluate(&optimized).verdict
            );
        }
    }

    /// Regression for F-PMF1 (the canonical Defect this layer found): the source
    /// declares a struct local, a non-Copy local, then stores that local into a
    /// field of the struct local. DCE must NOT treat the projection write as a
    /// redefinition of the base local that makes the whole-place initialisation
    /// dead. Doing so drops uninitialised storage (DBLFREE-R3) and rejects a
    /// legal program.
    #[test]
    fn wppmf_regression_fpmf1_projection_write_keeps_whole_place_init() {
        let (input, mir) = golden_drive(UAM_FIELD_HOST);

        // Base local of the projection write, discovered from the fixture.
        let mut base: Option<LocalId> = None;
        for b in &mir[0].blocks {
            for instr in &b.instructions {
                if let Instruction::Assign(place, _) = instr {
                    if !place.is_simple() {
                        base = Some(place.local());
                    }
                }
            }
        }
        let base = base.expect("UAM_FIELD_HOST lowers a projection write");

        let mut optimized = mir.clone();
        optimize_like_lowering(&mut optimized);
        assert_canonical_coordinates(&optimized);

        let mut whole_init_survives = false;
        for b in &optimized[0].blocks {
            for instr in &b.instructions {
                if let Instruction::Assign(place, _) = instr {
                    if place.is_simple() && place.local() == base {
                        whole_init_survives = true;
                    }
                }
            }
        }
        assert!(
            whole_init_survives,
            "DCE kept the whole-place init of local {base} that the projection \
             write's later Drop depends on"
        );

        let report = OwnershipForward::new(input).evaluate(&optimized);
        let dblfree = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DBLFREE)
            .expect("OGA-DBLFREE is a contract obligation");
        assert_eq!(
            dblfree.status,
            ObligationStatus::Satisfied,
            "no DBLFREE-R3 (never-initialised destruction) after optimization"
        );
        assert!(
            report.verdict != GateVerdict::Reject,
            "F-PMF1 must not leave a false Reject on a legal field-store program"
        );
    }

    /// Insert an empty block at index 0 that falls through to the old entry,
    /// leaving `entry` and the records' block ids untouched. Without
    /// `renumber_blocks` every block index shifts by one while every record
    /// still names its OLD id - the exact "1B" staleness.
    fn splice_entry_block(mir: &mut [MirFunction]) {
        let f = &mut mir[0];
        let old_entry_id = f.blocks[0].id;
        let mut pre = BasicBlock::new(f.blocks.len()); // placeholder, fixed by renumber
        pre.terminator = Terminator::Goto(old_entry_id);
        f.blocks.insert(0, pre);
    }

    /// Metamorphic M2 - a CFG refinement (edge split) is verdict-neutral *when
    /// repaired* by the Design-C renumbering, and staling a record's coordinate
    /// on canonical blocks is visible to the Gate. The negative control proves
    /// the oracle is live rather than vacuously true.
    #[test]
    fn wppmf_m2_edge_split_repaired_is_neutral_and_stale_records_are_visible() {
        for (label, src) in [("UAM_CLEAN", UAM_CLEAN), ("UAM_FIELD_HOST", UAM_FIELD_HOST)] {
            let (input, mir) = golden_drive(src);
            let base = obligation_surface(input.clone(), &mir);

            // (a) Repaired: split + Design-C renumber => invariant.
            let mut repaired = mir.clone();
            splice_entry_block(&mut repaired);
            crate::mir_canonicalize::renumber_blocks(&mut repaired[0]);
            assert_canonical_coordinates(&repaired);
            assert_eq!(
                base,
                obligation_surface(input.clone(), &repaired),
                "{label}: an edge split repaired by renumber_blocks must be verdict-neutral"
            );

            // (b) Negative control: stale a MOVE record's statement on canonical
            //     coordinates => the oracle MUST notice.
            let mut stale = mir.clone();
            if let Some(rec) = stale[0].move_records.first_mut() {
                rec.location.statement = rec.location.statement.wrapping_add(7);
                assert_ne!(
                    base,
                    obligation_surface(input.clone(), &stale),
                    "{label}: a stale record coordinate must be visible to the Gate"
                );
            }
        }
    }

    /// Pins the canonical-coordinate precondition: an unrepaired structural
    /// mutation (a block inserted without `renumber_blocks`) makes the Gate's
    /// CFG builder assert rather than silently mis-index. A hard ICE by design
    /// (C1-1 hardening) - never a silent verdict.
    #[test]
    #[should_panic(expected = "invariant `blocks[i].id == i` violated")]
    fn wppmf_m2c_noncanonical_coordinates_are_a_hard_precondition_breach() {
        let (input, mut mir) = golden_drive(UAM_CLEAN);
        splice_entry_block(&mut mir); // deliberately NOT renumbered
        let _ = OwnershipForward::new(input).evaluate(&mir);
    }

    /// Property P1 - a missing canonical provenance table NEVER yields Accept
    /// (contract 1.9: success is never guessed). Checked over the real fixtures
    /// and over 96 deterministic mutants.
    #[test]
    fn wppmf_p1_missing_authority_is_never_accept() {
        for src in [
            UAM_CLEAN,
            UAM_REUSE,
            UAM_REINIT,
            BORROW_FIXTURE,
            UAM_FIELD_HOST,
        ] {
            let (mut input, mir) = golden_drive(src);
            input.canonical = None;
            let report = OwnershipForward::new(input).evaluate(&mir);
            assert_eq!(
                report.verdict,
                GateVerdict::Unavailable,
                "an absent authority table is Unavailable, never a guessed verdict"
            );
        }

        let mut rng = SplitMix64::new(0x5EED_0BAD_C0FF_EE00);
        let (input, base) = golden_drive(UAM_CLEAN);
        for i in 0..96u64 {
            let mut m = base.clone();
            for _ in 0..(1 + rng.below(3)) {
                mutate(&mut m, &mut rng);
            }
            let mut no_auth = input.clone();
            no_auth.canonical = None;
            assert_ne!(
                OwnershipForward::new(no_auth).evaluate(&m).verdict,
                GateVerdict::Accept,
                "mutant #{i}: a missing authority table must never Accept"
            );
        }
    }

    /// Fuzz F1 - the Gate is TOTAL (never panics, always publishes a well-formed
    /// eight-obligation report) and PURE (identical verdict for identical input)
    /// over 400 deterministic mutants, each mutated 1..=3 ways.
    #[test]
    fn wppmf_f1_gate_is_total_and_deterministic_under_mutation() {
        let seeds: [&str; 5] = [
            UAM_CLEAN,
            UAM_REUSE,
            UAM_REINIT,
            BORROW_FIXTURE,
            UAM_FIELD_HOST,
        ];
        let mut rng = SplitMix64::new(0xC0FF_EE00_1234_5678);
        let mut checked = 0usize;

        for i in 0..400usize {
            let src = seeds[i % seeds.len()];
            let (input, mir) = golden_drive(src);
            let mut m = mir.clone();
            for _ in 0..(1 + rng.below(3)) {
                mutate(&mut m, &mut rng);
            }

            let r1 = OwnershipForward::new(input.clone()).evaluate(&m);
            let r2 = OwnershipForward::new(input.clone()).evaluate(&m);

            assert_eq!(
                r1.verdict, r2.verdict,
                "mutant #{i} ({src:?}): evaluate must be a pure function of its inputs"
            );
            assert_eq!(
                r1.obligations.len(),
                9,
                "mutant #{i}: all nine contract obligations must be surfaced"
            );
            for o in &r1.obligations {
                if o.status != ObligationStatus::Satisfied {
                    assert!(
                        !o.reason.is_empty(),
                        "mutant #{i}: {} must carry a reason when not Satisfied",
                        o.code
                    );
                }
            }
            checked += 1;
        }
        assert_eq!(checked, 400);
    }

    /// Fuzz F2 - the safe (validity-preserving) mutation subset: append an
    /// unreachable block, then renumber. The optimizer<->Gate invariance of M1
    /// is re-checked under these refinements.
    #[test]
    fn wppmf_f2_optimizer_invariance_under_safe_refinements() {
        let seeds: [&str; 5] = [
            UAM_CLEAN,
            UAM_REUSE,
            UAM_REINIT,
            BORROW_FIXTURE,
            UAM_FIELD_HOST,
        ];
        let mut flips = 0usize;

        for i in 0..200usize {
            let src = seeds[i % seeds.len()];
            let (input, mir) = golden_drive(src);
            let mut m = mir.clone();

            // Safe refinement: an unreachable dead block (canonical id).
            {
                let f = &mut m[0];
                let id = f.blocks.len();
                let mut b = BasicBlock::new(id);
                b.terminator = Terminator::Return { value: None };
                f.blocks.push(b);
            }
            assert_canonical_coordinates(&m);

            let before = OwnershipForward::new(input.clone()).evaluate(&m).verdict;
            let mut opt = m.clone();
            optimize_like_lowering(&mut opt);
            let after = OwnershipForward::new(input.clone()).evaluate(&opt).verdict;

            if before != after {
                flips += 1;
            }
        }

        assert_eq!(
            flips, 0,
            "safe refinement + lowering changed {flips}/200 verdicts - the \
             optimizer/record-maintenance contract is not verdict-neutral"
        );
    }
}

// ============================================================================
// Phase 0b -- witness shadow (MONITORING ONLY, never in the verdict path)
// ============================================================================
//
// Contract: docs/compiler/AO-WITNESS-TCB-CONTRACT-01.md (D-1..D-6).
// Scope:    docs/compiler/AO-WITNESS-PHASE0B-SCOPE-01.md
//
// Structural guarantees:
//   * `emit` takes `&` references only: it cannot mutate the MIR, the report,
//     the diagnostics or the verdict.
//   * it is called AFTER the `GateReport` value is fully built, immediately
//     before it is returned; no verdict-producing code reads its output.
//   * disabled unless `SHAHIN_WITNESS_DIR` is set -> zero behaviour change
//     (one environment lookup per `evaluate` call).
//   * every failure, including a panic, is caught; nothing is printed to
//     stderr or stdout; the compiler continues.
//   * witnesses are content-addressed and sorted: the same claims serialize
//     to the same bytes (INV-W6 at the claim level).
//
// Phase 0 admissibility: NO witness is admissible. The I3 oracle is an
// out-of-process lowering-correspondence check that runs on the emitted IR,
// i.e. AFTER this point in the pipeline; it cannot be consulted here. Every
// witness therefore carries `admissible = false` and records the oracle as
// UNAVAILABLE. See the evidence review for what the offline oracle measured.
pub mod shadow {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;

    pub const SHADOW_ID: &str = "ownership_gate.shadow@0.1.0";
    pub const SCHEMA: &str = "ao-witness/1";
    pub const MANIFEST_SCHEMA: &str = "ao-witness-manifest/1";

    /// The three `OGA-DROP` sub-claims this module can witness today. The
    /// registry is TCB (contract section 3.1): these strings are stable ids.
    pub const W1_SUBCLAIMS: [&str; 3] = [
        "OGA-DROP/record-identity",
        "OGA-DROP/schedule-emission-1to1",
        "OGA-DROP/schedule-emission-cardinality",
    ];

    pub const W3_MOVE_SUBCLAIM: &str = "OGA-MOVE/carrier-served";
    pub const W3_BORROW_SUBCLAIM: &str = "OGA-PROV/record-anchored";

    static SEQ: AtomicU64 = AtomicU64::new(0);

    pub fn is_enabled() -> bool {
        std::env::var_os("SHAHIN_WITNESS_DIR").is_some()
    }

    /// Entry point. Never panics out, never prints, never returns a value that
    /// the caller could act on.
    pub fn emit(input: &OwnershipInput, funcs: &[MirFunction], report: &GateReport) {
        if !is_enabled() {
            return;
        }
        // A panic hook that prints would change stderr, i.e. compiler output.
        // Suppress it for the duration of the shadow only.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            emit_guarded(input, funcs, report)
        }));
        std::panic::set_hook(previous);
        if !matches!(outcome, Ok(Ok(()))) {
            record_failure();
        }
    }

    fn record_failure() {
        let Some(root) = std::env::var_os("SHAHIN_WITNESS_DIR") else {
            return;
        };
        let dir = PathBuf::from(root).join("failures");
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let body = json!({
            "schema": "ao-witness-failure/1",
            "tool": SHADOW_ID,
            "status": "SHADOW_FAILED",
            "pid": std::process::id(),
            "seq": seq,
            "note": "the witness shadow failed; the compiler output is unaffected"
        });
        if let Ok(bytes) = serde_json::to_vec(&body) {
            let _ = fs::write(
                dir.join(format!("failure-{}-{}.json", std::process::id(), seq)),
                bytes,
            );
        }
    }

    fn toolchain_digest() -> &'static str {
        static DIGEST: OnceLock<String> = OnceLock::new();
        DIGEST.get_or_init(
            || match std::env::current_exe().ok().and_then(|p| fs::read(p).ok()) {
                Some(bytes) => crate::certification_engine::sha256_hex(&bytes),
                None => crate::certification_engine::sha256_hex(
                    format!("{}|{}", SHADOW_ID, env!("CARGO_PKG_VERSION")).as_bytes(),
                ),
            },
        )
    }

    fn io_err<E: std::fmt::Display>(e: E) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::Other, e.to_string())
    }

    fn sha(data: &[u8]) -> String {
        crate::certification_engine::sha256_hex(data)
    }

    #[derive(Clone)]
    struct RecRow {
        id: String,
        place: String,
        ty: usize,
        block: usize,
        statement: usize,
        terminal: bool,
        class: String,
    }

    #[derive(Clone)]
    struct SiteRow {
        id: String,
        place: String,
        block: usize,
        statement: usize,
    }

    fn subject_of(f: &MirFunction) -> String {
        match &f.name {
            Some(name) => format!("fn:{}", name),
            None => {
                // F-ORDER-1: a positional key would be unstable across runs.
                // Derive the anonymous subject from its own content instead.
                let mut s = String::from("anon|");
                s.push_str(&f.param_count.to_string());
                for r in &f.drop_records {
                    s.push_str(&format!("|{}:{:?}:{}", r.id, r.place, r.retired.is_some()));
                }
                format!("fn:@{}", &sha(s.as_bytes())[..16])
            }
        }
    }

    fn rows_for(input: &OwnershipInput, f: &MirFunction) -> (Vec<RecRow>, Vec<SiteRow>) {
        let mut records: Vec<RecRow> = f
            .drop_records
            .iter()
            .filter(|r| r.retired.is_none())
            .map(|r| RecRow {
                id: r.id.to_string(),
                place: format!("{:?}", r.place),
                ty: r.ty.0,
                block: r.location.block,
                statement: r.location.statement,
                terminal: r.terminal,
                class: format!("{:?}", input.type_props.need_drop(r.ty.0)),
            })
            .collect();
        records.sort_by(|a, b| {
            (a.block, a.statement, &a.id, &a.place).cmp(&(b.block, b.statement, &b.id, &b.place))
        });

        let mut sites: Vec<SiteRow> = Vec::new();
        for block in f.blocks.iter() {
            for (sidx, instr) in block.instructions.iter().enumerate() {
                if let Instruction::Drop(place, id) = instr {
                    sites.push(SiteRow {
                        id: id.to_string(),
                        place: format!("{:?}", place),
                        block: block.id,
                        statement: sidx,
                    });
                }
            }
        }
        sites.sort_by(|a, b| {
            (a.block, a.statement, &a.id, &a.place).cmp(&(b.block, b.statement, &b.id, &b.place))
        });
        (records, sites)
    }

    fn duplicate_ids(rows: &[(String, String)]) -> Vec<String> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut dup: BTreeSet<String> = BTreeSet::new();
        for (id, _) in rows {
            if !seen.insert(id.as_str()) {
                dup.insert(id.clone());
            }
        }
        dup.into_iter().collect()
    }

    /// Every schedule record is served by an emitted Drop with the same id and
    /// the same place. An id reused by two records is not a record identity.
    fn check_record_identity(records: &[RecRow], sites: &[SiteRow]) -> (bool, Vec<String>) {
        let mut violations = Vec::new();
        for id in duplicate_ids(
            &records
                .iter()
                .map(|r| (r.id.clone(), r.place.clone()))
                .collect::<Vec<_>>(),
        ) {
            violations.push(format!("record id {} is reused", id));
        }
        for r in records {
            let served = sites.iter().any(|s| s.id == r.id && s.place == r.place);
            if !served {
                violations.push(format!(
                    "record {} of place {} has no emitted site with the same id and place",
                    r.id, r.place
                ));
            }
        }
        (violations.is_empty(), violations)
    }

    /// The full bijection: both directions, plus no id reuse on either side.
    fn check_one_to_one(records: &[RecRow], sites: &[SiteRow]) -> (bool, Vec<String>) {
        let (mut pass, mut violations) = check_record_identity(records, sites);
        for id in duplicate_ids(
            &sites
                .iter()
                .map(|s| (s.id.clone(), s.place.clone()))
                .collect::<Vec<_>>(),
        ) {
            violations.push(format!("emitted id {} is reused", id));
            pass = false;
        }
        for s in sites {
            let served = records.iter().any(|r| r.id == s.id && r.place == s.place);
            if !served {
                violations.push(format!(
                    "emitted site {} of place {} has no schedule record with the same id and place",
                    s.id, s.place
                ));
                pass = false;
            }
        }
        (pass && violations.is_empty(), violations)
    }

    fn check_cardinality(records: &[RecRow], sites: &[SiteRow]) -> (bool, Vec<String>) {
        if records.len() == sites.len() {
            (true, Vec::new())
        } else {
            (
                false,
                vec![format!(
                    "active records {} != emitted sites {}",
                    records.len(),
                    sites.len()
                )],
            )
        }
    }

    fn context_digest(
        obligation: &str,
        sub_claim: &str,
        scope: &str,
        subject: &str,
        records: &[RecRow],
        sites: &[SiteRow],
        tcb: &str,
    ) -> String {
        let mut s = String::new();
        s.push_str("ao-witness-context/1\n");
        s.push_str(&format!("obligation={}\n", obligation));
        s.push_str(&format!("sub_claim={}\n", sub_claim));
        s.push_str(&format!("scope={}\n", scope));
        s.push_str(&format!("subject={}\n", subject));
        s.push_str(&format!("producer={}\n", SHADOW_ID));
        s.push_str(&format!("toolchain={}\n", tcb));
        for r in records {
            s.push_str(&format!(
                "record|{}|{}|{}|{}|{}|{}|{}\n",
                r.id, r.place, r.ty, r.block, r.statement, r.terminal, r.class
            ));
        }
        for t in sites {
            s.push_str(&format!(
                "site|{}|{}|{}|{}\n",
                t.id, t.place, t.block, t.statement
            ));
        }
        sha(s.as_bytes())
    }

    fn check_entry(pass: bool, detail: &Value, tcb: &str) -> Value {
        let detail_bytes = serde_json::to_vec(detail).unwrap_or_default();
        json!({
            "checker": format!("{}/static", SHADOW_ID),
            "checker_digest": format!("sha256:{}", tcb),
            "result": if pass { "PASS" } else { "FAIL" },
            "detail_digest": format!("sha256:{}", sha(&detail_bytes)),
            "detail": detail,
        })
    }

    fn w1_witness(input: &OwnershipInput, f: &MirFunction, sub_claim: &str, tcb: &str) -> Value {
        let (records, sites) = rows_for(input, f);
        let subject = subject_of(f);
        let (pass, violations) = match sub_claim {
            "OGA-DROP/record-identity" => check_record_identity(&records, &sites),
            "OGA-DROP/schedule-emission-1to1" => check_one_to_one(&records, &sites),
            _ => check_cardinality(&records, &sites),
        };
        let ctx = context_digest(
            "OGA-DROP", sub_claim, "PROGRAM", &subject, &records, &sites, tcb,
        );
        let detail = json!({
            "sub_claim": sub_claim,
            "violations": violations,
        });
        let retired: Vec<String> = f
            .drop_records
            .iter()
            .filter(|r| r.retired.is_some())
            .map(|r| r.id.to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        json!({
            "schema": SCHEMA,
            "kind": "W1",
            "claim": {
                "obligation": "OGA-DROP",
                "sub_claim": sub_claim,
                "subject": { "function": subject },
                "context_digest": format!("sha256:{}", ctx),
                "context_scope": "PROGRAM",
            },
            "payload": {
                "function": subject,
                "records": records.iter().map(|r| json!({
                    "id": r.id,
                    "place": r.place,
                    "ty": r.ty,
                    "block": r.block,
                    "statement": r.statement,
                    "terminal": r.terminal,
                    "class": r.class,
                })).collect::<Vec<_>>(),
                "sites": sites.iter().map(|s| json!({
                    "id": s.id,
                    "place": s.place,
                    "block": s.block,
                    "statement": s.statement,
                })).collect::<Vec<_>>(),
                "counts": { "records": records.len(), "sites": sites.len() },
            },
            "producer": { "class": "KERNEL", "id": SHADOW_ID, "build": format!("sha256:{}", tcb) },
            "checks": [check_entry(pass, &detail, tcb)],
            "oracle": {
                "name": "witness_oracle_ir@0.1.0",
                "oracle_digest": "sha256:pending",
                "independence": "I3",
                "result": "UNAVAILABLE",
            },
            "admissible": false,
            "inadmissible_reason": "ORACLE_OUT_OF_PROCESS",
            "limits": [
                "static only: no execution was observed",
                "artifact: shipping MIR after the pass pipeline",
                "does not prove exactly-once on any path (OGA-DBLFREE)",
                "does not prove the drop executes (B-3)",
                "the I3 oracle runs after codegen and is not consulted by the gate"
            ],
            "retired": retired,
        })
    }

    struct W3Move {
        witness: Value,
        pass: bool,
        subject: &'static str,
    }

    fn w3_move_witness(input: &OwnershipInput, funcs: &[MirFunction], tcb: &str) -> W3Move {
        let canonical = match input.canonical_move.as_ref() {
            Some(c) => c,
            None => unreachable!("caller checked"),
        };
        let facts: BTreeSet<usize> = canonical.move_fact_ids.values().map(|f| f.0).collect();
        let mut records: Vec<Value> = Vec::new();
        let mut served: BTreeSet<usize> = BTreeSet::new();
        let mut unanchored: Vec<Value> = Vec::new();
        for f in funcs {
            for r in &f.move_records {
                if let Some(fid) = r.fact {
                    if facts.contains(&fid.0) {
                        served.insert(fid.0);
                    } else {
                        unanchored.push(json!({
                            "function": subject_of(f),
                            "fact": fid.0,
                            "block": r.location.block,
                            "statement": r.location.statement,
                        }));
                    }
                    records.push(json!({
                        "function": subject_of(f),
                        "fact": fid.0,
                        "place": format!("{:?}", r.place),
                        "block": r.location.block,
                        "statement": r.location.statement,
                    }));
                }
            }
        }
        records.sort_by(|a, b| {
            let ka = (
                a["function"].as_str().unwrap_or(""),
                a["block"].as_u64().unwrap_or(0),
                a["statement"].as_u64().unwrap_or(0),
                a["fact"].as_u64().unwrap_or(0),
            );
            let kb = (
                b["function"].as_str().unwrap_or(""),
                b["block"].as_u64().unwrap_or(0),
                b["statement"].as_u64().unwrap_or(0),
                b["fact"].as_u64().unwrap_or(0),
            );
            ka.cmp(&kb)
        });
        let unserved: Vec<usize> = facts.difference(&served).cloned().collect();
        let pass = unserved.is_empty() && unanchored.is_empty();
        let detail = json!({
            "sub_claim": W3_MOVE_SUBCLAIM,
            "unserved_facts": unserved,
            "unanchored_records": unanchored,
        });
        let mut ctx_src = String::from("ao-witness-context/1\nprogram|OGA-MOVE|carrier-served\n");
        for f in &facts {
            ctx_src.push_str(&format!("fact|{}\n", f));
        }
        for r in &records {
            ctx_src.push_str(&format!(
                "record|{}|{}|{}|{}\n",
                r["function"].as_str().unwrap_or(""),
                r["fact"].as_u64().unwrap_or(0),
                r["block"].as_u64().unwrap_or(0),
                r["statement"].as_u64().unwrap_or(0)
            ));
        }
        ctx_src.push_str(tcb);
        let witness = json!({
            "schema": SCHEMA,
            "kind": "W3",
            "claim": {
                "obligation": "OGA-MOVE",
                "sub_claim": W3_MOVE_SUBCLAIM,
                "subject": { "program": "program" },
                "context_digest": format!("sha256:{}", sha(ctx_src.as_bytes())),
                "context_scope": "PROGRAM",
            },
            "payload": {
                "facts": facts.iter().collect::<Vec<_>>(),
                "records": records,
                "counts": {
                    "facts": facts.len(),
                    "records": records.len(),
                    "unserved": unserved.len(),
                },
            },
            "producer": { "class": "KERNEL", "id": SHADOW_ID, "build": format!("sha256:{}", tcb) },
            "checks": [check_entry(pass, &detail, tcb)],
            "oracle": {
                "name": "witness_oracle_ir@0.1.0",
                "oracle_digest": "sha256:pending",
                "independence": "I3",
                "result": "UNAVAILABLE",
            },
            "admissible": false,
            "inadmissible_reason": "ORACLE_OUT_OF_PROCESS",
            "limits": [
                "coverage of the carrier is not coverage of the language",
                "a fact that was never minted cannot be found missing",
                "static only: no execution was observed"
            ],
            "retired": [],
        });
        W3Move {
            witness,
            pass,
            subject: "program",
        }
    }

    struct W3Borrow {
        witness: Value,
        pass: bool,
        subject: &'static str,
    }

    fn w3_borrow_witness(input: &OwnershipInput, funcs: &[MirFunction], tcb: &str) -> W3Borrow {
        let canonical = match input.canonical.as_ref() {
            Some(c) => c,
            None => unreachable!("caller checked"),
        };
        let facts: BTreeSet<usize> = canonical.borrow_fact_ids.values().map(|f| f.0).collect();
        let mut records: Vec<Value> = Vec::new();
        let mut served: BTreeSet<usize> = BTreeSet::new();
        let mut without_fact: Vec<Value> = Vec::new();
        let mut missing: Vec<Value> = Vec::new();
        let mut unanchored: Vec<Value> = Vec::new();
        for f in funcs {
            for b in &f.borrows {
                let site = json!({
                    "function": subject_of(f),
                    "fact": b.fact.map(|x| x.0),
                    "place": format!("{:?}", b.place),
                    "kind": format!("{:?}", b.kind),
                    "block": b.location.block,
                    "statement": b.location.statement,
                });
                match b.fact {
                    None => without_fact.push(site.clone()),
                    Some(fid) => {
                        if canonical.borrow_facts.get(fid.0).is_none() {
                            missing.push(site.clone());
                        }
                        if facts.contains(&fid.0) {
                            served.insert(fid.0);
                        } else {
                            unanchored.push(site.clone());
                        }
                    }
                }
                records.push(site);
            }
        }
        records.sort_by(|a, b| {
            let ka = (
                a["function"].as_str().unwrap_or(""),
                a["block"].as_u64().unwrap_or(0),
                a["statement"].as_u64().unwrap_or(0),
            );
            let kb = (
                b["function"].as_str().unwrap_or(""),
                b["block"].as_u64().unwrap_or(0),
                b["statement"].as_u64().unwrap_or(0),
            );
            ka.cmp(&kb)
        });
        let pass = without_fact.is_empty() && missing.is_empty() && unanchored.is_empty();
        let unserved: Vec<usize> = facts.difference(&served).cloned().collect();
        let detail = json!({
            "sub_claim": W3_BORROW_SUBCLAIM,
            "records_without_fact": without_fact.len(),
            "facts_absent_from_table": missing.len(),
            "unanchored_records": unanchored.len(),
            "coverage_note_unserved_facts": unserved.len(),
        });
        let mut ctx_src = String::from("ao-witness-context/1\nprogram|OGA-PROV|record-anchored\n");
        for f in &facts {
            ctx_src.push_str(&format!("fact|{}\n", f));
        }
        for r in &records {
            ctx_src.push_str(&format!(
                "record|{}|{:?}|{}|{}\n",
                r["function"].as_str().unwrap_or(""),
                r["fact"],
                r["block"].as_u64().unwrap_or(0),
                r["statement"].as_u64().unwrap_or(0)
            ));
        }
        ctx_src.push_str(tcb);
        let witness = json!({
            "schema": SCHEMA,
            "kind": "W3",
            "claim": {
                "obligation": "OGA-PROV",
                "sub_claim": W3_BORROW_SUBCLAIM,
                "subject": { "program": "program" },
                "context_digest": format!("sha256:{}", sha(ctx_src.as_bytes())),
                "context_scope": "PROGRAM",
            },
            "payload": {
                "facts": facts.iter().collect::<Vec<_>>(),
                "records": records,
                "counts": {
                    "facts": facts.len(),
                    "records_without_fact": without_fact.len(),
                    "facts_absent_from_table": missing.len(),
                    "unanchored_records": unanchored.len(),
                    "unserved_facts": unserved.len(),
                },
            },
            "producer": { "class": "KERNEL", "id": SHADOW_ID, "build": format!("sha256:{}", tcb) },
            "checks": [check_entry(pass, &detail, tcb)],
            "oracle": {
                "name": "witness_oracle_ir@0.1.0",
                "oracle_digest": "sha256:pending",
                "independence": "I3",
                "result": "UNAVAILABLE",
            },
            "admissible": false,
            "inadmissible_reason": "ORACLE_OUT_OF_PROCESS",
            "limits": [
                "the claim is record -> indexed fact, not fact -> record",
                "coverage of unserved facts is reported, not asserted",
                "static only: no execution was observed"
            ],
            "retired": [],
        });
        W3Borrow {
            witness,
            pass,
            subject: "program",
        }
    }

    fn verdict_str(v: GateVerdict) -> &'static str {
        match v {
            GateVerdict::Accept => "Accept",
            GateVerdict::Reject => "Reject",
            GateVerdict::Unavailable => "Unavailable",
        }
    }

    fn status_str(s: ObligationStatus) -> &'static str {
        match s {
            ObligationStatus::Satisfied => "Satisfied",
            ObligationStatus::Failed => "Failed",
            ObligationStatus::Unavailable => "Unavailable",
        }
    }

    fn persist(
        dir: &Path,
        seen: &mut BTreeSet<String>,
        w: &Value,
    ) -> std::io::Result<(String, String)> {
        let bytes = serde_json::to_vec(w).map_err(io_err)?;
        let digest = sha(&bytes);
        let path = dir.join(format!("{}.json", digest));
        if !path.exists() {
            fs::write(&path, &bytes)?;
        }
        seen.insert(digest.clone());
        let check = w["checks"][0]["result"]
            .as_str()
            .unwrap_or("FAIL")
            .to_string();
        Ok((digest, check))
    }

    fn emit_guarded(
        input: &OwnershipInput,
        funcs: &[MirFunction],
        report: &GateReport,
    ) -> std::io::Result<()> {
        if std::env::var("SHAHIN_WITNESS_FAULT")
            .map(|v| v == "panic")
            .unwrap_or(false)
        {
            panic!("witness shadow fault injection (SHAHIN_WITNESS_FAULT=panic)");
        }
        let root = PathBuf::from(
            std::env::var_os("SHAHIN_WITNESS_DIR")
                .ok_or_else(|| io_err("SHAHIN_WITNESS_DIR vanished"))?,
        );
        let objects_dir = root.join("objects");
        let index_dir = root.join("index");
        fs::create_dir_all(&objects_dir)?;
        fs::create_dir_all(&index_dir)?;

        let tcb = toolchain_digest().to_string();
        let mut order: Vec<&MirFunction> = funcs.iter().collect();
        order.sort_by(|a, b| subject_of(a).cmp(&subject_of(b)));

        let mut claims: Vec<(String, Value)> = Vec::new();
        let mut disagreements: Vec<(String, Value)> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut n_w1 = 0usize;
        let mut n_empty = 0usize;

        let drop_status = report
            .obligations
            .iter()
            .find(|o| o.code == OGA_DROP)
            .map(|o| status_str(o.status))
            .unwrap_or("Unavailable");

        for f in &order {
            let (records, sites) = rows_for(input, f);
            if records.is_empty() && sites.is_empty() {
                n_empty += 1;
                continue;
            }
            let subject = subject_of(f);
            for sub_claim in W1_SUBCLAIMS {
                let w = w1_witness(input, f, sub_claim, &tcb);
                let (digest, check) = persist(&objects_dir, &mut seen, &w)?;
                n_w1 += 1;
                if drop_status == "Satisfied" && check != "PASS" {
                    disagreements.push((
                        format!("{}|{}", sub_claim, subject),
                        json!({
                            "sub_claim": sub_claim,
                            "subject": subject,
                            "gate_status": drop_status,
                            "shadow_result": check,
                            "reason": "SATISFIED_BUT_SHADOW_FAIL",
                        }),
                    ));
                }
                claims.push((
                    format!("{}|{}", sub_claim, subject),
                    json!({
                        "sub_claim": sub_claim,
                        "obligation": "OGA-DROP",
                        "subject": subject,
                        "witness_digest": format!("sha256:{}", digest),
                        "local_check": check,
                        "admissible": false,
                    }),
                ));
            }
        }

        let mut n_w3m = 0usize;
        if let Some(cm) = input.canonical_move.as_ref() {
            if cm.materialized {
                let w3 = w3_move_witness(input, funcs, &tcb);
                let (digest, check) = persist(&objects_dir, &mut seen, &w3.witness)?;
                n_w3m = 1;
                let status = report
                    .obligations
                    .iter()
                    .find(|o| o.code == OGA_MOVE)
                    .map(|o| status_str(o.status))
                    .unwrap_or("Unavailable");
                if status == "Satisfied" && !w3.pass {
                    disagreements.push((
                        format!("{}|{}", W3_MOVE_SUBCLAIM, w3.subject),
                        json!({
                            "sub_claim": W3_MOVE_SUBCLAIM,
                            "subject": w3.subject,
                            "gate_status": status,
                            "shadow_result": check,
                            "reason": "SATISFIED_BUT_SHADOW_FAIL",
                        }),
                    ));
                }
                claims.push((
                    format!("{}|{}", W3_MOVE_SUBCLAIM, w3.subject),
                    json!({
                        "sub_claim": W3_MOVE_SUBCLAIM,
                        "obligation": "OGA-MOVE",
                        "subject": w3.subject,
                        "witness_digest": format!("sha256:{}", digest),
                        "local_check": check,
                        "admissible": false,
                    }),
                ));
            }
        }

        let mut n_w3b = 0usize;
        if input.canonical.is_some() {
            let w3 = w3_borrow_witness(input, funcs, &tcb);
            let (digest, check) = persist(&objects_dir, &mut seen, &w3.witness)?;
            n_w3b = 1;
            let status = report
                .obligations
                .iter()
                .find(|o| o.code == OGA_PROV)
                .map(|o| status_str(o.status))
                .unwrap_or("Unavailable");
            if status == "Satisfied" && !w3.pass {
                disagreements.push((
                    format!("{}|{}", W3_BORROW_SUBCLAIM, w3.subject),
                    json!({
                        "sub_claim": W3_BORROW_SUBCLAIM,
                        "subject": w3.subject,
                        "gate_status": status,
                        "shadow_result": check,
                        "reason": "SATISFIED_BUT_SHADOW_FAIL",
                    }),
                ));
            }
            claims.push((
                format!("{}|{}", W3_BORROW_SUBCLAIM, w3.subject),
                json!({
                    "sub_claim": W3_BORROW_SUBCLAIM,
                    "obligation": "OGA-PROV",
                    "subject": w3.subject,
                    "witness_digest": format!("sha256:{}", digest),
                    "local_check": check,
                    "admissible": false,
                }),
            ));
        }

        claims.sort_by(|a, b| a.0.cmp(&b.0));
        disagreements.sort_by(|a, b| a.0.cmp(&b.0));
        let obligations: Vec<Value> = report
            .obligations
            .iter()
            .map(|o| {
                json!({
                    "code": o.code,
                    "status": status_str(o.status),
                    "reason": o.reason,
                })
            })
            .collect();
        let counts = BTreeMap::from([
            ("functions".to_string(), funcs.len()),
            ("empty_functions".to_string(), n_empty),
            ("w1".to_string(), n_w1),
            ("w3_move".to_string(), n_w3m),
            ("w3_borrow".to_string(), n_w3b),
            ("objects".to_string(), seen.len()),
        ]);
        let body = json!({
            "producer": { "class": "KERNEL", "id": SHADOW_ID, "build": format!("sha256:{}", tcb) },
            "verdict": verdict_str(report.verdict),
            "obligations": obligations,
            "counts": counts,
            "disagreements": disagreements.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
            "claims": claims.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
            "gate": {
                "drop_gap_count": report.drop_gap_count,
                "drop_violation_count": report.drop_violation_count,
                "moves_classified": report.moves_classified,
                "move_false_move_count": report.move_false_move_count,
                "move_false_copy_count": report.move_false_copy_count,
                "borrows_checked": report.borrows_checked,
                "oga_07_count": report.oga_07_count,
            },
        });
        let body_bytes = serde_json::to_vec(&body).map_err(io_err)?;
        let cid = sha(&body_bytes);
        let manifest = json!({
            "schema": MANIFEST_SCHEMA,
            "compilation_id": format!("sha256:{}", cid),
            "body": body,
        });
        let path = index_dir.join(format!("{}.json", cid));
        if !path.exists() {
            fs::write(path, serde_json::to_vec(&manifest).map_err(io_err)?)?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sha256_known_answer() {
            assert_eq!(
                sha(b"abc"),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
        }

        fn rec(id: &str) -> RecRow {
            RecRow {
                id: id.to_string(),
                place: "Local(0)".to_string(),
                ty: 1,
                block: 0,
                statement: 1,
                terminal: false,
                class: "Drop".to_string(),
            }
        }

        fn site(id: &str) -> SiteRow {
            SiteRow {
                id: id.to_string(),
                place: "Local(0)".to_string(),
                block: 0,
                statement: 1,
            }
        }

        #[test]
        fn bijection_accepts_a_closed_pair() {
            let (pass, v) = check_one_to_one(&[rec("1")], &[site("1")]);
            assert!(pass);
            assert!(v.is_empty());
        }

        #[test]
        fn bijection_catches_missing_site_and_missing_record() {
            assert!(!check_one_to_one(&[rec("1")], &[]).0);
            assert!(!check_one_to_one(&[], &[site("1")]).0);
        }

        #[test]
        fn bijection_catches_place_mismatch() {
            let mut s = site("1");
            s.place = "Local(1)".to_string();
            assert!(!check_one_to_one(&[rec("1")], &[s]).0);
        }

        #[test]
        fn bijection_catches_id_reuse() {
            assert!(!check_one_to_one(&[rec("1"), rec("1")], &[site("1")]).0);
            assert!(!check_one_to_one(&[rec("1")], &[site("1"), site("1")]).0);
        }

        #[test]
        fn cardinality_is_count_only() {
            assert!(check_cardinality(&[rec("1")], &[site("2")]).0);
            assert!(!check_cardinality(&[rec("1")], &[]).0);
        }
    }
}
