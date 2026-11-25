//! # MIR - Mid-Level Intermediate Representation
//!
//! This module defines the MIR structures used for borrow checking and optimization.
//! Based on rustc's MIR design.

use crate::type_id::{make_compiler_type_id, CompilerTypeId};
use std::collections::HashMap;

/// ID types for efficiency (like rustc)
pub type LocalId = usize;
pub type FieldId = u32;
pub type BorrowId = usize;
pub type RegionId = usize;
pub type BlockId = usize;
/// Stable identity of a destruction site (an `Instruction::Drop`).
///
/// Minted exactly once, at the authoritative schedule-commit point `S*`
/// (`AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01`, Design B), and carried on the
/// instruction across every permitted transformation so `OGA-DROP`'s 1:1
/// schedule↔emission audit can match by identity rather than by coordinates.
/// A placeholder (`DROP_ID_UNASSIGNED`) is used by construction sites that
/// precede `S*`; `commit_drop_schedule` reassigns every id at `S*`.
pub type DropId = usize;

/// Placeholder id for a `Instruction::Drop` constructed before the schedule is
/// committed at `S*`. Never authoritative: `commit_drop_schedule` mints the
/// real ids. Kept distinct from every minted id (minting starts at 0, this is
/// `usize::MAX`) so a pre-commit drop can never be mistaken for a committed one.
pub const DROP_ID_UNASSIGNED: DropId = usize::MAX;

// ============================================================================
// Place - Location in memory that can be borrowed or moved
// ============================================================================

/// Place represents a memory location (like rustc's Place)
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub enum Place {
    Local {
        local: LocalId,
        /// Projections are "flattened" - i.e., complex indices are pre-computed
        projection: Vec<Projection>,
    },
}

/// إسقاط (Projection) للوصول إلى الحقول والعناصر
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub enum Projection {
    /// الوصول إلى حقل: x.f
    Field(FieldId),
    /// الوصول إلى عنصر بمؤشر متغير: x[i]
    Index(LocalId),
    /// الوصول إلى عنصر بمؤشر ثابت (Constant Index) - يستخدم في نمط المطابقة (pattern matching)
    /// offset: الإزاحة، min_length: الحد الأدنى للطول، from_end: هل يبدأ من النهاية؟
    ConstantIndex {
        offset: u64,
        min_length: u64,
        from_end: bool,
    },
    /// الوصول إلى شريحة فرعية (Subslice)
    Subslice { from: u64, to: u64, from_end: bool },
    /// "النزول" إلى نوع متغير في Enum (Enum Variant Downcast)
    Downcast(usize),
    /// إلغاء المرجع: *ptr
    Deref,
}

impl Place {
    /// Get the root local ID
    pub fn local(&self) -> LocalId {
        match self {
            Place::Local { local, .. } => *local,
        }
    }

    /// Get the projections list
    pub fn projection(&self) -> &[Projection] {
        match self {
            Place::Local { projection, .. } => projection,
        }
    }

    /// Check if place has no projections
    pub fn is_simple(&self) -> bool {
        match self {
            Place::Local { projection, .. } => projection.is_empty(),
        }
    }

    /// Create a simple local place
    pub fn local_only(local: LocalId) -> Self {
        Place::Local {
            local,
            projection: Vec::new(),
        }
    }

    /// Add a field projection
    pub fn field(self, field: FieldId) -> Self {
        match self {
            Place::Local {
                local,
                mut projection,
            } => {
                projection.push(Projection::Field(field));
                Place::Local { local, projection }
            }
        }
    }

    /// Add an index projection (after flattening)
    pub fn index(self, idx: LocalId) -> Self {
        match self {
            Place::Local {
                local,
                mut projection,
            } => {
                projection.push(Projection::Index(idx));
                Place::Local { local, projection }
            }
        }
    }

    /// Add dereference
    pub fn deref(self) -> Self {
        match self {
            Place::Local {
                local,
                mut projection,
            } => {
                projection.push(Projection::Deref);
                Place::Local { local, projection }
            }
        }
    }

    /// Add a field projection to this place (chaining helper)
    pub fn with_field(self, field_index: usize) -> Self {
        self.field(field_index as FieldId)
    }

    /// Typed MIR: get the TypeId for this place.
    /// For simple (non-projected) places, returns local.ty from MirFunction.
    /// For projected places, returns None (requires TypeContext traversal).
    pub fn place_type(&self, mir: &MirFunction) -> Option<CompilerTypeId> {
        match self {
            Place::Local { local, projection } => {
                if projection.is_empty() {
                    mir.locals.get(*local).map(|decl| decl.ty)
                } else {
                    None
                }
            }
        }
    }
}

// ============================================================================
// Mutability
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutability {
    Mutable,
    Immutable,
}

// ============================================================================
// Local Declaration
// ============================================================================

/// Declaration of a local variable
#[derive(Debug, Clone)]
pub struct LocalDecl {
    pub ty: CompilerTypeId,
    pub mutability: Mutability,
    pub name: Option<String>, // For debugging
}

// ============================================================================
// Operand - Values in MIR
// ============================================================================

/// Operand represents a value that can be used
#[derive(Debug, Clone)]
pub enum Operand {
    /// Copy a value (for Copy types)
    Copy(TypeId, Place),
    /// Move a value (for Move types)
    Move(TypeId, Place),
    /// Constant value
    Constant(TypeId, Constant),
}

/// Constant value
#[derive(Debug, Clone)]
pub enum Constant {
    Int(i64),
    Float(f64),
    Bool(bool),
    Char(char),
    String(String),
}

// ============================================================================
// Rvalue - Results of operations
// ============================================================================

/// Rvalue represents the result of an operation
#[derive(Debug, Clone)]
pub enum Rvalue {
    /// Use an operand
    Use(TypeId, Operand),
    /// Create a borrow (this is NOT an instruction - it's an Rvalue!)
    /// Example: r = &x → Assign(r, Rvalue::Borrow(_, BorrowKind::Shared, x))
    Borrow(TypeId, BorrowKind, Place),
    /// Binary operation
    BinaryOp(TypeId, BinaryOp, Operand, Operand),
    /// Unary operation
    UnaryOp(TypeId, UnaryOp, Operand),
    /// Cast
    Cast(TypeId, Operand, CompilerTypeId),
    /// Struct field access: object.field
    /// Stores the result in a new place
    FieldAccess {
        /// The type of the result
        result_ty: TypeId,
        /// The object being accessed (can be a place or operand)
        object: Operand,
        /// The field name
        field: String,
        /// The struct type name
        struct_type: String,
    },
    /// Struct construction: StructType { field1: value1, field2: value2 }
    StructConstruct {
        /// The type of the result
        result_ty: TypeId,
        /// The struct type name
        struct_type: String,
        /// Field values as (field_name, value)
        fields: Vec<(String, Operand)>,
    },
    /// Dereference a reference: *ptr
    /// Loads the value from the given place
    Dereference(TypeId, Place),
    /// Dynamic dispatch via trait object (I10.4)
    /// Loads function pointer from VTable and performs indirect call
    /// INV-VC1: Never re-enters specialization pipeline
    VirtualCall {
        /// The type of the result
        result_ty: TypeId,
        /// The trait object (contains data_ptr + vtable_ptr)
        receiver: Place,
        /// The VTable to use (loaded from trait_object + 8)
        vtable: Place,
        /// Method index in the VTable (determined at compile time)
        method_index: usize,
        /// Method name (for debugging)
        method_name: String,
        /// Arguments to pass to the method
        args: Vec<Operand>,
    },
}

/// Binary operators
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Unary operators
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}

// ============================================================================
// Borrow Kind
// ============================================================================

/// Kind of borrow
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorrowKind {
    Shared,  // &x
    Mutable, // &mut x
}

// ============================================================================
// Borrow Origin
// ============================================================================

/// Who created a `BorrowData` row.
///
/// `Source` — the program names the borrow (`&x`, `&s.x`) or lowering mirrors
/// one; its canonical `BorrowFact` is a source promise the Gate verifies.
///
/// `ImplicitReceiver` — lowering synthesised the borrow only to pass an
/// instance method's receiver. There is no source borrow expression, so no
/// `BorrowFact` exists and none may be fabricated; the row is still a real
/// execution borrow, graded by NLL and move-while-borrowed from the MIR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorrowOrigin {
    Source,
    ImplicitReceiver,
}

// ============================================================================
// Borrow Data
// ============================================================================

/// Information about a borrow
#[derive(Debug, Clone)]
pub struct BorrowData {
    pub place: Place,
    pub kind: BorrowKind,
    pub region: RegionId,
    pub location: Location,
    /// M5 (RES-5): canonical provenance — the golden `FactId` recorded by
    /// `SemanticArena` for this structural borrow.
    ///
    /// `Some(fact)` = this borrow is anchored to the golden authority.
    /// `None` = no canonical fact (legacy/oracle lowering, a borrow that
    /// intentionally has its provenance stripped for M6 OGA-07 testing, or an
    /// `ImplicitReceiver` auto-borrow for which no source promise exists).
    ///
    /// `mir.borrows` remains an execution record (INV-OWN-A5), never an
    /// authority: the fact it references is owned by SemanticArena.
    pub fact: Option<crate::semantic_arena::FactId>,
    /// Whether a source borrow expression promises this row (`Source`) or
    /// lowering synthesised it (`ImplicitReceiver`). Only `Source` rows take
    /// part in the canonical source-promise contract.
    pub origin: BorrowOrigin,
}

/// Information about a guaranteed ownership move
///
/// Recorded by the Arena-to-MIR carrier whenever it emits `Operand::Move`
/// at a genuine transfer host (binding, assignment, struct-field value,
/// return value). The `fact` field is the golden `FactId` recorded by
/// `SemanticArena` for the same move site — the canonical provenance.
///
/// `mir.move_records` is an execution record (INV-OWN-A5), never an
/// authority: the fact it references is owned by SemanticArena.
#[derive(Debug, Clone)]
pub struct MirMoveRecord {
    /// The place whose value is being moved out of
    pub place: Place,
    /// The type of the moved value
    pub ty: CompilerTypeId,
    /// The MIR location where the move occurs (the consuming statement).
    /// For a `terminal` move this is a provisional index: the consuming
    /// statement is the block's terminator, whose exact index is
    /// `block.instructions.len()` once the function is fully lowered.
    pub location: Location,
    /// True when the move lands in the block terminator (`Return` host).
    /// The detector re-anchors these to the final instruction count.
    pub terminal: bool,
    /// Canonical provenance: the golden `FactId` for this move site.
    /// `Some(fact)` = anchored to the golden authority.
    /// `None` = legacy/oracle lowering without canonical provenance.
    pub fact: Option<crate::semantic_arena::FactId>,
}

/// A store through a reference (`*س = قيمة`), recorded as a FACT by lowering.
///
/// SH-UNIFICATION-01 CONTRACT-133 (#133, #88) under decisions D-6/D-8:
/// lowering COLLECTS the fact (is the reference mutable? is it a raw pointer?
/// where is the store?), while the verdict "a write through a shared reference
/// is illegal" belongs to the ownership gate. Before this record existed the
/// only place that knew a shared-reference store had happened was
/// `arena_to_mir::lower_deref_store`, which pushed a lowering error
/// (`AO-ARENA-REF-STORE-NEEDS-MUTABLE-01`) — a verdict issued at the lowering
/// stage on one route only, while the legacy route accepted the same program.
///
/// Like `MirMoveRecord`, this is an execution record (INV-OWN-A5), never an
/// authority: the verdict is the gate's.
#[derive(Debug, Clone)]
pub struct MirDerefStoreFact {
    /// The place of the reference local being written through (`س` in `*س = ..`).
    pub ptr_place: Place,
    /// The declared referent type (`عدد` in `&عدد`).
    pub referent_ty: TypeId,
    /// Whether the reference was declared mutable (`&متحرك`).
    pub is_mut: bool,
    /// True for a raw pointer (`*T`), which is refused on the same obligation.
    pub is_raw_pointer: bool,
    /// The MIR location of the store.
    pub location: Location,
}

