//! # MIR - Mid-Level Intermediate Representation
//!
//! This module defines the MIR structures used for borrow checking and optimization.
//! Based on rustc's MIR design.

use std::collections::HashMap;
use crate::type_id::CompilerTypeId;

/// ID types for efficiency (like rustc)
pub type LocalId = usize;
pub type FieldId = u32;
pub type BorrowId = usize;
pub type RegionId = usize;
pub type BlockId = usize;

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
        Place::Local { local, projection: Vec::new() }
    }

    /// Add a field projection
    pub fn field(self, field: FieldId) -> Self {
        match self {
            Place::Local { local, mut projection } => {
                projection.push(Projection::Field(field));
                Place::Local { local, projection }
            }
        }
    }

    /// Add an index projection (after flattening)
    pub fn index(self, idx: LocalId) -> Self {
        match self {
            Place::Local { local, mut projection } => {
                projection.push(Projection::Index(idx));
                Place::Local { local, projection }
            }
        }
    }

    /// Add dereference
    pub fn deref(self) -> Self {
        match self {
            Place::Local { local, mut projection } => {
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
    /// `None` = no canonical fact (legacy/oracle lowering, or a borrow that
    /// intentionally has its provenance stripped for M6 OGA-07 testing).
    ///
    /// `mir.borrows` remains an execution record (INV-OWN-A5), never an
    /// authority: the fact it references is owned by SemanticArena.
    pub fact: Option<crate::semantic_arena::FactId>,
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

/// Information about a scheduled scope-exit drop event (OGA-DROP-I, E-2 /
/// OAD-D-2, INV-D-I-1).
///
/// Recorded by the Arena-to-MIR carrier (`drop_all_active_locals`) at the
/// exact point it pushes an `Instruction::Drop` at a drop-issuance site — a
/// carrier-only append: the LIFO sweep, its order and every emitted `Drop`
/// instruction are byte-unchanged. The record mirrors `MirMoveRecord` and is
/// the canonical *scheduling* evidence for OGA-DROP (guardrail G2: it is never
/// double-free / exactly-once-at-CFG-level evidence, that belongs to DBLFREE).
///
/// `mir.drop_records` is an execution record (INV-OWN-A5), never an authority:
/// the class of the dropped type is owned by `TypePropertyMap`.
#[derive(Debug, Clone)]
pub struct MirDropRecord {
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
    /// Drop a value
    Drop(Place),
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
        return_type: Option<CompilerTypeId>,           // return type for the call result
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
    /// OGA-DROP-I: all scheduled scope-exit drop events, carried 1:1 with the
    /// emitted `Instruction::Drop`s (MIR scheduling evidence for OGA-DROP only;
    /// never DBLFREE evidence — guardrail G2).
    pub drop_records: Vec<MirDropRecord>,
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
            panic!("[ICE-024] INV-M1 violated: Block {} not found in function {:?}", id, name)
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

    /// Build Control Flow Graph for this function
    pub fn build_cfg(&self) -> ControlFlowGraph {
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
                Terminator::Throw {
                    cleanup_block,
                    ..
                } => {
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

    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        if from < self.successors.len() && to < self.predecessors.len() {
            self.successors[from].push(to);
            self.predecessors[to].push(from);
        }
    }

    pub fn successors(&self, block: BlockId) -> &[BlockId] {
        self.successors
            .get(block)
            .map(|s| s.as_slice())
            .unwrap_or(&[])
    }

    pub fn predecessors(&self, block: BlockId) -> &[BlockId] {
        self.predecessors
            .get(block)
            .map(|p| p.as_slice())
            .unwrap_or(&[])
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
        let mut states: Vec<Analysis::State> = vec![self.analysis.init(); num_blocks];
        let mut worklist: Vec<BlockId> = (0..num_blocks).collect();

        // Worklist algorithm
        while let Some(block_id) = worklist.pop() {
            let old_state = states[block_id].clone();

            // Compute new state by transfer function
            let mut new_state = old_state.clone();

            for instr in &mir.blocks[block_id].instructions {
                self.analysis.transfer(&mut new_state, instr);
            }
            self.analysis.transfer_terminator(&mut new_state, &mir.blocks[block_id].terminator);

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
            Instruction::Drop(place) => {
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
            Rvalue::FieldAccess { result_ty: _, object, .. } => {
                self.transfer_operand(state, object);
            }
            Rvalue::StructConstruct { result_ty: _, fields, .. } => {
                for (_, op) in fields {
                    self.transfer_operand(state, op);
                }
            }
            Rvalue::Dereference(_, place) => {
                // Dereference reads from the place
                state.insert(place.local());
            }
            Rvalue::VirtualCall { receiver, vtable, args, .. } => {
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
}

// ============================================================================
// MIR JSON Printer
// ============================================================================

/// Convert MIR to JSON format for debugging/comparison
impl MirFunction {
    pub fn to_json(&self) -> String {
        let mut json = String::new();
        json.push_str("{\n");
        json.push_str(&format!("  \"name\": \"{}\",\n", self.name.as_deref().unwrap_or("<unnamed>")));
        json.push_str(&format!("  \"entry\": {},\n", self.entry));
        json.push_str(&format!("  \"param_count\": {},\n", self.param_count));
        json.push_str(&format!("  \"locals\": {},\n", self.locals_to_json()));
        json.push_str(&format!("  \"blocks\": {},\n", self.blocks_to_json()));
        json.push_str(&format!("  \"is_entry\": {}\n", self.is_entry));
        json.push_str("}\n");
        json
    }

    fn locals_to_json(&self) -> String {
        let entries: Vec<String> = self.locals.iter()
            .enumerate()
            .map(|(i, local)| format!("    \"{}\": {{\"ty\": {}}}", i, local.ty.0))
            .collect();
        format!("[\n{}\n  ]", entries.join(",\n"))
    }

    fn blocks_to_json(&self) -> String {
        let entries: Vec<String> = self.blocks.iter()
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
        json.push_str(&format!("      \"instructions\": {},\n", self.instructions_to_json()));
        json.push_str(&format!("      \"terminator\": {}\n", self.terminator_to_json()));
        json.push_str("    }");
        json
    }

    fn instructions_to_json(&self) -> String {
        let entries: Vec<String> = self.instructions.iter()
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
            format!("Assign({}, {})", place_to_json(place), rvalue_to_json(rvalue))
        }
        Instruction::Drop(place) => format!("Drop({})", place_to_json(place)),
    }
}

fn place_to_json(place: &Place) -> String {
    match place {
        Place::Local { local, projection, .. } => {
            if projection.is_empty() {
                format!("{}", local)
            } else {
                format!("{}[{}]", local, projections_to_json(projection))
            }
        }
    }
}

fn projections_to_json(proj: &[Projection]) -> String {
    proj.iter().map(|p| match p {
        Projection::Field(f) => format!(".f{}", f),
        Projection::Index(i) => format!(".i[{}]", i),
        Projection::ConstantIndex { offset, .. } => format!(".ci({})", offset),
        Projection::Subslice { from, to, .. } => format!(".slice({},{})", from, to),
        Projection::Downcast(d) => format!(".variant({})", d),
        Projection::Deref => ".deref".to_string(),
    }).collect()
}

fn rvalue_to_json(rv: &Rvalue) -> String {
    match rv {
        Rvalue::Use(_, op) => format!("use({})", operand_to_json(op)),
        Rvalue::Borrow(_, kind, place) => format!("borrow({:?}, {})", kind, place_to_json(place)),
        Rvalue::BinaryOp(_, op, lhs, rhs) => {
            format!("binop({:?}, {}, {})", op, operand_to_json(lhs), operand_to_json(rhs))
        }
        Rvalue::UnaryOp(_, op, op2) => format!("unaryop({:?}, {})", op, operand_to_json(op2)),
        Rvalue::Cast(_, op, ty) => format!("cast({}, {})", operand_to_json(op), ty.0),
        Rvalue::FieldAccess { result_ty: _, object, field, .. } => {
            format!("field_access({}, \"{}\")", operand_to_json(object), field)
        }
        Rvalue::StructConstruct { result_ty: _, struct_type, fields } => {
            let f: Vec<String> = fields.iter()
                .map(|(n, o)| format!("\"{}\": {}", n, operand_to_json(o)))
                .collect();
            format!("struct_construct(\"{}\", {{{}}}", struct_type, f.join(", "))
        }
        Rvalue::Dereference(_, place) => format!("deref({})", place_to_json(place)),
        Rvalue::VirtualCall { method_name, method_index, .. } => {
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
        Terminator::SwitchInt { discr, targets, otherwise } => {
            let t: Vec<String> = targets.iter().map(|(v, t)| format!("({},{})", v, t)).collect();
            format!("SwitchInt(discr={}, targets=[{}], otherwise={})", 
                operand_to_json(discr), t.join(", "), otherwise)
        }
        Terminator::Call { func, args, target, .. } => {
            let a: Vec<String> = args.iter().map(|arg| operand_to_json(arg)).collect();
            format!("Call(func={}, args=[{}], target={})", operand_to_json(func), a.join(", "), target)
        }
        Terminator::Return { value } => {
            match value {
                Some(v) => format!("Return(Some({}))", operand_to_json(v)),
                None => "Return(None)".to_string(),
            }
        }
        Terminator::Unreachable => "Unreachable".to_string(),
        Terminator::DropAndContinue(place, target) => {
            format!("DropAndContinue({}, {})", place_to_json(place), target)
        }
        Terminator::Throw { value, catch_block, .. } => {
            format!("Throw(value={}, catch={})", operand_to_json(value), catch_block)
        }
        Terminator::TailCall { func, args } => {
            let a: Vec<String> = args.iter().map(|arg| operand_to_json(arg)).collect();
            format!("TailCall(func={}, args=[{}])", operand_to_json(func), a.join(", "))
        }
        Terminator::Yield { value, resume, .. } => {
            format!("Yield(value={}, resume={})", operand_to_json(value), resume)
        }
        Terminator::InlineAsm { template, target, .. } => {
            format!("InlineAsm(template=\"{}\", target={})", template, target)
        }
        Terminator::CoroutineDrop { continue_target, .. } => {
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