#[derive(Debug, Clone)]
pub enum MirElementMutation {
    Set(Operand),
    Structural,
}

/// A direct array mutation. The array place is recorded by lowering; the
/// ownership gate checks it against live element borrows.
#[derive(Debug, Clone)]
pub struct MirElementStoreFact {
    pub array_place: Option<Place>,
    pub mutation: MirElementMutation,
    pub block: BlockId,
}

/// B20 (#68/#21, D62-D64): a store into a TRUE 2D array,
/// `مصفوفة_ثنائية_عيّن(م, صف, عمود, قيمة)`.
///
/// A 1D `MirElementStoreFact` cannot carry this shape: the write has two
/// indices and its bound is a pair. The pair is not invented: a 2D array is one
/// allocation whose header stores `rows` and `cols` (`runtime.c`
/// `shahin_array2d_new`), so the allocation site is the authority for both
/// bounds — the element-length authority B18 refused to invent for a nested 1D
/// row, where no such site exists.
/// B21 (#68, D72): a READ from a true 2D array,
/// `مصفوفة_ثنائية_احصل(م, صف, عمود)`.
///
/// A read is not a store: it never earns the direct-store credit and never
/// increments `checked`. It has its own fact so the same declared-shape authority
/// (D62) can bound it, and it is reported in its own clause (D73).
#[derive(Debug, Clone)]
pub struct MirElement2dReadFact {
    pub array_place: Option<Place>,
    pub row: Operand,
    pub col: Operand,
    pub block: BlockId,
}

#[derive(Debug, Clone)]
pub struct MirElement2dStoreFact {
    /// The 2D handle, when the base was a whole local (D63). `None` states that
    /// the candidate was seen but its place is not nameable.
    pub array_place: Option<Place>,
    pub row: Operand,
    pub col: Operand,
    pub block: BlockId,
}

/// SRP-01 Option A (shadow): a store into a field of a runtime array element,
/// `حسابات[i].رصيد = v`, preserved as a FACT by lowering.
///
/// `MirElementStoreFact` covers whole-element replacement (`Set`) and selected
/// structural calls only. A projected field write goes through a runtime
/// element handle (`shahin_array_element_box` / `shahin_array_element_handle`)
/// and a later `Assign(handle[Field(..)], v)`; that path recorded nothing, so
/// `OGA-ELEMENT-BORROW-CONFLICT` reported `0 indexed stores checked` for real
/// writes (SRP-01-INDEXED-STORE-TRACE-01). This record carries the identity
/// chain the evidence contract requires (SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01
/// §4): container, index, producer call, its result handle, the ordered field
/// path, and the final store location.
///
/// It is an execution record (INV-OWN-A5), never an authority: the shadow
/// reporter (`ownership_gate::projected_store_shadow_report`) independently
/// re-validates every link against the shipping MIR, and the ownership verdict
/// ignores this channel until a separate owner decision makes the gate consume
/// it.
#[derive(Debug, Clone)]
pub struct ProjectedFieldStoreFact {
    /// The producer runtime call symbol
    /// (`shahin_array_element_box` or `shahin_array_element_handle`).
    pub producer_symbol: String,
    /// The owning container operand passed to the producer.
    pub container: Operand,
    /// True when `container` names an addressable place in the frame (a local
    /// or a field of one) rather than a handle produced by another element
    /// access.
    pub container_is_addressable: bool,
    /// The evaluated index operand passed to the producer.
    pub index: Operand,
    /// The local the producer writes its handle into.
    pub handle_local: LocalId,
    /// Lowering-time producer block (breadcrumb only). MIR passes may renumber
    /// blocks; shadow validation resolves the unique call defining the handle.
    pub producer_block: BlockId,
    /// Lowering-time store location (breadcrumb only). The shipping store must
    /// uniquely match `handle_local[field_path]` across the whole function.
    pub location: Location,
    /// The complete ordered projection applied to the handle by the store.
    pub field_path: Vec<Projection>,
    /// Why lowering already knows this chain is outside the supported slice
    /// (e.g. a dereference was folded into the destination). `None` means no
    /// such note; it never means "proven safe".
    pub chain_note: Option<String>,
}

/// Information about a scheduled scope-exit drop event (OGA-DROP-I, E-2 /
/// OAD-D-2, INV-D-I-1).
/// Recorded by the Arena-to-MIR carrier (`drop_all_active_locals`) at the
/// exact point it pushes an `Instruction::Drop` at a drop-issuance site — a
/// carrier-only append: the LIFO sweep, its order and every emitted `Drop`
/// instruction are byte-unchanged. The record mirrors `MirMoveRecord` and is
/// the canonical *scheduling* evidence for OGA-DROP (guardrail G2: it is never
/// double-free / exactly-once-at-CFG-level evidence, that belongs to DBLFREE).
///
/// `mir.drop_records` is an execution record (INV-OWN-A5), never an authority:
/// the class of the dropped type is owned by `TypePropertyMap`.
/// Why a committed destruction site is no longer active in the shipping MIR.
///
/// Retirement is **explicit and verifiable** (P2, owner condition 3): the pass
/// that legitimately removes a site's whole block reports the reason here. A
/// silent disappearance — an active id with no emission and no retirement —
/// remains an evidence gap (INV-D-I-3). Retirement is never inferred at the
/// gate; only the removing pass may set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropRetireReason {
    /// The site's block became unreachable and was removed by DCE.
    Unreachable,
}

#[derive(Debug, Clone)]
pub struct MirDropRecord {
    /// Stable destruction-site identity, equal to the `DropId` carried by the
    /// matching `Instruction::Drop`. The 1:1 audit matches by this id.
    pub id: DropId,
    /// The place whose value is dropped at the scope-exit sweep.
    pub place: Place,
    /// The type of the dropped value (the classifier key is `ty.0`).
    pub ty: CompilerTypeId,
    /// The MIR location of the emitted `Instruction::Drop`. For a `terminal`
    /// record the statement is provisional: the drop occupies index
    /// `block.instructions.len()` once the function is fully lowered.
    pub location: Location,
    /// True when the drop lands in the block terminator. The detector
    /// re-anchors these to the final instruction count, mirroring the
    /// `MirMoveRecord` re-anchor rule.
    pub terminal: bool,
    /// Reserved handle for a future drop-fact binding. `None` is an honest gap
    /// — never a fabricated binding (E-3).
    pub fact: Option<crate::semantic_arena::FactId>,
    /// Explicit retirement (P2, owner condition 3). `None` = active. A
    /// destruction site that a permitted transform removes (whole-block
    /// unreachable removal) must be retired here by the removing pass, with a
    /// reason; `Some(_)` entries are reported and excluded from the 1:1
    /// bijection (a *legitimate* removal is NOT a gap). A site that vanishes
    /// with `retired == None` remains an orphan/missing gap — silent
    /// disappearance is never legitimate.
    pub retired: Option<DropRetireReason>,
}

// ============================================================================
// Location - Position in MIR
// ============================================================================

/// Location in MIR
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Location {
    pub block: BlockId,
    pub statement: usize,
}

impl Location {
    /// Arabic rendering for diagnostics. A MIR location is not a source
    /// position; the wording says "block/statement" so a reader never mistakes
    /// it for one.
    pub fn describe_ar(&self) -> String {
        if self.statement == ORPHAN_SENTINEL {
            return format!("الكتلة {} (موضع يتيم بعد حذف التعليمة)", self.block);
        }
        format!("الكتلة {}/التعليمة {}", self.block, self.statement)
    }
}

/// Arabic subject for a local in a diagnostic: its source name when lowering
/// recorded one, otherwise an explicit compiler-temporary label. A fabricated
/// `local_N` identifier reads like a source name and is never used.
pub fn local_subject_ar(name: Option<&String>, local: LocalId) -> String {
    match name {
        Some(name) => format!("'{}'", name),
        None => format!("قيمة مؤقتة للمترجم (#{})", local),
    }
}

/// Stage 1A (MIR-RECORD-LOCATION-SYNC-CONTRACT-01): a location statement value
/// that can never name a live instruction. It is set on a record whose serving
/// instruction was removed by DCE, so the gate reports the record as an orphan
/// instead of silently matching a neighbouring instruction.
pub const ORPHAN_SENTINEL: usize = usize::MAX;
/// Block counterpart of [`ORPHAN_SENTINEL`]. Preserves evidence that an
/// anchor's block was removed across later renumbering, so its old numeric ID
/// cannot be rebound to a different surviving block.
pub const ORPHAN_BLOCK_SENTINEL: usize = usize::MAX;

impl MirFunction {
    /// Stage 1A (MIR-RECORD-LOCATION-SYNC-CONTRACT-01 Rev 01): apply DCE's
    /// explicit per-block instruction-index shift map to every location-keyed
    /// record so no record is ever left at a stale statement index.
    ///
    /// `shifts` maps a surviving `BlockId` to the *sorted ascending* list of OLD
    /// statement indices whose instruction DCE removed from that block. For each
    /// record whose `location.block` matches:
    ///
    /// * if the record's statement **survived**, it is decremented by the number
    ///   of removed indices strictly below it (order-preserving shift);
    /// * if the record's statement **was itself removed**, the record cannot be
    ///   re-anchored to the instruction it names, so it is marked orphaned by
    ///   setting `statement = ORPHAN_SENTINEL`. It is never silently moved to a
    ///   neighbouring instruction and never auto-accepted; the gate reports it
    ///   as an evidence gap.
    ///
    /// Records are neither created, cloned, nor rebound here — only the
    /// coordinate of an existing record moves. Terminal records
    /// (`MirMoveRecord::terminal` / `MirDropRecord::terminal`) are skipped: their
    /// statement is re-anchored from the block's final instruction count.
    pub fn apply_dce_index_shifts(&mut self, shifts: &[(BlockId, Vec<usize>)]) {
        if shifts.is_empty() {
            return;
        }
        let mut map: std::collections::HashMap<BlockId, &[usize]> =
            std::collections::HashMap::with_capacity(shifts.len());
        for (block, removed) in shifts {
            map.insert(*block, removed.as_slice());
        }
        let remap = |loc: &mut Location| {
            if loc.statement == ORPHAN_SENTINEL {
                return;
            }
            let Some(removed) = map.get(&loc.block) else {
                return;
            };
            if removed.binary_search(&loc.statement).is_ok() {
                loc.statement = ORPHAN_SENTINEL;
            } else {
                let below = removed.partition_point(|&r| r < loc.statement);
                loc.statement -= below;
            }
        };
        for b in self.borrows.iter_mut() {
            remap(&mut b.location);
        }
        for m in self.move_records.iter_mut() {
            if !m.terminal {
                remap(&mut m.location);
            }
        }
        for d in self.drop_records.iter_mut() {
            if !d.terminal {
                remap(&mut d.location);
            }
        }
    }

    /// Design C transitional re-anchor for the **pre-optimizer drop pipeline**
    /// (see `AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-SCOPE-01.md`).
    ///
    /// Unlike [`Self::apply_dce_index_shifts`] (which is given only the list of
    /// removed indices), this takes a full per-block `old -> new` statement-index
    /// map, because the drop pipeline both **removes** (`DropStyle::Dead` drops)
    /// and **inserts / expands** (`insert_automatic_drops`, conditional and
    /// `Open` expansion, and flag-initialization prepends). Records created
    /// during lowering are anchored to lowering-time coordinates; each mutating
    /// stage reports the map it produced, and this helper moves the coordinate
    /// of every existing record accordingly.
    ///
    /// For each non-terminal location-keyed record whose block appears in the map:
    /// * `Some(new)` -> the instruction at that old index survived; the record is
    ///   moved to `new`;
    /// * `None` -> the instruction at that old index was removed; the record is
    ///   orphaned (`ORPHAN_SENTINEL`), never silently rebound to a neighbour.
    ///
    /// A record whose statement is outside the map's range (for example, past the
    /// recorded block length) is left untouched; records in absent blocks are
    /// untouched. No record is created, cloned, or reconstructed from the final
    /// MIR here. `borrows` carry no `terminal` flag and are always remapped, in
    /// step with [`Self::apply_dce_index_shifts`].
    pub fn apply_statement_remap(&mut self, remap: &[(BlockId, Vec<Option<usize>>)]) {
        if remap.is_empty() {
            return;
        }
        let mut map: std::collections::HashMap<BlockId, &[Option<usize>]> =
            std::collections::HashMap::with_capacity(remap.len());
        for (block, m) in remap {
            map.insert(*block, m.as_slice());
        }
        let remap_loc = |loc: &mut Location| {
            if loc.statement == ORPHAN_SENTINEL {
                return;
            }
            let Some(m) = map.get(&loc.block) else {
                return;
            };
            match m.get(loc.statement) {
                Some(Some(new)) => loc.statement = *new,
                Some(None) => loc.statement = ORPHAN_SENTINEL,
                None => {}
            }
        };
        for b in self.borrows.iter_mut() {
            remap_loc(&mut b.location);
        }
        for m in self.move_records.iter_mut() {
            if !m.terminal {
                remap_loc(&mut m.location);
            }
        }
        for d in self.drop_records.iter_mut() {
            if !d.terminal {
                remap_loc(&mut d.location);
            }
        }
    }
}

// ============================================================================
// Instruction - MIR Instructions
// ============================================================================

/// Instruction in MIR
#[derive(Debug, Clone)]
pub enum Instruction {
    /// Start of variable lifetime
    StorageLive(LocalId),
    /// End of variable lifetime (key for NLL!)
    StorageDead(LocalId),
    /// Assignment: place = rvalue
    Assign(Place, Rvalue),
    /// Drop a value. The `DropId` is the stable destruction-site identity
    /// (see [`DropId`]); it is minted once at the authoritative
    /// schedule-commit point `S*` and must survive every permitted
    /// transformation so the gate can match schedule records to emitted drops
    /// 1:1 by identity, not by coordinates.
    Drop(Place, DropId),
}

// ============================================================================
// Method Origin - tracks how a method call was resolved
// ============================================================================

/// How a method call was resolved in the semantic phase.
/// Stored as metadata on MirFunction, not embedded in Terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MethodOrigin {
    /// Direct struct method: StructName#method
    Struct(String),
    /// Trait-bound method: resolved through trait bounds on a TypeVar.
    /// `typevar_id` identifies which TypeVar was the receiver — used during
    /// monomorphization to look up the concrete type in `typevar_map`.
    TraitBound {
        typevar_id: usize,
        trait_name: String,
        method_name: String,
    },
}

// ============================================================================
// Terminator - Block endings
// ============================================================================

/// Terminator - how a block ends
#[derive(Debug, Clone)]
pub enum Terminator {
    /// Unconditional jump
    Goto(BlockId),
    /// Switch on integer value
    SwitchInt {
        discr: Operand,
        targets: Vec<(i64, BlockId)>, // (value, target)
        otherwise: BlockId,
    },
    /// Function call
    Call {
        func: Operand,
        args: Vec<Operand>,
        destination: Option<(Place, BlockId)>, // (place, target block)
        target: BlockId,                       // return target
        unwind: BlockId,                       // panic target
        return_type: Option<CompilerTypeId>,   // return type for the call result
    },
    /// Return from function
    Return {
        /// The value to return
        value: Option<Operand>,
    },
    /// Drop and continue
    DropAndContinue(Place, BlockId),
    /// Unreachable
    Unreachable,
    /// Exception/Error thrown - includes cleanup block for stack unwinding
    Throw {
        /// The value being thrown
        value: Operand,
        /// Target block for catching the exception (catch handler)
        catch_block: BlockId,
        /// Cleanup block that drops locals before going to catch
        cleanup_block: BlockId,
        /// Local ID where the caught value should be stored in the catch block
        catch_local_id: LocalId,
    },
    /// Tail call — يطابق Rust's TerminatorKind::TailCall
    /// استدعاء دالة مع إرجاع النتيجة مباشرة بدون إنشاء إطار جديد
    TailCall {
        /// الدالة المراد استدعاؤها
        func: Operand,
        /// المعاملات
        args: Vec<Operand>,
    },
    /// Yield — يطابق Rust's TerminatorKind::Yield (للـ coroutines/generators)
    /// يُعلق التنفيذ ويعيد القيمة، ثم يستأنف عند نقطة التوقف
    Yield {
        /// القيمة المُرجعة عند التوقف
        value: Operand,
        /// كتلة الاستئناف (حيث يستمر بعد yield)
        resume: BlockId,
        /// كتلة الإسقاط (cleanup عند drop)
        drop: Option<BlockId>,
    },
    /// Inline Assembly — يطابق Rust's TerminatorKind::InlineAsm
    /// كود Assembly مُدرج مباشرة
    InlineAsm {
        /// عناصر التجميع (template strings + operands)
        template: String,
        /// معاملات الإدخال والإخراج
        operands: Vec<InlineAsmOperand>,
        /// هل التجميع volatile؟
        is_volatile: bool,
        /// كتلة الاستمرار
        target: BlockId,
        /// كتلة التنظيف عند الخطأ
        unwind: Option<BlockId>,
    },
    /// Coroutine Drop — يطابق Rust's TerminatorKind::CoroutineDrop
    /// إسقاط coroutine (cleanup نهائي)
    CoroutineDrop {
        /// كتلة الاستمرار بعد الإسقاط
        continue_target: BlockId,
        /// كتلة التنظيف
        unwind_target: Option<BlockId>,
    },
    /// Break — الخروج من الحلقة (loop)
    /// يقفز إلى الكتلة الهدف (ما بعد الحلقة)
    Break {
        /// الكتلة الهدف بعد الحلقة
        target: BlockId,
    },
    /// Continue — الاستمرار في الحلقة (loop)
    /// يقفز إلى كتلة الشرط/التكرار
    Continue {
        /// الكتلة الهدف (شرط الحلقة)
        target: BlockId,
    },
}

/// معامل Inline Assembly — يطابق Rust's InlineAsmOperand
#[derive(Debug, Clone)]
pub enum InlineAsmOperand {
    /// معامل إدخال (يتم استهلاكه)
    In { reg: String, value: Operand },
    /// معامل إخراج (يتم تعديله)
    Out {
        reg: String,
        place: Option<Place>,
        is_rw: bool, // هل هو read-write؟
    },
    /// معامل إدخال/إخراج
    InOut {
        reg: String,
        in_value: Operand,
        out_place: Option<Place>,
    },
    /// ثابت времени compile
    Const { value: String },
    /// رمز دالة
    SymFn { function: String },
    /// رمز متغير ثابت
    SymStatic { static_name: String },
    /// تسمية (label) للتجميع
    Label { block: BlockId },
}

// ============================================================================
// Basic Block
// ============================================================================

/// Basic block in MIR
#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

impl BasicBlock {
    pub fn new(id: BlockId) -> Self {
        BasicBlock {
            id,
            instructions: Vec::new(),
            terminator: Terminator::Unreachable,
        }
    }

    pub fn push_instruction(&mut self, instr: Instruction) {
        self.instructions.push(instr);
    }

    pub fn set_terminator(&mut self, term: Terminator) {
        self.terminator = term;
    }
}

// ============================================================================
// Type ID (placeholder)
// ============================================================================

/// Type ID — re-export of semantic_arena::TypeId (canonical definition).
/// A1.1: Single Type Identity Universe — all layers share one TypeId.
/// A1.2: pub(crate) — hidden from public API, only CompilerTypeId is visible.
pub(crate) use crate::semantic_arena::TypeId;

// ============================================================================
// MIR Function
// ============================================================================

/// MIR representation of a function
#[derive(Debug, Clone)]
pub struct MirFunction {
    /// Function name
    pub name: Option<String>,
    /// Number of parameters (for functions with parameters)
    pub param_count: usize,
    /// Local variable declarations
    pub locals: Vec<LocalDecl>,
    /// Basic blocks
    pub blocks: Vec<BasicBlock>,
    /// Entry block
    pub entry: BlockId,
    /// Return block for early returns (used by ? operator)
    pub return_block: Option<BlockId>,
    /// All borrows in this function
    pub borrows: Vec<BorrowData>,
    /// UAM: all guaranteed ownership moves in this function (execution record,
    /// never an authority — provenance facts are owned by SemanticArena)
    pub move_records: Vec<MirMoveRecord>,
    /// CONTRACT-133 (#133): every store through a reference, as a FACT.
    /// Lowering collects; the ownership gate (`OwnershipForward`) decides.
    pub deref_store_facts: Vec<MirDerefStoreFact>,
    /// D-8 M3: direct element stores, checked against live indexed borrows.
    pub element_store_facts: Vec<MirElementStoreFact>,
    /// B20 (#68/#21): 2D element stores (`مصفوفة_ثنائية_عيّن`), checked
    /// against the declared shape of their allocation site (D62-D64).
    pub element2d_store_facts: Vec<MirElement2dStoreFact>,
    /// B21 (#68, D72): 2D element reads, bounded by the same authority and
    /// reported without touching the store counters.
    pub element2d_read_facts: Vec<MirElement2dReadFact>,
    /// SRP-01 Option A (shadow): projected field writes into an indexed
    /// element (`م[i].حقل = v`), as recorded FACTs. Never consulted for the
    /// verdict; the shadow reporter validates the links.
    pub projected_field_store_facts: Vec<ProjectedFieldStoreFact>,
    /// OGA-DROP-I: all scheduled scope-exit drop events, carried 1:1 with the
    /// emitted `Instruction::Drop`s (MIR scheduling evidence for OGA-DROP only;
    /// never DBLFREE evidence — guardrail G2).
    pub drop_records: Vec<MirDropRecord>,
    /// Locals whose scope-exit destruction was scheduled by the escape pass
    /// (`nll::insert_escape_drops`), with the coordinates it used. These sites
    /// are prunable when the drop point holds nothing (the path never
    /// initialized the value); a last-use site is never prunable.
    pub escape_drop_sites: std::collections::HashMap<LocalId, Vec<(usize, usize)>>,
    /// Whether this function returns a struct (for return-in-registers ABI)
    pub returns_struct: bool,
    /// M1-ABI-AUTHORITY / A.2: the canonical semantic return type of this
    /// function, recorded once at MIR construction from the SemanticArena
    /// `function_registry` (the documented SSOT for return types).
    ///
    /// This is the ONLY authority codegen may consult. It must never be
    /// re-derived from `blocks`/terminators: a `Return { value: None }`
    /// terminator says how the function returns, it does not decide the
    /// semantic return type.
    ///
    /// `None` means the fact was never materialised; codegen must report that
    /// as a hard error rather than guessing a type.
    pub return_type: Option<TypeId>,
    /// Whether this function is the entry point (main)
    pub is_entry: bool,
    /// Priority for entry point selection (lower = higher priority)
    pub entry_priority: u32,
    /// معاملات النوع المعتمد (impl Trait) — يطابق Rust's opaque_types
    pub opaque_types: Vec<OpaqueTypeDef>,
    /// الثوابت المُرقّة (promoted constants) — يطابق Rust's promoted
    pub promoted: Vec<MirFunction>,
    /// معلومات الـ coroutine (إذا كانت هذه الدالة coroutine)
    pub coroutine_info: Option<CoroutineInfo>,
    /// C1: Number of locals created with explicit type information
    pub typed_locals_count: usize,
    /// لكل ref_local (الذي يحمل استعارة) يُخزن أي local مصدر تمت استعارته منه
    pub borrow_source: Vec<Option<LocalId>>,
    /// Method resolution origins, keyed by the block ID containing the Call terminator.
    /// Populated by arena_to_mir.rs when lowering MethodCall nodes with TypeVar receivers.
    pub method_origins: HashMap<BlockId, MethodOrigin>,
    /// Struct layout metadata for field-level ownership analysis: `TypeId` of a
    /// struct → declaration-ordered `(field name, field TypeId)`. Populated by
    /// the shipping lowering from the semantic type registry. An empty map means
    /// the layout was never materialised; consumers must treat that as "field
    /// identity unknown" and withhold judgement rather than guess.
    pub struct_layouts: HashMap<usize, Vec<(String, usize)>>,
    /// Parameter indices whose declared type is a reference/pointer. The MIR
    /// projects `p.field` without an explicit `Deref`, so a consumer cannot
    /// tell a write THROUGH a parameter from a write to a by-value local; this
    /// table supplies that fact. Populated by the shipping lowering.
    pub pointer_params: Vec<usize>,
}

/// تعريف نوع معتمد (Opaque Type) — يطابق Rust's OpaqueTypeDecl
/// مثال: fn foo() -> impl Debug { ... }
#[derive(Debug, Clone)]
pub struct OpaqueTypeDef {
    /// معرّف النوع المعتمد
    pub def_id: usize,
    /// اسم النوع المعتمد (للتشخيص)
    pub name: String,
    /// المناطق (lifetimes) المرتبطة
    pub regions: Vec<RegionId>,
    /// النوع المخفي الذي تم اكتشافه
    pub hidden_type: Option<CompilerTypeId>,
    /// هل هذا الاستخدام هو الاستخدام المُعرّف؟
    pub is_defining_use: bool,
    /// الموقع الذي تم اكتشاف النوع فيه
    pub defining_location: Option<Location>,
}

/// معلومات الـ Coroutine/Generator — يطابق Rust's CoroutineInfo
/// يُستخدم لتتبع نقاط yield وresume
#[derive(Debug, Clone)]
pub struct CoroutineInfo {
    /// نوع الـ Coroutine
    pub kind: CoroutineKind,
    /// نوع القيمة المُرجعة عند yield
    pub yield_ty: Option<CompilerTypeId>,
    /// نوع القيمة المُستلمة عند resume
    pub resume_ty: Option<CompilerTypeId>,
    /// نوع الإرجاع النهائي
    pub return_ty: Option<CompilerTypeId>,
    /// نقاط التوقف (yield points) — كل yield يأخذ قيمة ويعيد استئناف
    pub yield_points: Vec<YieldPoint>,
    /// المتغيرات المُلتقطة (upvars) — المتغيرات من النطاق الخارجي
    pub upvars: Vec<LocalId>,
    /// هل الـ coroutine قابل للنقل (movable)؟
    /// الـ coroutines القابلة للنقل لا تستطيع حمل borrows عبر yield
    pub is_movable: bool,
}

/// نوع الـ Coroutine
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoroutineKind {
    /// generator عادي
    Coroutine,
    /// async function
    Async,
    /// async closure
    AsyncClosure,
}

/// نقطة توقف (yield point) في coroutine
#[derive(Debug, Clone)]
pub struct YieldPoint {
    /// الموقع في MIR
    pub location: Location,
    /// كتلة الاستئناف
    pub resume_block: BlockId,
    /// كتلة الإسقاط
    pub drop_block: Option<BlockId>,
}

impl MirFunction {
    pub fn new() -> Self {
        MirFunction {
            name: None,
            param_count: 0,
            locals: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
            return_block: None,
            borrows: Vec::new(),
            move_records: Vec::new(),
            drop_records: Vec::new(),
            deref_store_facts: Vec::new(),
            element_store_facts: Vec::new(),
            element2d_store_facts: Vec::new(),
            element2d_read_facts: Vec::new(),
            projected_field_store_facts: Vec::new(),
            escape_drop_sites: std::collections::HashMap::new(),
            returns_struct: false,
            return_type: None,
            is_entry: false,
            entry_priority: u32::MAX,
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

    /// Get or create the return block for this function
    pub fn get_or_create_return_block(&mut self) -> BlockId {
        if let Some(block_id) = self.return_block {
            return block_id;
        }
        let block_id = self.add_block();
        self.return_block = Some(block_id);
        // Add a return instruction to the block (default return of 0)
        if let Some(block) = self.blocks.get_mut(block_id) {
            block.terminator = Terminator::Return {
                value: Some(Operand::Constant(TypeId(0), Constant::Int(0))),
            };
        }
        block_id
    }

    /// Add a local variable
    pub fn add_local(
        &mut self,
        ty: CompilerTypeId,
        mutability: Mutability,
        name: Option<String>,
    ) -> LocalId {
        let id = self.locals.len();
        self.locals.push(LocalDecl {
            ty,
            mutability,
            name,
        });
        id
    }

    /// Add a basic block
    pub fn add_block(&mut self) -> BlockId {
        let id = self.blocks.len();
        self.blocks.push(BasicBlock::new(id));
        id
    }

    /// Get a mutable reference to a block, with a descriptive ICE panic on failure
    pub fn block_mut(&mut self, id: BlockId) -> &mut BasicBlock {
        let name = self.name.as_deref().unwrap_or("<unnamed>");
        self.blocks.get_mut(id).unwrap_or_else(|| {
            panic!(
                "[ICE-024] INV-M1 violated: Block {} not found in function {:?}",
                id, name
            )
        })
    }

    /// Add a borrow
    pub fn add_borrow(&mut self, data: BorrowData) -> BorrowId {
        let id = self.borrows.len();
        self.borrows.push(data);
        id
    }

    /// Add a guaranteed ownership move
    pub fn add_move_record(&mut self, data: MirMoveRecord) -> usize {
        let id = self.move_records.len();
        self.move_records.push(data);
        id
    }

    /// Commit the destruction schedule at the authoritative point `S*`.
    ///
    /// Design B of `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01`: at `S*` (the
    /// last stage that may create or intentionally remove a destruction site)
    /// every emitted `Instruction::Drop` is stamped with a fresh, stable
    /// [`DropId`], and a matching [`MirDropRecord`] is committed. The schedule
    /// is *not* re-derived later: the id travels on the instruction, so the
    /// gate can compare the committed schedule against the shipping MIR after
    /// every permitted transformation (relocation, merge, renumber,
    /// unreachable-block removal) without coordinate guessing.
    ///
    /// The `fallback_ty` is used only when a dropped local has no declared type
    /// (mirroring the previous snapshot behaviour) — it never fabricates a
    /// class, only the honest default.
    pub fn commit_drop_schedule(&mut self, fallback_ty: CompilerTypeId) {
        // Snapshot local types first so the mutable borrow of `self.blocks`
        // below does not alias `self.locals` / `self.drop_records`.
        let local_tys: Vec<CompilerTypeId> = self.locals.iter().map(|l| l.ty).collect();
        // A projected drop destroys the FIELD's value, not the aggregate's
        // class. Recording the root type misclassifies a drop through a
        // reference base (the reference itself needs no destroy) as NoDrop,
        // while the emitter legitimately frees the pointee field. The layout
        // map also aliases a pointer/reference type to its pointee's fields,
        // so this walk follows the same place identity the emitter uses.
        let layouts = self.struct_layouts.clone();
        let projected_ty = |root: CompilerTypeId, projection: &[Projection]| {
            let mut ty = root;
            for projection in projection {
                let Projection::Field(index) = projection else {
                    return root;
                };
                let Some((_, next)) = layouts
                    .get(&ty.0)
                    .and_then(|fields| fields.get(*index as usize))
                else {
                    return root;
                };
                ty = make_compiler_type_id(*next);
            }
            ty
        };
        let mut next_id: DropId = 0;
        let mut records: Vec<MirDropRecord> = Vec::new();
        for block in &mut self.blocks {
            for (stmt_idx, instr) in block.instructions.iter_mut().enumerate() {
                if let Instruction::Drop(place, id) = instr {
                    let minted = next_id;
                    next_id += 1;
                    *id = minted;
                    let root = local_tys.get(place.local()).copied().unwrap_or(fallback_ty);
                    let ty = projected_ty(root, place.projection());
                    records.push(MirDropRecord {
                        id: minted,
                        place: place.clone(),
                        ty,
                        location: Location {
                            block: block.id,
                            statement: stmt_idx,
                        },
                        terminal: false,
                        fact: None,
                        retired: None,
                    });
                }
            }
        }
        self.drop_records = records;

        // R-D hardening — lock the identity contract as a post-condition.
        // After ANY commit (including a legitimate re-commit at a later `S*`),
        // every emitted `Drop` must carry a committed record and the committed
        // ids must be exactly `0..n`, unique and contiguous. This is what makes
        // the gate's 1:1 identity match sound; a hypothetical second commit that
        // reset `next_id` without rebuilding would trip this in debug builds.
        debug_assert_eq!(
            self.emitted_drop_ids().len(),
            self.drop_records.len(),
            "R-D: every committed record must be served by exactly one emitted Drop"
        );
        debug_assert!(
            {
                let mut ids = self.emitted_drop_ids();
                ids.sort_unstable();
                ids.iter().enumerate().all(|(i, id)| *id == i)
                    && self.drop_records.iter().enumerate().all(|(i, r)| r.id == i)
            },
            "R-D: committed DropIds must be unique and contiguous 0..n (identity contract)"
        );
    }

    /// Collect the [`DropId`] of every emitted `Instruction::Drop` currently
    /// present, in block order. Used to diff the destruction sites across a
    /// block-removing transform between `S*` and `V` (`optimize_mir`, the
    /// PassManager passes) so that removals are retired by identity rather than
    /// silently lost (owner condition 3).
    pub fn emitted_drop_ids(&self) -> Vec<DropId> {
        let mut ids = Vec::new();
        for block in &self.blocks {
            for instr in &block.instructions {
                if let Instruction::Drop(_, id) = instr {
                    ids.push(*id);
                }
            }
        }
        ids
    }

    /// Snapshot each emitted destruction site as `(DropId, BlockId)` so a pass
    /// can be diffed by the generic whole-block-removal guard
    /// ([`retire_whole_block_removals`]).
    pub fn drop_block_map(&self) -> Vec<(DropId, BlockId)> {
        let mut v = Vec::new();
        for block in &self.blocks {
            for instr in &block.instructions {
                if let Instruction::Drop(_, id) = instr {
                    v.push((*id, block.id));
                }
            }
        }
        v
    }

    /// Generic retirement guard (owner condition 3). Given a pre-pass snapshot
    /// of `(DropId, BlockId)` pairs, retire every active site whose identity
    /// vanished **and** whose block id also vanished — the only legitimate
    /// removal category between `S*` and `V` (whole-block removal). A site whose
    /// identity vanished while its block still exists is an *intra-block* loss
    /// and is deliberately NOT retired, so it remains an evidence gap (R-7
    /// non-vacuity). Returns the ids retired.
    pub fn retire_whole_block_removals(&mut self, before: &[(DropId, BlockId)]) -> Vec<DropId> {
        use std::collections::HashSet;
        let after_ids: HashSet<DropId> = self.emitted_drop_ids().into_iter().collect();
        let after_blocks: HashSet<BlockId> = self.blocks.iter().map(|b| b.id).collect();
        let mut retired = Vec::new();
        for (id, blk) in before {
            if !after_ids.contains(id) && !after_blocks.contains(blk) {
                retired.push(*id);
            }
        }
        if !retired.is_empty() {
            self.retire_drops(&retired, DropRetireReason::Unreachable);
        }
        retired
    }

    /// Explicitly retire every active destruction record whose site was removed
    /// with its block (P2, owner condition 3). The caller (the block-removing
    /// pass) supplies the `DropId`s that disappeared, so retirement is
    /// identity-based and robust to any prior renumbering. A site that vanishes
    /// WITHOUT being passed here keeps `retired == None` and is reported by the
    /// gate as an orphan evidence gap — silent disappearance is never
    /// legitimate.
    pub fn retire_drops(&mut self, removed_ids: &[DropId], reason: DropRetireReason) {
        for rec in self.drop_records.iter_mut() {
            if rec.retired.is_none() && removed_ids.contains(&rec.id) {
                rec.retired = Some(reason);
            }
        }
    }

    /// Build Control Flow Graph for this function
    ///
    /// C1-1 (CFG hardening): the CFG addresses blocks by *position*, so it
    /// requires the canonical coordinate invariant `blocks[i].id == i`. This
    /// boundary check surfaces any violation explicitly instead of silently
    /// mapping an id to the wrong slot (which the old `add_edge` did by
    /// dropping the mismatched edge). The invariant is guaranteed upstream by
    /// `mir_canonicalize::renumber_blocks` after every block-mutating step.
    pub fn build_cfg(&self) -> ControlFlowGraph {
        for (i, block) in self.blocks.iter().enumerate() {
            assert!(
                block.id == i,
                "MirFunction::build_cfg: invariant `blocks[i].id == i` violated \
                 at index {i} (block id = {}); the block coordinates are not \
                 canonical, so the CFG would address the wrong slots",
                block.id
            );
        }
        let mut cfg = ControlFlowGraph::new(self.blocks.len());
        for block in &self.blocks {
            match &block.terminator {
                Terminator::Goto(target) => {
                    cfg.add_edge(block.id, *target);
                }
                Terminator::SwitchInt {
                    targets, otherwise, ..
                } => {
                    for (_, target) in targets {
                        cfg.add_edge(block.id, *target);
                    }
                    cfg.add_edge(block.id, *otherwise);
                }
                Terminator::Call { target, unwind, .. } => {
                    cfg.add_edge(block.id, *target);
                    cfg.add_edge(block.id, *unwind);
                }
                Terminator::DropAndContinue(_, target) => {
                    cfg.add_edge(block.id, *target);
                }
                Terminator::Return { .. } => {
                    // No outgoing edges — function ends
                }
                Terminator::Unreachable => {
                    // No outgoing edges
                }
                Terminator::Throw { cleanup_block, .. } => {
                    // Throw goes only to cleanup_block (which then branches to catch_block).
                    // Do NOT add a direct catch_block edge — that would create a spurious
                    // CFG path that skips cleanup, causing false "use after drop" errors.
                    cfg.add_edge(block.id, *cleanup_block);
                }
                Terminator::TailCall { .. } => {
                    // Tail call replaces current frame — no outgoing edges for CFG
                }
                Terminator::Yield { resume, drop, .. } => {
                    cfg.add_edge(block.id, *resume);
                    if let Some(drop_block) = drop {
                        cfg.add_edge(block.id, *drop_block);
                    }
                }
                Terminator::InlineAsm { target, unwind, .. } => {
                    cfg.add_edge(block.id, *target);
                    if let Some(uw) = unwind {
                        cfg.add_edge(block.id, *uw);
                    }
                }
                Terminator::CoroutineDrop {
                    continue_target,
                    unwind_target,
                } => {
                    cfg.add_edge(block.id, *continue_target);
                    if let Some(uw) = unwind_target {
                        cfg.add_edge(block.id, *uw);
                    }
                }
                Terminator::Break { target } => {
                    cfg.add_edge(block.id, *target);
                }
                Terminator::Continue { target } => {
                    cfg.add_edge(block.id, *target);
                }
            }
        }
        cfg
    }
}

impl Default for MirFunction {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Move Paths - Track where values can be moved (like rustc)
// ============================================================================

/// ID for a move path
pub type MovePathId = usize;

/// State of a move path
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovePathState {
    /// Variable has not been moved
    Unmoved,
    /// Variable has been moved
    Moved,
    /// Variable is borrowed (with kind)
    Borrowed(BorrowKind),
}

/// A move path represents a location that can be moved
#[derive(Debug, Clone)]
pub struct MovePath {
    /// The place this path represents
    pub place: Place,
    /// Parent move path (if this is a field/element)
    pub parent: Option<MovePathId>,
    /// Child move paths (fields/elements)
    pub children: Vec<MovePathId>,
    /// Current state
    pub state: MovePathState,
}

impl MovePath {
    pub fn new(place: Place, parent: Option<MovePathId>) -> Self {
        MovePath {
            place,
            parent,
            children: Vec::new(),
            state: MovePathState::Unmoved,
        }
    }

    pub fn mark_moved(&mut self) {
        self.state = MovePathState::Moved;
    }

    pub fn mark_borrowed(&mut self, kind: BorrowKind) {
        self.state = MovePathState::Borrowed(kind);
    }

    pub fn is_moved(&self) -> bool {
        matches!(self.state, MovePathState::Moved)
    }

    pub fn is_borrowed(&self) -> bool {
        matches!(self.state, MovePathState::Borrowed(_))
    }
}

/// Move data contains all move paths for a function
#[derive(Debug, Clone)]
pub struct MoveData {
    /// All move paths
    paths: Vec<MovePath>,
    /// Fast lookup: Place -> MovePathId
    place_map: HashMap<Place, MovePathId>,
}

impl MoveData {
    pub fn new() -> Self {
        MoveData {
            paths: Vec::new(),
            place_map: HashMap::new(),
        }
    }

    /// Create a move path for a place
    pub fn create_path(&mut self, place: Place, parent: Option<MovePathId>) -> MovePathId {
        let id = self.paths.len();

        // Add to parent children
        if let Some(pid) = parent {
            if pid < self.paths.len() {
                self.paths[pid].children.push(id);
            }
        }

        // Create new path
        let path = MovePath::new(place.clone(), parent);
        self.paths.push(path);
        self.place_map.insert(place, id);

        id
    }

    /// Get a move path by ID
    pub fn get_path(&self, id: MovePathId) -> Option<&MovePath> {
        self.paths.get(id)
    }

    /// Get a mutable move path by ID
    pub fn get_path_mut(&mut self, id: MovePathId) -> Option<&mut MovePath> {
        self.paths.get_mut(id)
    }

    /// Get move path ID for a place
    pub fn get_path_id(&self, place: &Place) -> Option<MovePathId> {
        self.place_map.get(place).copied()
    }

    /// Mark a path as moved
    pub fn mark_moved(&mut self, id: MovePathId) {
        if let Some(path) = self.paths.get_mut(id) {
            path.mark_moved();
        }
    }

    /// Mark a path as borrowed
    pub fn mark_borrowed(&mut self, id: MovePathId, kind: BorrowKind) {
        if let Some(path) = self.paths.get_mut(id) {
            path.mark_borrowed(kind);
        }
    }

    /// Get all paths
    pub fn paths(&self) -> &[MovePath] {
        &self.paths
    }
}

impl Default for MoveData {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Control Flow Graph
// ============================================================================

/// Control Flow Graph for dataflow analysis
#[derive(Debug, Clone)]
pub struct ControlFlowGraph {
    /// Successors for each block
    successors: Vec<Vec<BlockId>>,
    /// Predecessors for each block  
    predecessors: Vec<Vec<BlockId>>,
}

impl ControlFlowGraph {
    pub fn new(num_blocks: usize) -> Self {
        ControlFlowGraph {
            successors: vec![Vec::new(); num_blocks],
            predecessors: vec![Vec::new(); num_blocks],
        }
    }

    /// Add a CFG edge `from -> to`.
    ///
    /// C1-1 (CFG hardening): an edge referencing an out-of-range block id is a
    /// **structural error**, not something to drop silently. Previously the
    /// method dropped such edges, hiding the fault and silently producing a CFG
    /// that disagreed with the terminators. The public signature is unchanged
    /// (`()`); the explicit failure mechanism is an assertion, which is
    /// compatible with every current caller (`build_cfg` builds only in-range
    /// edges under the `blocks[i].id == i` invariant).
    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        assert!(
            from < self.successors.len(),
            "ControlFlowGraph::add_edge: source block id {from} out of range \
             (num_blocks = {}); refusing to silently drop the edge",
            self.successors.len()
        );
        assert!(
            to < self.predecessors.len(),
            "ControlFlowGraph::add_edge: target block id {to} out of range \
             (num_blocks = {}); refusing to silently drop the edge",
            self.predecessors.len()
        );
        self.successors[from].push(to);
        self.predecessors[to].push(from);
    }

    /// Successors of `block`.
    ///
    /// C1-1 (CFG hardening): an out-of-range id is a structural error and MUST
    /// NOT be reported as "a valid block with no successors". Previously this
    /// returned `&[]` for any out-of-range id, making an invalid id
    /// indistinguishable from a real sink block. The public signature is
    /// unchanged; the explicit failure mechanism is an assertion. Callers that
    /// can receive untrusted ids already guard the range themselves (e.g.
    /// `detector_nll::reachable_blocks`), so this never fires on valid input.
    pub fn successors(&self, block: BlockId) -> &[BlockId] {
        assert!(
            block < self.successors.len(),
            "ControlFlowGraph::successors: block id {block} out of range \
             (num_blocks = {}); refusing to report an invalid id as a block",
            self.successors.len()
        );
        &self.successors[block]
    }

    /// Predecessors of `block`.
    ///
    /// C1-1 (CFG hardening): see [`ControlFlowGraph::successors`]. An
    /// out-of-range id is a structural error, never "a block with no
    /// predecessors".
    pub fn predecessors(&self, block: BlockId) -> &[BlockId] {
        assert!(
            block < self.predecessors.len(),
            "ControlFlowGraph::predecessors: block id {block} out of range \
             (num_blocks = {}); refusing to report an invalid id as a block",
            self.predecessors.len()
        );
        &self.predecessors[block]
    }
}

// ============================================================================
// Dataflow Framework
// ============================================================================

/// Dataflow analysis trait - generic framework for liveness, borrow, and move analysis
pub trait DataflowAnalysis {
    /// The state type for the analysis
    type State: Clone + PartialEq;

    /// Initialize the state (entry of function)
    fn init(&self) -> Self::State;

    /// Initial state for a particular basic block. Most analyses use the same
    /// empty seed everywhere; analyses with function-entry facts may override
    /// this without encoding them as synthetic MIR instructions.
    fn init_for_block(&self, _block: BlockId, _entry: BlockId) -> Self::State {
        self.init()
    }

    /// Transfer function - apply an instruction to update state
    fn transfer(&self, state: &mut Self::State, instr: &Instruction);

    /// Transfer function applied to the block terminator (per program point).
    /// Defaults to no effect so analyses only interested in instructions are unaffected.
    fn transfer_terminator(&self, _state: &mut Self::State, _term: &Terminator) {}

    /// Join two states together (for merge points)
    fn join(&self, state1: &Self::State, state2: &Self::State) -> Self::State;
}

/// Worklist-based dataflow solver
pub struct DataflowSolver<Analysis: DataflowAnalysis> {
    analysis: Analysis,
}

impl<Analysis: DataflowAnalysis> DataflowSolver<Analysis> {
    pub fn new(analysis: Analysis) -> Self {
        DataflowSolver { analysis }
    }

    /// Solve dataflow using worklist algorithm
    pub fn solve(&self, mir: &MirFunction, cfg: &ControlFlowGraph) -> Vec<Analysis::State> {
        let num_blocks = mir.blocks.len();
        if num_blocks == 0 {
            return Vec::new();
        }

        // Initialize states for each block
        let mut states: Vec<Analysis::State> = (0..num_blocks)
            .map(|block| self.analysis.init_for_block(block, mir.entry))
            .collect();
        let mut worklist: Vec<BlockId> = (0..num_blocks).collect();

        // Worklist algorithm
        while let Some(block_id) = worklist.pop() {
            let old_state = states[block_id].clone();

            // Compute new state by transfer function
            let mut new_state = old_state.clone();

            for instr in &mir.blocks[block_id].instructions {
                self.analysis.transfer(&mut new_state, instr);
            }
            self.analysis
                .transfer_terminator(&mut new_state, &mir.blocks[block_id].terminator);

            // Propagate to successors
            for &succ in cfg.successors(block_id) {
                let succ_state = &mut states[succ];
                let joined = self.analysis.join(succ_state, &new_state);

                if *succ_state != joined {
                    *succ_state = joined;
                    if !worklist.contains(&succ) {
                        worklist.push(succ);
                    }
                }
            }
        }

        states
    }
}

/// Liveness analysis - example dataflow analysis
#[derive(Clone)]
pub struct LivenessAnalysis {
    /// Variables that are live at each point
    _live_variables: Vec<std::collections::HashSet<LocalId>>,
}

impl LivenessAnalysis {
    pub fn new() -> Self {
        LivenessAnalysis {
            _live_variables: Vec::new(),
        }
    }
}

impl Default for LivenessAnalysis {
    fn default() -> Self {
        Self::new()
    }
}

impl DataflowAnalysis for LivenessAnalysis {
    type State = std::collections::HashSet<LocalId>;

    fn init(&self) -> Self::State {
        std::collections::HashSet::new()
    }

    fn transfer(&self, state: &mut Self::State, instr: &Instruction) {
        match instr {
            Instruction::StorageLive(local) => {
                state.insert(*local);
            }
            Instruction::StorageDead(local) => {
                state.remove(local);
            }
            Instruction::Assign(place, rvalue) => {
                // If the place is used, the local becomes dead
                let local = place.local();
                state.remove(&local);

                // If rvalue uses a local, it becomes live
                self.transfer_rvalue(state, rvalue);
            }
            Instruction::Drop(place, _) => {
                let local = place.local();
                state.remove(&local);
            }
        }
    }

    fn join(&self, state1: &Self::State, state2: &Self::State) -> Self::State {
        let mut result = state1.clone();
        result.extend(state2.iter().cloned());
        result
    }
}

impl LivenessAnalysis {
    fn transfer_rvalue(&self, state: &mut std::collections::HashSet<LocalId>, rvalue: &Rvalue) {
        match rvalue {
            Rvalue::Use(_, op) => {
                self.transfer_operand(state, op);
            }
            Rvalue::Borrow(_, _, place) => {
                // Borrow doesn't move ownership, but the place is accessed
                let local = place.local();
                state.insert(local);
            }
            Rvalue::BinaryOp(_, _, op1, op2) => {
                self.transfer_operand(state, op1);
                self.transfer_operand(state, op2);
            }
            Rvalue::UnaryOp(_, _, op) => {
                self.transfer_operand(state, op);
            }
            Rvalue::Cast(_, op, _) => {
                self.transfer_operand(state, op);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.transfer_operand(state, object);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, op) in fields {
                    self.transfer_operand(state, op);
                }
            }
            Rvalue::Dereference(_, place) => {
                // Dereference reads from the place
                state.insert(place.local());
            }
            Rvalue::VirtualCall {
                receiver,
                vtable,
                args,
                ..
            } => {
                state.insert(receiver.local());
                state.insert(vtable.local());
                for arg in args {
                    self.transfer_operand(state, arg);
                }
            }
        }
    }

    fn transfer_operand(&self, state: &mut std::collections::HashSet<LocalId>, operand: &Operand) {
        match operand {
            Operand::Copy(_, place) | Operand::Move(_, place) => {
                state.insert(place.local());
            }
            Operand::Constant(_, _) => {}
        }
    }
}

// ============================================================================
// ============================================================================
// Type Classification (Copy vs Move)
// ============================================================================

/// Classification of types for ownership purposes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeKind {
    /// Copy type - value is copied when assigned
    Copy,
    /// Move type - value is moved when assigned
    Move,
    /// Reference type - borrowed pointer
    Reference,
    /// Primitive type - can be copied
    Primitive,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stage 1A (D.2 / MIR-RECORD-LOCATION-SYNC-CONTRACT-01): removing
    /// instructions *before* a record's serving instruction must shift the
    /// record to the surviving index — never leave it at the stale coordinate —
    /// and a record whose serving instruction was itself removed must become an
    /// explicit orphan (never silently rebound to a neighbouring instruction).
    #[test]
    fn test_apply_dce_index_shifts_moves_records_and_orphans_removed_sites() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        {
            let blk = mir
                .blocks
                .iter_mut()
                .find(|blk| blk.id == b0)
                .expect("the added block exists");
            for _ in 0..3 {
                blk.instructions.push(Instruction::StorageLive(0));
            }
        }
        // A borrow whose serving instruction is OLD index 2 (survives at 1).
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block: b0,
                statement: 2,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        // A move record whose serving instruction is OLD index 0 (removed).
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 0,
            },
            terminal: false,
            fact: None,
        });

        // DCE removed OLD index 0 from this block.
        mir.apply_dce_index_shifts(&[(b0, vec![0])]);

        assert_eq!(
            mir.borrows[0].location,
            Location {
                block: b0,
                statement: 1
            },
            "the surviving borrow must shift 2 -> 1, never stay at the stale index"
        );
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: b0,
                statement: ORPHAN_SENTINEL
            },
            "a record whose serving instruction was removed must become an explicit orphan"
        );
        assert_ne!(mir.move_records[0].location.statement, 0, "never rebound");
        assert_eq!(
            mir.move_records.len(),
            1,
            "no substitute record is invented"
        );
        assert_eq!(mir.borrows.len(), 1, "no substitute record is invented");
    }

    /// 1B/Defect-2: the drop pipeline both removes (`Dead` drops) and inserts /
    /// expands instructions, so it reports a full `old -> new` map (not just a
    /// removed-index list). This checks a map that contains a removal, an
    /// insertion shift, and a serving site: records follow, a record whose site
    /// was removed is orphaned, and terminal records are left alone.
    #[test]
    fn test_apply_statement_remap_removal_and_insertion() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        for _ in 0..5 {
            mir.blocks[0].instructions.push(Instruction::StorageLive(0));
        }
        // Borrow on OLD index 4 (survives at 4).
        mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block: b0,
                statement: 4,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });
        // Move record on OLD index 3 (an inserted instruction below pushes it to
        // NEW 3 in this map, i.e. it must follow its shifted serving site).
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 3,
            },
            terminal: false,
            fact: None,
        });
        // Move record on OLD index 1, which this map removes entirely.
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 1,
            },
            terminal: false,
            fact: None,
        });
        // Terminal record: must be skipped (re-anchored by the gate, not here).
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 4,
            },
            terminal: true,
            fact: None,
        });

        // old -> new: 0->0 ; 1->None (removed) ; 2->1 ; 3->3 (one instruction
        // inserted at NEW 2) ; 4->4.
        let map = vec![Some(0usize), None, Some(1), Some(3), Some(4)];
        mir.apply_statement_remap(&[(b0, map)]);

        assert_eq!(
            mir.borrows[0].location.statement, 4,
            "a surviving borrow is remapped through the same map"
        );
        assert_eq!(
            mir.move_records[0].location.statement, 3,
            "a record follows the insertion shift of its serving site"
        );
        assert_eq!(
            mir.move_records[1].location.statement, ORPHAN_SENTINEL,
            "a record whose serving site was removed is orphaned, never rebound"
        );
        assert_eq!(
            mir.move_records[2].location.statement, 4,
            "terminal records are not touched by the remap"
        );
        assert_eq!(
            mir.move_records.len(),
            3,
            "no record is invented or dropped"
        );
        assert_eq!(mir.borrows.len(), 1, "no borrow is invented or dropped");
    }

    // ============================================================================
    // Place Tests
    // ============================================================================

    #[test]
    fn test_place_construction() {
        let p = Place::local_only(0).field(1).index(2);

        assert_eq!(p.local(), 0);
    }

    #[test]
    fn test_place_field_projection() {
        let p = Place::local_only(5).field(2);
        assert_eq!(p.local(), 5);
    }

    #[test]
    fn test_place_deref() {
        let p = Place::local_only(3).deref();
        assert_eq!(p.local(), 3);
    }

    #[test]
    fn test_place_chained_projections() {
        // Test: x.field[0].deref
        let p = Place::local_only(1).field(0).index(1).deref();

        assert_eq!(p.local(), 1);
    }

    // ============================================================================
    // MIR Function Tests
    // ============================================================================

    #[test]
    fn test_mir_function() {
        let mut mir = MirFunction::new();

        let x = mir.add_local(TypeId(0), Mutability::Immutable, Some("x".to_string()));
        let y = mir.add_local(TypeId(0), Mutability::Mutable, Some("y".to_string()));

        assert_eq!(x, 0);
        assert_eq!(y, 1);
    }

    #[test]
    fn test_mir_blocks() {
        let mut mir = MirFunction::new();

        let entry = mir.add_block();
        let loop_block = mir.add_block();
        let exit = mir.add_block();

        assert_eq!(entry, 0);
        assert_eq!(loop_block, 1);
        assert_eq!(exit, 2);
        assert_eq!(mir.blocks.len(), 3);
    }

    #[test]
    fn test_mir_borrows() {
        let mut mir = MirFunction::new();

        let borrow_id = mir.add_borrow(BorrowData {
            place: Place::local_only(0),
            kind: BorrowKind::Shared,
            region: 0,
            location: Location {
                block: 0,
                statement: 0,
            },
            fact: None,
            origin: BorrowOrigin::Source,
        });

        assert_eq!(borrow_id, 0);
        assert_eq!(mir.borrows.len(), 1);
    }

    // ============================================================================
    // Control Flow Graph Tests
    // ============================================================================

    #[test]
    fn test_cfg_basic() {
        let mut cfg = ControlFlowGraph::new(3);

        cfg.add_edge(0, 1); // entry -> loop
        cfg.add_edge(1, 1); // loop -> loop (self-loop)
        cfg.add_edge(1, 2); // loop -> exit

        // Check successors
        assert_eq!(cfg.successors(0), vec![1].as_slice());
        assert_eq!(cfg.successors(1), vec![1, 2].as_slice());
        assert_eq!(cfg.successors(2), &[] as &[usize]);

        // Check predecessors
        assert_eq!(cfg.predecessors(0), &[] as &[usize]);
        assert_eq!(cfg.predecessors(1), vec![0, 1].as_slice());
        assert_eq!(cfg.predecessors(2), vec![1].as_slice());
    }

    // ============================================================================
    // C1-1 CFG hardening tests (no silent drop; OOR is an explicit error)
    // ============================================================================

    /// A valid edge whose endpoints are in range is stored (unchanged behavior).
    #[test]
    fn test_cfg_add_edge_valid_is_stored() {
        let mut cfg = ControlFlowGraph::new(2);
        cfg.add_edge(0, 1);
        assert_eq!(cfg.successors(0), vec![1].as_slice());
        assert_eq!(cfg.predecessors(1), vec![0].as_slice());
    }

    /// An in-range id with no edges is a legitimate sink (empty, not an error).
    #[test]
    fn test_cfg_in_range_empty_is_a_valid_sink() {
        let cfg = ControlFlowGraph::new(2);
        assert_eq!(cfg.successors(0), &[] as &[BlockId]);
        assert_eq!(cfg.predecessors(1), &[] as &[BlockId]);
    }

    /// C1-1: an out-of-range SOURCE is a structural error, never a silent drop.
    #[test]
    #[should_panic(expected = "out of range")]
    fn test_cfg_add_edge_from_out_of_range_panics() {
        let mut cfg = ControlFlowGraph::new(2);
        cfg.add_edge(5, 1);
    }

    /// C1-1: an out-of-range TARGET is a structural error, never a silent drop.
    #[test]
    #[should_panic(expected = "out of range")]
    fn test_cfg_add_edge_to_out_of_range_panics() {
        let mut cfg = ControlFlowGraph::new(2);
        cfg.add_edge(0, 7);
    }

    /// C1-1: an out-of-range id must NOT be reported as a valid block with no
    /// successors.
    #[test]
    #[should_panic(expected = "out of range")]
    fn test_cfg_successors_out_of_range_panics() {
        let cfg = ControlFlowGraph::new(2);
        let _ = cfg.successors(9);
    }

    /// C1-1: an out-of-range id must NOT be reported as a valid block with no
    /// predecessors.
    #[test]
    #[should_panic(expected = "out of range")]
    fn test_cfg_predecessors_out_of_range_panics() {
        let cfg = ControlFlowGraph::new(2);
        let _ = cfg.predecessors(9);
    }

    /// `build_cfg` accepts a canonical function and builds the expected edges.
    #[test]
    fn test_build_cfg_accepts_canonical_ids() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        mir.blocks[b0].terminator = Terminator::Goto(b1);
        mir.blocks[b1].terminator = Terminator::Unreachable;

        let cfg = mir.build_cfg();
        assert_eq!(cfg.successors(b0), vec![b1].as_slice());
        assert_eq!(cfg.predecessors(b1), vec![b0].as_slice());
        assert_eq!(cfg.successors(b1), &[] as &[BlockId]);
    }

    /// C1-1 boundary check: `build_cfg` rejects a function whose block ids no
    /// longer match their positions (the coordinate invariant is violated).
    #[test]
    #[should_panic(expected = "blocks[i].id == i")]
    fn test_build_cfg_rejects_noncanonical_ids() {
        let mut mir = MirFunction::new();
        let _b0 = mir.add_block();
        let _b1 = mir.add_block();
        // Break the canonical coordinate invariant without adding/removing a
        // block: id 1 no longer equals its position.
        mir.blocks[1].id = 5;
        let _ = mir.build_cfg();
    }

    /// Review point R-C1-1(a): a block gap created by removal (as DCE's Phase-1
    /// `retain` does) is *repaired* by the Design-C densification
    /// (`renumber_blocks`) before any CFG is built — so the invariant holds at
    /// the CFG-construction boundary. Without the renumber this test would trip
    /// `test_build_cfg_rejects_noncanonical_ids`' assertion.
    #[test]
    fn test_build_cfg_after_renumber_block_is_canonical() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        let b2 = mir.add_block();
        mir.blocks[b0].terminator = Terminator::Goto(b2);
        mir.blocks[b1].terminator = Terminator::Unreachable;
        mir.blocks[b2].terminator = Terminator::Unreachable;

        // Simulate DCE Phase-1: drop the middle block WITHOUT renumbering.
        mir.blocks.retain(|b| b.id != b1);
        assert_eq!(mir.blocks.len(), 2);
        assert_eq!(mir.blocks[1].id, 2, "gap opened by removal");

        // Design-C densification restores the canonical coordinate.
        crate::mir_canonicalize::renumber_blocks(&mut mir);
        for (i, b) in mir.blocks.iter().enumerate() {
            assert_eq!(b.id, i, "renumber_blocks must restore blocks[i].id == i");
        }

        // The boundary check now passes and the retargeted edge is correct.
        let cfg = mir.build_cfg();
        assert_eq!(cfg.successors(0).len(), 1);
        assert_eq!(cfg.successors(0)[0], 1);
    }

    /// Review point R-C1-1(a): `canonicalize` (the first pipeline pass) leaves
    /// canonical coordinates, so its output is safe to feed to `build_cfg`.
    #[test]
    fn test_canonicalize_preserves_canonical_ids() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block(); // empty Goto-fork — removable
        let b2 = mir.add_block();
        mir.blocks[b0]
            .instructions
            .push(Instruction::StorageLive(0));
        mir.blocks[b0].terminator = Terminator::Goto(b1);
        mir.blocks[b1].terminator = Terminator::Goto(b2);
        mir.blocks[b2].terminator = Terminator::Unreachable;

        let changes = crate::mir_canonicalize::canonicalize(&mut mir);
        assert!(changes > 0, "the empty Goto-fork block should be removed");
        for (i, b) in mir.blocks.iter().enumerate() {
            assert_eq!(b.id, i, "canonicalize must leave blocks[i].id == i");
        }
        // Reaching this line proves the boundary check accepted the
        // canonicalized output (a non-canonical coordinate would have panicked
        // above). Any successor must be an in-range block id.
        let cfg = mir.build_cfg();
        assert!(cfg.successors(0).iter().all(|&s| s < mir.blocks.len()));
    }

    // ============================================================================
    // Move Path Tests
    // ============================================================================

    #[test]
    fn test_move_path_creation() {
        let mut move_data = MoveData::new();

        let root_id = move_data.create_path(Place::local_only(0), None);
        let field_id = move_data.create_path(Place::local_only(0).field(1), Some(root_id));

        assert_eq!(root_id, 0);
        assert_eq!(field_id, 1);

        // Check parent relationship
        let root = move_data.get_path(root_id).unwrap();
        assert_eq!(root.parent, None);

        let field = move_data.get_path(field_id).unwrap();
        assert_eq!(field.parent, Some(root_id));
    }

    #[test]
    fn test_move_path_state() {
        let mut move_data = MoveData::new();
        let path_id = move_data.create_path(Place::local_only(0), None);

        // Initial state should be Unmoved
        let path = move_data.get_path(path_id).unwrap();
        assert!(matches!(path.state, MovePathState::Unmoved));

        // Mark as moved
        move_data.mark_moved(path_id);
        let path = move_data.get_path(path_id).unwrap();
        assert!(matches!(path.state, MovePathState::Moved));
    }

    #[test]
    fn test_move_path_borrowed() {
        let mut move_data = MoveData::new();
        let path_id = move_data.create_path(Place::local_only(0), None);

        // Mark as borrowed
        move_data.mark_borrowed(path_id, BorrowKind::Mutable);

        let path = move_data.get_path(path_id).unwrap();
        assert!(matches!(
            path.state,
            MovePathState::Borrowed(BorrowKind::Mutable)
        ));
    }

    #[test]
    fn test_place_map_lookup() {
        let mut move_data = MoveData::new();
        let place = Place::local_only(5);
        let path_id = move_data.create_path(place.clone(), None);

        // Check lookup
        let found_id = move_data.get_path_id(&place);
        assert_eq!(found_id, Some(path_id));

        // Check non-existent
        let not_found = move_data.get_path_id(&Place::local_only(99));
        assert_eq!(not_found, None);
    }

    // ============================================================================
    // Liveness Analysis Tests
    // ============================================================================

    #[test]
    fn test_liveness_analysis_storage_live() {
        let analysis = LivenessAnalysis::new();
        let state = analysis.init();

        // StorageLive should add variable to live set
        let mut live_set = state;
        analysis.transfer(&mut live_set, &Instruction::StorageLive(5));

        assert!(live_set.contains(&5));
    }

    #[test]
    fn test_liveness_analysis_storage_dead() {
        let analysis = LivenessAnalysis::new();
        let mut live_set = std::collections::HashSet::new();
        live_set.insert(3);

        // StorageDead should remove variable from live set
        analysis.transfer(&mut live_set, &Instruction::StorageDead(3));

        assert!(!live_set.contains(&3));
    }

    #[test]
    fn test_liveness_analysis_assign() {
        let analysis = LivenessAnalysis::new();
        let mut live_set = std::collections::HashSet::new();
        live_set.insert(1); // Variable 1 is live

        // Assign to variable 0 should make 0 dead and use 1
        let place = Place::local_only(0);
        let rvalue = Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1)));
        analysis.transfer(&mut live_set, &Instruction::Assign(place, rvalue));

        assert!(!live_set.contains(&0)); // 0 is now dead (assigned to)
        assert!(live_set.contains(&1)); // 1 is still live (used)
    }

    #[test]
    fn test_liveness_join() {
        let analysis = LivenessAnalysis::new();

        let set1: std::collections::HashSet<LocalId> = vec![1, 2].into_iter().collect();
        let set2: std::collections::HashSet<LocalId> = vec![2, 3].into_iter().collect();

        let joined = analysis.join(&set1, &set2);

        assert!(joined.contains(&1));
        assert!(joined.contains(&2));
        assert!(joined.contains(&3));
    }

    // ============================================================================
    // TypeKind Tests
    // ============================================================================

    #[test]
    fn test_type_kind_equality() {
        assert_eq!(TypeKind::Copy, TypeKind::Copy);
        assert_eq!(TypeKind::Move, TypeKind::Move);
        assert_eq!(TypeKind::Reference, TypeKind::Reference);
        assert_eq!(TypeKind::Primitive, TypeKind::Primitive);
    }

    #[test]
    fn test_type_kind_inequality() {
        assert_ne!(TypeKind::Copy, TypeKind::Move);
        assert_ne!(TypeKind::Reference, TypeKind::Primitive);
    }

    // ============================================================================
    // R-D Identity Contract Tests
    // ============================================================================

    fn drop_bearing_fn() -> MirFunction {
        let mut b0 = BasicBlock::new(0);
        b0.instructions = vec![Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED)];
        b0.terminator = Terminator::Return { value: None };
        let mut b1 = BasicBlock::new(1);
        b1.instructions = vec![
            Instruction::Drop(Place::local_only(1), DROP_ID_UNASSIGNED),
            Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED),
        ];
        b1.terminator = Terminator::Return { value: None };
        let mut f = MirFunction::new();
        f.name = Some("rd".to_string());
        f.blocks = vec![b0, b1];
        f
    }

    /// R-D — `commit_drop_schedule` assigns unique, contiguous `0..n` ids and
    /// every emitted `Drop` has a matching record (the identity contract the
    /// gate relies on). The post-condition is also asserted in the function.
    #[test]
    fn commit_assigns_unique_contiguous_ids() {
        let mut f = drop_bearing_fn();
        f.commit_drop_schedule(TypeId(0));
        let mut ids = f.emitted_drop_ids();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![0, 1, 2],
            "emitted Drop ids are unique and contiguous"
        );
        assert_eq!(f.drop_records.len(), 3);
        assert!(f.drop_records.iter().enumerate().all(|(i, r)| r.id == i));
    }

    /// R-D — a legitimate re-commit at a later `S*` rebuilds the schedule
    /// consistently (no id reuse, no ghost record, retirement cleared).
    #[test]
    fn recommit_rebuilds_schedule_consistently() {
        let mut f = drop_bearing_fn();
        f.commit_drop_schedule(TypeId(0));
        // Simulate a site that vanished before the new S*: drop the record with
        // id 1 (the first Drop of block 1) and re-commit.
        f.blocks[1]
            .instructions
            .retain(|i| !matches!(i, Instruction::Drop(_, id) if *id == 1));
        f.commit_drop_schedule(TypeId(0));

        let mut ids = f.emitted_drop_ids();
        ids.sort_unstable();
        assert_eq!(ids, vec![0, 1], "re-commit re-mints a clean 0..n schedule");
        assert_eq!(f.drop_records.len(), 2);
        assert!(f.drop_records.iter().all(|r| r.retired.is_none()));
    }
}

// ============================================================================
// MIR JSON Printer
// ============================================================================

/// Convert MIR to JSON format for debugging/comparison
impl MirFunction {
    pub fn to_json(&self) -> String {
        let mut json = String::new();
        json.push_str("{\n");
        json.push_str(&format!(
            "  \"name\": \"{}\",\n",
            self.name.as_deref().unwrap_or("<unnamed>")
        ));
        json.push_str(&format!("  \"entry\": {},\n", self.entry));
        json.push_str(&format!("  \"param_count\": {},\n", self.param_count));
        json.push_str(&format!("  \"locals\": {},\n", self.locals_to_json()));
        json.push_str(&format!("  \"blocks\": {},\n", self.blocks_to_json()));
        json.push_str(&format!("  \"is_entry\": {}\n", self.is_entry));
        json.push_str("}\n");
        json
    }

    fn locals_to_json(&self) -> String {
        let entries: Vec<String> = self
            .locals
            .iter()
            .enumerate()
            .map(|(i, local)| format!("    \"{}\": {{\"ty\": {}}}", i, local.ty.0))
            .collect();
        format!("[\n{}\n  ]", entries.join(",\n"))
    }

    fn blocks_to_json(&self) -> String {
        let entries: Vec<String> = self
            .blocks
            .iter()
            .map(|b| format!("    {}", b.to_json()))
            .collect();
        format!("[\n{}\n  ]", entries.join(",\n"))
    }
}

impl BasicBlock {
    pub fn to_json(&self) -> String {
        let mut json = String::new();
        json.push_str("{\n");
        json.push_str(&format!("      \"id\": {},\n", self.id));
        json.push_str(&format!(
            "      \"instructions\": {},\n",
            self.instructions_to_json()
        ));
        json.push_str(&format!(
            "      \"terminator\": {}\n",
            self.terminator_to_json()
        ));
        json.push_str("    }");
        json
    }

    fn instructions_to_json(&self) -> String {
        let entries: Vec<String> = self
            .instructions
            .iter()
            .map(|i| format!("\"{}\"", instruction_to_json(i)))
            .collect();
        format!("[{}]", entries.join(", "))
    }

    fn terminator_to_json(&self) -> String {
        terminator_to_json(&self.terminator)
    }
}

fn instruction_to_json(instr: &Instruction) -> String {
    match instr {
        Instruction::StorageLive(l) => format!("StorageLive({})", l),
        Instruction::StorageDead(l) => format!("StorageDead({})", l),
        Instruction::Assign(place, rvalue) => {
            format!(
                "Assign({}, {})",
                place_to_json(place),
                rvalue_to_json(rvalue)
            )
        }
        Instruction::Drop(place, _) => format!("Drop({})", place_to_json(place)),
    }
}

fn place_to_json(place: &Place) -> String {
    match place {
        Place::Local {
            local, projection, ..
        } => {
            if projection.is_empty() {
                format!("{}", local)
            } else {
                format!("{}[{}]", local, projections_to_json(projection))
            }
        }
    }
}

fn projections_to_json(proj: &[Projection]) -> String {
    proj.iter()
        .map(|p| match p {
            Projection::Field(f) => format!(".f{}", f),
            Projection::Index(i) => format!(".i[{}]", i),
            Projection::ConstantIndex { offset, .. } => format!(".ci({})", offset),
            Projection::Subslice { from, to, .. } => format!(".slice({},{})", from, to),
            Projection::Downcast(d) => format!(".variant({})", d),
            Projection::Deref => ".deref".to_string(),
        })
        .collect()
}

fn rvalue_to_json(rv: &Rvalue) -> String {
    match rv {
        Rvalue::Use(_, op) => format!("use({})", operand_to_json(op)),
        Rvalue::Borrow(_, kind, place) => format!("borrow({:?}, {})", kind, place_to_json(place)),
        Rvalue::BinaryOp(_, op, lhs, rhs) => {
            format!(
                "binop({:?}, {}, {})",
                op,
                operand_to_json(lhs),
                operand_to_json(rhs)
            )
        }
        Rvalue::UnaryOp(_, op, op2) => format!("unaryop({:?}, {})", op, operand_to_json(op2)),
        Rvalue::Cast(_, op, ty) => format!("cast({}, {})", operand_to_json(op), ty.0),
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            field,
            ..
        } => {
            format!("field_access({}, \"{}\")", operand_to_json(object), field)
        }
        Rvalue::StructConstruct {
            result_ty: _,
            struct_type,
            fields,
        } => {
            let f: Vec<String> = fields
                .iter()
                .map(|(n, o)| format!("\"{}\": {}", n, operand_to_json(o)))
                .collect();
            format!("struct_construct(\"{}\", {{{}}}", struct_type, f.join(", "))
        }
        Rvalue::Dereference(_, place) => format!("deref({})", place_to_json(place)),
        Rvalue::VirtualCall {
            method_name,
            method_index,
            ..
        } => {
            format!("virtual_call(\"{}\", index={})", method_name, method_index)
        }
    }
}

fn operand_to_json(op: &Operand) -> String {
    match op {
        Operand::Copy(_, place) => format!("copy({})", place_to_json(place)),
        Operand::Move(_, place) => format!("move({})", place_to_json(place)),
        Operand::Constant(_, c) => constant_to_json(c),
    }
}

fn constant_to_json(c: &Constant) -> String {
    match c {
        Constant::Int(i) => format!("Int({})", i),
        Constant::Float(f) => format!("Float({})", f),
        Constant::Bool(b) => format!("Bool({})", b),
        Constant::Char(ch) => format!("Char('{}')", ch),
        Constant::String(s) => format!("String(\"{}\")", s),
    }
}

fn terminator_to_json(term: &Terminator) -> String {
    match term {
        Terminator::Goto(target) => format!("Goto({})", target),
        Terminator::SwitchInt {
            discr,
            targets,
            otherwise,
        } => {
            let t: Vec<String> = targets
                .iter()
                .map(|(v, t)| format!("({},{})", v, t))
                .collect();
            format!(
                "SwitchInt(discr={}, targets=[{}], otherwise={})",
                operand_to_json(discr),
                t.join(", "),
                otherwise
            )
        }
        Terminator::Call {
            func, args, target, ..
        } => {
            let a: Vec<String> = args.iter().map(|arg| operand_to_json(arg)).collect();
            format!(
                "Call(func={}, args=[{}], target={})",
                operand_to_json(func),
                a.join(", "),
                target
            )
        }
        Terminator::Return { value } => match value {
            Some(v) => format!("Return(Some({}))", operand_to_json(v)),
            None => "Return(None)".to_string(),
        },
        Terminator::Unreachable => "Unreachable".to_string(),
        Terminator::DropAndContinue(place, target) => {
            format!("DropAndContinue({}, {})", place_to_json(place), target)
        }
        Terminator::Throw {
            value, catch_block, ..
        } => {
            format!(
                "Throw(value={}, catch={})",
                operand_to_json(value),
                catch_block
            )
        }
        Terminator::TailCall { func, args } => {
            let a: Vec<String> = args.iter().map(|arg| operand_to_json(arg)).collect();
            format!(
                "TailCall(func={}, args=[{}])",
                operand_to_json(func),
                a.join(", ")
            )
        }
        Terminator::Yield { value, resume, .. } => {
            format!("Yield(value={}, resume={})", operand_to_json(value), resume)
        }
        Terminator::InlineAsm {
            template, target, ..
        } => {
            format!("InlineAsm(template=\"{}\", target={})", template, target)
        }
        Terminator::CoroutineDrop {
            continue_target, ..
        } => {
            format!("CoroutineDrop(continue={})", continue_target)
        }
        Terminator::Break { target } | Terminator::Continue { target } => {
            let name = match term {
                Terminator::Break { .. } => "Break",
                Terminator::Continue { .. } => "Continue",
                _ => "Unknown",
            };
            format!("{}(target={})", name, target)
        }
    }
}

/// Extract the TypeId carried by an Operand.
pub fn operand_type_id(op: &Operand) -> TypeId {
    match op {
        Operand::Copy(tid, _) | Operand::Move(tid, _) | Operand::Constant(tid, _) => *tid,
    }
}

/// Extract the TypeId carried by an Rvalue.
pub fn rvalue_type_id(rv: &Rvalue) -> TypeId {
    match rv {
        Rvalue::Use(tid, _)
        | Rvalue::Borrow(tid, _, _)
        | Rvalue::BinaryOp(tid, _, _, _)
        | Rvalue::UnaryOp(tid, _, _)
        | Rvalue::Cast(tid, _, _)
        | Rvalue::Dereference(tid, _) => *tid,
        Rvalue::FieldAccess { result_ty, .. }
        | Rvalue::StructConstruct { result_ty, .. }
        | Rvalue::VirtualCall { result_ty, .. } => *result_ty,
    }
}

// ============================================================================
// Place queries — one definition of "what does this instruction read / move"
// ============================================================================

/// The place an operand names, if it names one.
pub fn operand_place(op: &Operand) -> Option<Place> {
    match op {
        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.clone()),
        Operand::Constant(_, _) => None,
    }
}

/// The place a field access reads: the object place extended with the field's
/// declaration index. The MIR records the field by NAME, so the index is only
/// known when `struct_layouts` was materialised for the object's type. When the
/// layout or the field is unknown this returns `None`; callers must withhold
/// judgement rather than widen the read to the whole object, because a whole
/// read would turn a legal sibling-field read into a false use-after-move.
fn field_access_read_place(func: &MirFunction, object: &Operand, field: &str) -> Option<Place> {
    let base = operand_place(object)?;
    let layout = func.struct_layouts.get(&operand_type_id(object).0)?;
    let index = layout.iter().position(|(name, _)| name == field)?;
    Some(base.field(index as FieldId))
}

/// Every place an `Rvalue` reads, projection-aware (a field read is
/// `object + Field(index)`, not the whole object).
pub fn rvalue_read_places(func: &MirFunction, rv: &Rvalue) -> Vec<Place> {
    let mut out = Vec::new();
    match rv {
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
            if let Some(p) = operand_place(op) {
                out.push(p);
            }
        }
        Rvalue::BinaryOp(_, _, l, r) => {
            if let Some(p) = operand_place(l) {
                out.push(p);
            }
            if let Some(p) = operand_place(r) {
                out.push(p);
            }
        }
        Rvalue::FieldAccess { object, field, .. } => {
            if let Some(p) = field_access_read_place(func, object, field) {
                out.push(p);
            }
        }
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields {
                if let Some(p) = operand_place(op) {
                    out.push(p);
                }
            }
        }
        Rvalue::Dereference(_, place) => out.push(place.clone()),
        Rvalue::VirtualCall { args, .. } => {
            for op in args {
                if let Some(p) = operand_place(op) {
                    out.push(p);
                }
            }
        }
        Rvalue::Borrow(_, _, place) => out.push(place.clone()),
    }
    out
}

/// Every place an `Rvalue` transfers out of its current location.
pub fn rvalue_move_places(rv: &Rvalue) -> Vec<Place> {
    let mut out = Vec::new();
    let mut take = |op: &Operand| {
        if let Operand::Move(_, p) = op {
            out.push(p.clone());
        }
    };
    match rv {
        Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => take(op),
        Rvalue::BinaryOp(_, _, l, r) => {
            take(l);
            take(r);
        }
        Rvalue::FieldAccess { object, .. } => take(object),
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields {
                take(op);
            }
        }
        Rvalue::Dereference(..) | Rvalue::Borrow(..) => {}
        Rvalue::VirtualCall { args, .. } => {
            for op in args {
                take(op);
            }
        }
    }
    out
}

/// Every place an instruction reads. `Drop` is not a read: destroying a place
/// neither observes nor transfers its value.
pub fn instruction_read_places(func: &MirFunction, instr: &Instruction) -> Vec<Place> {
    match instr {
        Instruction::Assign(_, rv) => rvalue_read_places(func, rv),
        _ => Vec::new(),
    }
}

/// Every place a block terminator reads.
pub fn terminator_read_places(t: &Terminator) -> Vec<Place> {
    let mut out = Vec::new();
    let mut take = |op: &Operand| {
        if let Some(p) = operand_place(op) {
            out.push(p);
        }
    };
    match t {
        Terminator::SwitchInt { discr, .. } => take(discr),
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
            take(func);
            for a in args {
                take(a);
            }
        }
        Terminator::Return { value } => {
            if let Some(v) = value {
                take(v);
            }
        }
        Terminator::Throw { value, .. } => take(value),
        Terminator::Yield { value, .. } => take(value),
        _ => {}
    }
    out
}

/// Every place a block terminator transfers out of its current location.
pub fn terminator_move_places(t: &Terminator) -> Vec<Place> {
    let mut out = Vec::new();
    let mut take = |op: &Operand| {
        if let Operand::Move(_, p) = op {
            out.push(p.clone());
        }
    };
    match t {
        Terminator::SwitchInt { discr, .. } => take(discr),
        Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
            take(func);
            for a in args {
                take(a);
            }
        }
        Terminator::Return { value } => {
            if let Some(v) = value {
                take(v);
            }
        }
        Terminator::Throw { value, .. } => take(value),
        Terminator::Yield { value, .. } => take(value),
        _ => {}
    }
    out
}
