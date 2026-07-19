//! Qamar IR Generator - Text-based LLVM IR generation
//!
//! This module generates LLVM IR as text instead of using the C API.
//! This avoids all FFI compatibility issues with LLVM 18.1.0.

use std::collections::HashMap;

/// Represents an LLVM type in text form
#[derive(Debug, Clone, PartialEq)]
pub enum IrType {
    /// 1-bit integer
    I1,
    /// 8-bit integer  
    I8,
    /// 16-bit integer
    I16,
    /// 32-bit integer
    I32,
    /// 64-bit integer
    I64,
    /// 32-bit float
    Float,
    /// 64-bit float (double)
    Double,
    /// Void type
    Void,
    /// Label type
    Label,
    /// Pointer type
    Pointer(Box<IrType>),
    /// Array type
    Array(Box<IrType>, usize),
    /// Vector type
    Vector(Box<IrType>, usize),
    /// Function type
    Function(Box<IrType>, Vec<IrType>, bool),
    /// Named struct type with field types
    Struct(String, Vec<IrType>),
    /// Opaque struct
    OpaqueStruct(String),
    /// Region-managed pointer (for memory safety)
    RegionPtr(Box<IrType>),
}

impl IrType {
    /// Convert Arabic name to safe LLVM IR identifier for types
    fn mangle_type_name(name: &str) -> String {
        // If name is already ASCII alphanumeric, return it as-is
        if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return name.to_string();
        }

        // Convert Arabic name to a simple numbered identifier
        // Use a hash of the name to create a consistent short identifier
        let mut hash: u64 = 0;
        for c in name.chars() {
            hash = hash.wrapping_mul(31).wrapping_add(c as u64);
        }
        format!("struct_{:x}", hash)
    }

    /// Convert to LLVM IR text representation
    pub fn to_ir(&self) -> String {
        match self {
            IrType::I1 => "i1".to_string(),
            IrType::I8 => "i8".to_string(),
            IrType::I16 => "i16".to_string(),
            IrType::I32 => "i32".to_string(),
            IrType::I64 => "i64".to_string(),
            IrType::Float => "float".to_string(),
            IrType::Double => "double".to_string(),
            IrType::Void => "void".to_string(),
            IrType::Label => "label".to_string(),
            IrType::Pointer(_ty) => "ptr".to_string(),
            IrType::Array(ty, size) => format!("[{} x {}]", size, ty.to_ir()),
            IrType::Vector(ty, size) => format!("<{} x {}>", size, ty.to_ir()),
            IrType::Function(ret, params, vararg) => {
                let params_str: Vec<String> = params.iter().map(|p| p.to_ir()).collect();
                let vararg_str = if *vararg { ", ..." } else { "" };
                format!("{} ({}{})", ret.to_ir(), params_str.join(", "), vararg_str)
            }
            IrType::Struct(name, _) => format!("%{}", IrType::mangle_type_name(name)),
            IrType::OpaqueStruct(name) => format!("%{}", IrType::mangle_type_name(name)),
            // RegionPtr is treated as a regular pointer for IR purposes
            IrType::RegionPtr(ty) => format!("ptr to {}", ty.to_ir()),
        }
    }

    /// Get pointer type
    pub fn pointer_to(&self) -> IrType {
        IrType::Pointer(Box::new(self.clone()))
    }
}

/// Represents an LLVM value in text form
#[derive(Debug, Clone)]
pub enum IrValue {
    /// Integer constant
    Int(i64, IrType),
    /// Float constant
    Float(f64, IrType),
    /// String constant
    String(String),
    /// Null pointer
    Null(IrType),
    /// Undefined value
    Undef(IrType),
    /// All ones value
    AllOnes(IrType),
    /// Local variable reference with type
    LocalVar(String, IrType),
    /// Global variable reference with type
    GlobalVar(String, IrType),
    /// Function reference
    Function(String),
    /// Binary operation
    Binary(BinOp, Box<IrValue>, Box<IrValue>),
    /// Comparison operation
    Compare(CmpOp, IrType, Box<IrValue>, Box<IrValue>),
    /// Cast operation
    Cast(CastOp, Box<IrValue>, IrType),
    /// PHI node
    Phi(IrType, Vec<(String, String)>),
    /// Select
    Select(Box<IrValue>, Box<IrValue>, Box<IrValue>),
    /// Extract element
    ExtractElement(Box<IrValue>, Box<IrValue>),
    /// Insert element
    InsertElement(Box<IrValue>, Box<IrValue>, Box<IrValue>),
    /// Shuffle vector
    ShuffleVector(Box<IrValue>, Box<IrValue>, Box<IrValue>),
    /// Load
    Load(Box<IrValue>, IrType),
    /// Store
    Store(Box<IrValue>, Box<IrValue>),
    /// Call
    Call(IrType, String, Vec<(IrType, IrValue)>),
    /// Invoke
    Invoke(IrType, String, Vec<(IrType, IrValue)>, String, String),
    /// Basic block reference
    Block(String),
}

#[derive(Debug, Clone)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    SDiv,
    UDiv,
    SRem,
    URem,
    And,
    Or,
    Xor,
    Shl,
    LShr,
    AShr,
    FMul,
    FDiv,
    FRem,
    FAdd,
    FSub,
}

#[derive(Debug, Clone)]
pub enum CmpOp {
    Eq,
    Ne,
    Ugt,
    Uge,
    Ult,
    Ule,
    Sgt,
    Sge,
    Slt,
    Sle,
    Oeq,
    One,
    Ogt,
    Oge,
    Olt,
    Ole,
    Ord,
    Unord,
}

#[derive(Debug, Clone)]
pub enum CastOp {
    Trunc,
    ZExt,
    SExt,
    FPTrunc,
    FPExt,
    FPToUI,
    FPToSI,
    UIToFP,
    SIToFP,
    BitCast,
    IntToPtr,
    PtrToInt,
}

#[derive(Debug, Clone)]
pub enum AtomicRmwOp {
    Xchg,
    Add,
    Sub,
    And,
    Nand,
    Or,
    Xor,
    Max,
    Min,
    UMax,
    UMin,
    FAdd,
    FSub,
}

#[derive(Debug, Clone)]
pub enum AtomicOrdering {
    NotAtomic,
    Unordered,
    Monotonic,
    Acquire,
    Release,
    AcqRel,
    SequentiallyConsistent,
}

impl IrValue {
    /// Convert to LLVM IR text representation
    pub fn to_ir(&self) -> String {
        match self {
            IrValue::Int(val, ty) => format!("{} {}", ty.to_ir(), val),
            IrValue::Float(val, _) => format!("{}", val),
            IrValue::String(s) => format!("c\"{}\"", s.escape_bytes()),
            IrValue::Null(_) => "null".to_string(),
            IrValue::Undef(_) => "undef".to_string(),
            IrValue::AllOnes(ty) => format!("{} -1", ty.to_ir()),
            IrValue::LocalVar(name, _) => format!("%{}", name),
            IrValue::GlobalVar(name, _) => format!("@{}", name),
            IrValue::Function(name) => format!("@{}", IrFunction::mangle_name(name)),
            IrValue::Binary(op, lhs, rhs) => {
                let op_str = match op {
                    BinOp::Add => "add",
                    BinOp::Sub => "sub",
                    BinOp::Mul => "mul",
                    BinOp::SDiv => "sdiv",
                    BinOp::UDiv => "udiv",
                    BinOp::SRem => "srem",
                    BinOp::URem => "urem",
                    BinOp::And => "and",
                    BinOp::Or => "or",
                    BinOp::Xor => "xor",
                    BinOp::Shl => "shl",
                    BinOp::LShr => "lshr",
                    BinOp::AShr => "ashr",
                    BinOp::FMul => "fmul",
                    BinOp::FDiv => "fdiv",
                    BinOp::FRem => "frem",
                    BinOp::FAdd => "fadd",
                    BinOp::FSub => "fsub",
                };
                // Get type from lhs
                let ty_str = lhs.get_type().to_ir();
                // Add nsw/nuw flags to prevent undefined behavior on overflow
                let flags = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul => " nsw",
                    BinOp::Shl => " nuw",
                    _ => "",
                };
                format!(
                    "{} {}{}, {}, {}",
                    op_str,
                    ty_str,
                    flags,
                    lhs.to_ir(),
                    rhs.to_ir()
                )
            }
            IrValue::Compare(op, ty, lhs, rhs) => {
                let op_str = match op {
                    CmpOp::Eq => "eq",
                    CmpOp::Ne => "ne",
                    CmpOp::Ugt => "ugt",
                    CmpOp::Uge => "uge",
                    CmpOp::Ult => "ult",
                    CmpOp::Ule => "ule",
                    CmpOp::Sgt => "sgt",
                    CmpOp::Sge => "sge",
                    CmpOp::Slt => "slt",
                    CmpOp::Sle => "sle",
                    CmpOp::Oeq => "oeq",
                    CmpOp::One => "one",
                    CmpOp::Ogt => "ogt",
                    CmpOp::Oge => "oge",
                    CmpOp::Olt => "olt",
                    CmpOp::Ole => "ole",
                    CmpOp::Ord => "ord",
                    CmpOp::Unord => "unord",
                };
                format!("{} {} {}, {}", op_str, ty.to_ir(), lhs.to_ir(), rhs.to_ir())
            }
            IrValue::Cast(op, val, ty) => {
                let op_str = match op {
                    CastOp::Trunc => "trunc",
                    CastOp::ZExt => "zext",
                    CastOp::SExt => "sext",
                    CastOp::FPTrunc => "fptrunc",
                    CastOp::FPExt => "fpext",
                    CastOp::FPToUI => "fptoui",
                    CastOp::FPToSI => "fptosi",
                    CastOp::UIToFP => "uitofp",
                    CastOp::SIToFP => "sitofp",
                    CastOp::BitCast => "bitcast",
                    CastOp::IntToPtr => "inttoptr",
                    CastOp::PtrToInt => "ptrtoint",
                };
                // Get the source type and value
                let (src_ty, val_ir) = match val.get_type() {
                    IrType::I64 => ("i64".to_string(), val.to_ir()),
                    IrType::I32 => ("i32".to_string(), val.to_ir()),
                    IrType::I16 => ("i16".to_string(), val.to_ir()),
                    IrType::I8 => ("i8".to_string(), val.to_ir()),
                    IrType::I1 => ("i1".to_string(), val.to_ir()),
                    IrType::Float => ("float".to_string(), val.to_ir()),
                    IrType::Double => ("double".to_string(), val.to_ir()),
                    IrType::Pointer(_) => ("ptr".to_string(), val.to_ir()),
                    _ => (val.get_type().to_ir(), val.to_ir()),
                };
                // For Int values, val.to_ir() already includes the type (e.g., "i64 0")
                // So we need to extract just the value part
                let val_str =
                    if val_ir.contains(' ') && !val_ir.contains('%') && !val_ir.contains('@') {
                        // This is an immediate value like "i64 0", extract just the number
                        val_ir
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or(&val_ir)
                            .to_string()
                    } else {
                        val_ir
                    };
                format!("{} {} {} to {}", op_str, src_ty, val_str, ty.to_ir())
            }
            IrValue::Phi(ty, choices) => {
                let choices_str: Vec<String> = choices
                    .iter()
                    .map(|(val, block)| format!("[ {}, %{} ]", val, block))
                    .collect();
                format!("phi {} {}", ty.to_ir(), choices_str.join(", "))
            }
            IrValue::Select(cond, true_val, false_val) => format!(
                "select {}, {}, {}",
                cond.to_ir(),
                true_val.to_ir(),
                false_val.to_ir()
            ),
            IrValue::ExtractElement(vec, idx) => {
                format!("extractelement {}, {}", vec.to_ir(), idx.to_ir())
            }
            IrValue::InsertElement(vec, elt, idx) => format!(
                "insertelement {}, {}, {}",
                vec.to_ir(),
                elt.to_ir(),
                idx.to_ir()
            ),
            IrValue::ShuffleVector(vec1, vec2, mask) => format!(
                "shufflevector {}, {}, {}",
                vec1.to_ir(),
                vec2.to_ir(),
                mask.to_ir()
            ),
            IrValue::Load(ptr, ty) => format!("load {}, ptr {}", ty.to_ir(), ptr.to_ir()),
            IrValue::Store(ref val, ref ptr) => {
                // For float values, we need to add the type manually since Float.to_ir() only returns the value
                match val.as_ref() {
                    IrValue::Float(_, _) => {
                        let val_type = val.get_type().to_ir();
                        format!("store {} {}, ptr {}", val_type, val.to_ir(), ptr.to_ir())
                    }
                    _ => format!("store {}, ptr {}", val.to_ir(), ptr.to_ir()),
                }
            }
            IrValue::Call(ret_ty, name, args) => {
                let args_str: Vec<String> = args
                    .iter()
                    .map(|(ty, val)| format!("{} {}", ty.to_ir(), val.to_ir()))
                    .collect();
                format!(
                    "call {} @{}({})",
                    ret_ty.to_ir(),
                    IrFunction::mangle_name(name),
                    args_str.join(", ")
                )
            }
            IrValue::Invoke(ret_ty, name, args, normal, unwind) => {
                let args_str: Vec<String> = args
                    .iter()
                    .map(|(ty, val)| format!("{} {}", ty.to_ir(), val.to_ir()))
                    .collect();
                format!(
                    "invoke {} @{}({}) to {} unwind {}",
                    ret_ty.to_ir(),
                    IrFunction::mangle_name(name),
                    args_str.join(", "),
                    normal,
                    unwind
                )
            }
            IrValue::Block(name) => format!("%{}", name),
        }
    }

    /// Get the type of this value
    pub fn get_type(&self) -> IrType {
        match self {
            IrValue::Int(_, ty) => ty.clone(),
            IrValue::Float(_, ty) => ty.clone(),
            IrValue::String(_) => IrType::Pointer(Box::new(IrType::I8)),
            IrValue::Null(ty) => ty.clone(),
            IrValue::Undef(ty) => ty.clone(),
            IrValue::AllOnes(ty) => ty.clone(),
            IrValue::LocalVar(_, ty) => ty.clone(),
            IrValue::GlobalVar(_, ty) => IrType::Pointer(Box::new(ty.clone())),
            IrValue::Function(_) => IrType::Void,
            IrValue::Binary(op, lhs, _rhs) => {
                // Infer type from operands or operator
                if matches!(
                    op,
                    BinOp::FMul | BinOp::FDiv | BinOp::FRem | BinOp::FAdd | BinOp::FSub
                ) {
                    IrType::Float
                } else {
                    lhs.get_type()
                }
            }
            IrValue::Compare(_, ty, _, _) => ty.clone(),
            IrValue::Cast(_, _, ty) => ty.clone(),
            IrValue::Phi(ty, _) => ty.clone(),
            IrValue::Select(_, true_val, _) => true_val.get_type(),
            IrValue::ExtractElement(_, _) => IrType::I32, // Simplified
            IrValue::InsertElement(_, elt, _) => elt.get_type(),
            IrValue::ShuffleVector(_, _, _) => IrType::Vector(Box::new(IrType::I32), 0),
            IrValue::Load(_, ty) => ty.clone(),
            IrValue::Store(_, _) => IrType::Void,
            IrValue::Call(ret_ty, _, _) => ret_ty.clone(),
            IrValue::Invoke(ret_ty, _, _, _, _) => ret_ty.clone(),
            IrValue::Block(_) => IrType::Label,
        }
    }
}

/// Represents an LLVM instruction
#[derive(Debug, Clone)]
pub enum IrInstruction {
    /// Alloca - allocate stack memory
    Alloca {
        name: String,
        ty: IrType,
        align: Option<u32>,
    },
    /// Load from memory
    Load {
        dest: String,
        ptr: IrValue,
        ty: IrType,
        align: Option<u32>,
    },
    /// Store to memory
    Store {
        val: IrValue,
        ptr: IrValue,
        align: Option<u32>,
    },
    /// Binary operation
    Binary {
        dest: String,
        op: BinOp,
        lhs: IrValue,
        rhs: IrValue,
    },
    /// Comparison
    Cmp {
        dest: String,
        op: CmpOp,
        ty: IrType,
        lhs: IrValue,
        rhs: IrValue,
    },
    /// Cast
    Cast {
        dest: String,
        op: CastOp,
        val: IrValue,
        to_ty: IrType,
    },
    /// AtomicRmw
    AtomicRmw {
        dest: String,
        op: AtomicRmwOp,
        ptr: IrValue,
        val: IrValue,
        ordering: AtomicOrdering,
    },
    /// Cmpxchg
    Cmpxchg {
        dest: String,
        ptr: IrValue,
        cmp: IrValue,
        new: IrValue,
        success_ord: AtomicOrdering,
        fail_ord: AtomicOrdering,
    },
    /// Fence
    Fence { ordering: AtomicOrdering },
    /// Call
    Call {
        dest: Option<String>,
        func: String,
        args: Vec<(IrType, IrValue)>,
        ret_type: IrType,
    },
    /// Return
    Ret(Option<IrValue>),
    /// Branch
    Br(String),
    /// Conditional branch
    CondBr {
        cond: IrValue,
        true_block: String,
        false_block: String,
    },
    /// Switch
    Switch {
        cond: IrValue,
        default_dest: String,
        cases: Vec<(i64, String)>,
    },
    /// PHI
    Phi {
        dest: String,
        ty: IrType,
        choices: Vec<(String, String)>,
    },
    /// Select
    Select {
        dest: String,
        cond: IrValue,
        true_val: IrValue,
        false_val: IrValue,
    },
    /// Get element pointer
    GetElementPtr {
        dest: String,
        ty: IrType,
        ptr: IrValue,
        indices: Vec<IrValue>,
    },
    /// Extract value
    ExtractValue {
        dest: String,
        aggregate: IrValue,
        indices: Vec<u32>,
    },
    /// Insert value
    InsertValue {
        dest: String,
        aggregate: IrValue,
        value: IrValue,
        indices: Vec<u32>,
    },
    /// Unreachable
    Unreachable,
    /// Landing pad
    LandingPad {
        dest: String,
        ty: IrType,
        cleanup: bool,
    },
}

/// Represents a basic block
#[derive(Debug, Clone)]
pub struct IrBasicBlock {
    pub name: String,
    pub instructions: Vec<IrInstruction>,
    pub terminator: Option<IrInstruction>,
}

impl IrBasicBlock {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            instructions: Vec::new(),
            terminator: None,
        }
    }

    pub fn add_instruction(&mut self, inst: IrInstruction) {
        self.instructions.push(inst);
    }

    pub fn set_terminator(&mut self, term: IrInstruction) {
        self.terminator = Some(term);
    }
}

/// Represents a function
#[derive(Debug, Clone)]
pub struct IrFunction {
    pub name: String,
    pub ret_type: IrType,
    pub params: Vec<(IrType, String)>,
    pub basic_blocks: HashMap<String, IrBasicBlock>,
    pub block_names: Vec<String>,
    pub current_block: String,
}

impl IrFunction {
    /// Convert Arabic name to safe LLVM IR identifier
    pub fn mangle_name(name: &str) -> String {
        // If name is already ASCII alphanumeric, return it as-is
        if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return name.to_string();
        }

        // Convert Arabic name to a safe identifier
        // Format: _ZN<len>arabic<hex>c where hex encodes the Arabic chars
        let mut result = "_ZN".to_string();

        // Encode the name length as hex
        let name_len = format!("{:x}", name.len());
        result.push_str(&name_len);

        // Add the name in hex format
        for c in name.chars() {
            let hex = format!("{:x}", c as u32);
            result.push_str(&hex);
        }

        result.push('E');
        result
    }

    pub fn new(name: &str, ret_type: IrType) -> Self {
        let mut blocks = HashMap::new();
        let entry = IrBasicBlock::new("entry");
        blocks.insert("entry".to_string(), entry);

        Self {
            name: name.to_string(),
            ret_type,
            params: Vec::new(),
            basic_blocks: blocks,
            block_names: vec!["entry".to_string()],
            current_block: "entry".to_string(),
        }
    }

    pub fn add_param(&mut self, ty: IrType, name: &str) {
        self.params.push((ty, name.to_string()));
    }

    pub fn create_block(&mut self, name: &str) {
        let block = IrBasicBlock::new(name);
        self.basic_blocks.insert(name.to_string(), block);
        self.block_names.push(name.to_string());
    }

    pub fn set_block(&mut self, name: &str) {
        self.current_block = name.to_string();
    }

    pub fn add_instruction(&mut self, inst: IrInstruction) {
        if let Some(block) = self.basic_blocks.get_mut(&self.current_block) {
            block.add_instruction(inst);
        }
    }

    pub fn set_terminator(&mut self, term: IrInstruction) {
        if let Some(block) = self.basic_blocks.get_mut(&self.current_block) {
            block.set_terminator(term);
        }
    }

    pub fn get_terminator(&self) -> Option<IrInstruction> {
        self.basic_blocks
            .get(&self.current_block)
            .and_then(|b| b.terminator.clone())
    }
}

/// IR Generator - produces LLVM IR as text
pub struct IrGenerator {
    pub module_name: String,
    pub types: HashMap<String, IrType>,
    pub globals: HashMap<String, (IrType, Option<IrValue>)>,
    pub functions: HashMap<String, IrFunction>,
    pub declarations: Vec<String>,
    next_temp: usize,
    next_label: usize,
}

impl IrGenerator {
    pub fn new(module_name: &str) -> Self {
        Self {
            module_name: module_name.to_string(),
            types: HashMap::new(),
            globals: HashMap::new(),
            functions: HashMap::new(),
            declarations: Vec::new(),
            next_temp: 0,
            next_label: 0,
        }
    }

    /// Create a new temporary variable name
    pub fn temp(&mut self) -> String {
        let name = format!("tmp{}", self.next_temp);
        self.next_temp += 1;
        name
    }

    /// Create a new basic block label
    pub fn label(&mut self) -> String {
        let name = format!("L{}", self.next_label);
        self.next_label += 1;
        name
    }

    /// Add a type definition
    pub fn add_type(&mut self, name: &str, ty: IrType) {
        self.types.insert(name.to_string(), ty);
    }

    /// Add a global variable
    pub fn add_global(&mut self, name: &str, ty: IrType, init: Option<IrValue>) {
        self.globals.insert(name.to_string(), (ty, init));
    }

    /// Add a function
    pub fn add_function(&mut self, func: IrFunction) {
        self.functions.insert(func.name.clone(), func);
    }

    /// Generate the complete LLVM IR
    pub fn generate(&self) -> String {
        let mut output = String::new();

        // Module header
        output.push_str(&format!("; Module ID = '{}'\n", self.module_name));
        output.push_str("source_filename = \"");
        output.push_str(&self.module_name);
        output.push_str("\"\n\n");

        // Type declarations
        output.push_str("; Type declarations\n");

        // Output struct type definitions
        for (name, ty) in &self.types {
            match ty {
                IrType::Struct(_, fields) => {
                    let mangled_name = IrType::mangle_type_name(name);
                    let fields_str: Vec<String> = fields.iter().map(|f| f.to_ir()).collect();
                    output.push_str(&format!(
                        "%{} = type {{ {} }}\n",
                        mangled_name,
                        fields_str.join(", ")
                    ));
                }
                IrType::OpaqueStruct(_) => {
                    // Skip opaque structs - we'll use them as forward declarations
                }
                _ => {}
            }
        }

        if !self.types.is_empty() {
            output.push('\n');
        }

        // Global variables
        output.push_str("; Global variables\n");
        for (name, (ty, init)) in &self.globals {
            let linkage = if name.starts_with('.') {
                "private"
            } else {
                "global"
            };
            let init_str = match init {
                Some(v) => v.to_ir(),
                None => "zeroinitializer".to_string(),
            };
            output.push_str(&format!(
                "@{} = {} {} {}\n",
                name,
                linkage,
                ty.to_ir(),
                init_str
            ));
        }

        if !self.globals.is_empty() {
            output.push('\n');
        }

        // Function declarations
        output.push_str("; Function declarations\n");
        for decl in &self.declarations {
            output.push_str(decl);
            output.push('\n');
        }

        if !self.declarations.is_empty() {
            output.push('\n');
        }

        // Function definitions
        output.push_str("; Function definitions\n");
        for func in self.functions.values() {
            output.push_str(&self.generate_function(func));
            output.push('\n');
        }

        output
    }

    /// Generate a single function
    fn generate_function(&self, func: &IrFunction) -> String {
        let mut output = String::new();

        // Function header
        let params: Vec<String> = func
            .params
            .iter()
            .map(|(ty, name)| format!("{} %{}", ty.to_ir(), name))
            .collect();

        output.push_str(&format!(
            "define {} @{}({}) {{\n",
            func.ret_type.to_ir(),
            IrFunction::mangle_name(&func.name),
            params.join(", ")
        ));

        // Generate basic blocks in order of creation
        for name in &func.block_names {
            if let Some(block) = func.basic_blocks.get(name) {
                output.push_str(&format!("{}:\n", name));

                // Instructions
                for inst in &block.instructions {
                    output.push_str(&format!(
                        "  {}\n",
                        self.generate_instruction(inst, &func.name)
                    ));
                }

                // Terminator
                if let Some(term) = &block.terminator {
                    output.push_str(&format!(
                        "  {}\n",
                        self.generate_instruction(term, &func.name)
                    ));
                }
            }
        }

        output.push_str("}\n");

        output
    }

    /// Generate a single instruction
    fn generate_instruction(&self, inst: &IrInstruction, _func_name: &str) -> String {
        match inst {
            IrInstruction::Alloca { name, ty, align } => {
                let align_str = match align {
                    Some(a) => format!(", align {}", a),
                    None => String::new(),
                };
                format!("%{} = alloca {} {}", name, ty.to_ir(), align_str)
            }
            IrInstruction::Load {
                dest,
                ptr,
                ty,
                align,
            } => {
                let align_str = match align {
                    Some(a) => format!(", align {}", a),
                    None => String::new(),
                };
                format!(
                    "%{} = load {}, ptr {} {}",
                    dest,
                    ty.to_ir(),
                    ptr.to_ir(),
                    align_str
                )
            }
            IrInstruction::Store { val, ptr, align } => {
                let align_str = match align {
                    Some(a) => format!(", align {}", a),
                    None => String::new(),
                };
                // Int values include type in to_ir(); Float needs special handling
                let val_ir = match val {
                    IrValue::Int(_, _) => val.to_ir(), // Int already has type
                    IrValue::Float(_, _) => {
                        // Float: add type + ensure .0 suffix
                        let val_type = val.get_type().to_ir();
                        let val_val = match val {
                            IrValue::Float(fval, _) => {
                                if fval.fract() == 0.0 && !fval.is_infinite() && !fval.is_nan() {
                                    format!("{}.0", *fval as i64)
                                } else {
                                    fval.to_string()
                                }
                            }
                            _ => val.to_ir(),
                        };
                        format!("{} {}", val_type, val_val)
                    }
                    _ => {
                        let val_type = val.get_type().to_ir();
                        format!("{} {}", val_type, val.to_ir())
                    }
                };
                format!("store {}, ptr {}{}", val_ir, ptr.to_ir(), align_str)
            }
            IrInstruction::AtomicRmw {
                dest,
                op,
                ptr,
                val,
                ordering,
            } => {
                let op_str = match op {
                    AtomicRmwOp::Xchg => "xchg",
                    AtomicRmwOp::Add => "add",
                    AtomicRmwOp::Sub => "sub",
                    AtomicRmwOp::And => "and",
                    AtomicRmwOp::Nand => "nand",
                    AtomicRmwOp::Or => "or",
                    AtomicRmwOp::Xor => "xor",
                    AtomicRmwOp::Max => "max",
                    AtomicRmwOp::Min => "min",
                    AtomicRmwOp::UMax => "umax",
                    AtomicRmwOp::UMin => "umin",
                    AtomicRmwOp::FAdd => "fadd",
                    AtomicRmwOp::FSub => "fsub",
                };
                format!(
                    "%{} = atomicrmw {} ptr {}, {} {} {}",
                    dest,
                    op_str,
                    ptr.to_ir(),
                    val.get_type().to_ir(),
                    val.to_ir(),
                    self.ordering_to_str(ordering)
                )
            }
            IrInstruction::Cmpxchg {
                dest,
                ptr,
                cmp,
                new,
                success_ord,
                fail_ord,
            } => {
                format!(
                    "%{} = cmpxchg ptr {}, {} {}, {} {} {} {}",
                    dest,
                    ptr.to_ir(),
                    cmp.get_type().to_ir(),
                    cmp.to_ir(),
                    new.get_type().to_ir(),
                    new.to_ir(),
                    self.ordering_to_str(success_ord),
                    self.ordering_to_str(fail_ord)
                )
            }
            IrInstruction::Fence { ordering } => {
                format!("fence {}", self.ordering_to_str(ordering))
            }
            IrInstruction::Binary { dest, op, lhs, rhs } => {
                let op_str = match op {
                    BinOp::Add => "add",
                    BinOp::Sub => "sub",
                    BinOp::Mul => "mul",
                    BinOp::SDiv => "sdiv",
                    BinOp::UDiv => "udiv",
                    BinOp::SRem => "srem",
                    BinOp::URem => "urem",
                    BinOp::And => "and",
                    BinOp::Or => "or",
                    BinOp::Xor => "xor",
                    BinOp::Shl => "shl",
                    BinOp::LShr => "lshr",
                    BinOp::AShr => "ashr",
                    BinOp::FMul => "fmul",
                    BinOp::FDiv => "fdiv",
                    BinOp::FRem => "frem",
                    BinOp::FAdd => "fadd",
                    BinOp::FSub => "fsub",
                };
                // Get type from lhs and format operands correctly
                // For Int and Float values, use raw value; for others, use to_ir()
                let ty_str = lhs.get_type().to_ir();
                let lhs_str = match lhs {
                    IrValue::Int(val, _) => val.to_string(),
                    IrValue::Float(val, _) => {
                        // Ensure float has .0 for LLVM IR
                        if val.fract() == 0.0 && !val.is_infinite() && !val.is_nan() {
                            format!("{}.0", *val as i64)
                        } else {
                            val.to_string()
                        }
                    }
                    _ => lhs.to_ir(),
                };
                let rhs_str = match rhs {
                    IrValue::Int(val, _) => val.to_string(),
                    IrValue::Float(val, _) => {
                        // Ensure float has .0 for LLVM IR
                        if val.fract() == 0.0 && !val.is_infinite() && !val.is_nan() {
                            format!("{}.0", *val as i64)
                        } else {
                            val.to_string()
                        }
                    }
                    _ => rhs.to_ir(),
                };
                format!("%{} = {} {} {}, {}", dest, op_str, ty_str, lhs_str, rhs_str)
            }
            IrInstruction::Cmp {
                dest,
                op,
                ty: _,
                lhs,
                rhs,
            } => {
                let op_str = match op {
                    CmpOp::Eq => "eq",
                    CmpOp::Ne => "ne",
                    CmpOp::Ugt => "ugt",
                    CmpOp::Uge => "uge",
                    CmpOp::Ult => "ult",
                    CmpOp::Ule => "ule",
                    CmpOp::Sgt => "sgt",
                    CmpOp::Sge => "sge",
                    CmpOp::Slt => "slt",
                    CmpOp::Sle => "sle",
                    CmpOp::Oeq => "oeq",
                    CmpOp::One => "one",
                    CmpOp::Ogt => "ogt",
                    CmpOp::Oge => "oge",
                    CmpOp::Olt => "olt",
                    CmpOp::Ole => "ole",
                    CmpOp::Ord => "ord",
                    CmpOp::Unord => "unord",
                };
                // Get type from lhs and format operands correctly
                let ty_str = lhs.get_type().to_ir();
                let lhs_str = match lhs {
                    IrValue::Int(val, _) => val.to_string(),
                    _ => lhs.to_ir(),
                };
                let rhs_str = match rhs {
                    IrValue::Int(val, _) => val.to_string(),
                    _ => rhs.to_ir(),
                };
                format!(
                    "%{} = icmp {} {} {}, {}",
                    dest, op_str, ty_str, lhs_str, rhs_str
                )
            }
            IrInstruction::Cast {
                dest,
                op,
                val,
                to_ty,
            } => {
                let op_str = match op {
                    CastOp::Trunc => "trunc",
                    CastOp::ZExt => "zext",
                    CastOp::SExt => "sext",
                    CastOp::FPTrunc => "fptrunc",
                    CastOp::FPExt => "fpext",
                    CastOp::FPToUI => "fptoui",
                    CastOp::FPToSI => "fptosi",
                    CastOp::UIToFP => "uitofp",
                    CastOp::SIToFP => "sitofp",
                    CastOp::BitCast => "bitcast",
                    CastOp::IntToPtr => "inttoptr",
                    CastOp::PtrToInt => "ptrtoint",
                };
                // Get source type for the cast
                let src_ty = val.get_type().to_ir();
                // For Int values, val.to_ir() already includes the type (e.g., "i64 0")
                // So we need to extract just the value part
                let val_ir = val.to_ir();
                let val_str =
                    if val_ir.contains(' ') && !val_ir.contains('%') && !val_ir.contains('@') {
                        // This is an immediate value like "i64 0", extract just the number
                        val_ir
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or(&val_ir)
                            .to_string()
                    } else {
                        val_ir
                    };
                format!(
                    "%{} = {} {} {} to {}",
                    dest,
                    op_str,
                    src_ty,
                    val_str,
                    to_ty.to_ir()
                )
            }
            IrInstruction::Call {
                dest,
                func,
                args,
                ret_type,
            } => {
                let args_str: Vec<String> = args
                    .iter()
                    .map(|(ty, val)| {
                        let val_ir = val.to_ir();
                        // Check if value already includes type
                        if val_ir.contains(' ') {
                            // Already has type (like "i64 100")
                            val_ir
                        } else {
                            format!("{} {}", ty.to_ir(), val_ir)
                        }
                    })
                    .collect();

                match dest {
                    Some(d) => format!(
                        "%{} = call {} @{}({})",
                        d,
                        ret_type.to_ir(),
                        func,
                        args_str.join(", ")
                    ),
                    None => format!(
                        "call {} @{}({})",
                        ret_type.to_ir(),
                        func,
                        args_str.join(", ")
                    ),
                }
            }
            IrInstruction::Ret(val) => {
                match val {
                    Some(v) => {
                        // Int values already include type in their to_ir() output
                        let val_ir = match v {
                            IrValue::Int(_, _) => v.to_ir(),
                            _ => {
                                let val_type = v.get_type().to_ir();
                                format!("{} {}", val_type, v.to_ir())
                            }
                        };
                        format!("ret {}", val_ir)
                    }
                    None => "ret void".to_string(),
                }
            }
            IrInstruction::Br(dest) => format!("br label %{}", dest),
            IrInstruction::CondBr {
                cond,
                true_block,
                false_block,
            } => format!(
                "br i1 {}, label %{}, label %{}",
                cond.to_ir(),
                true_block,
                false_block
            ),
            IrInstruction::Switch {
                cond,
                default_dest,
                cases,
            } => {
                let cond_type = cond.get_type().to_ir();
                let mut result = format!(
                    "switch {} {}, label %{} [\n",
                    cond_type,
                    cond.to_ir(),
                    default_dest
                );
                for (val, dest) in cases {
                    result.push_str(&format!("    {} {}, label %{}\n", cond_type, val, dest));
                }
                result.push_str("  ]");
                result
            }
            IrInstruction::Phi { dest, ty, choices } => {
                let choices_str: Vec<String> = choices
                    .iter()
                    .map(|(val, block)| format!("[ {}, %{} ]", val, block))
                    .collect();
                format!("%{} = phi {} {}", dest, ty.to_ir(), choices_str.join(", "))
            }
            IrInstruction::Select {
                dest,
                cond,
                true_val,
                false_val,
            } => format!(
                "%{} = select {}, {}, {}",
                dest,
                cond.to_ir(),
                true_val.to_ir(),
                false_val.to_ir()
            ),
            IrInstruction::GetElementPtr {
                dest,
                ty,
                ptr,
                indices,
            } => {
                // For getelementptr, indices should be i32 type
                let indices_str: Vec<String> = indices
                    .iter()
                    .map(|i| match i {
                        IrValue::Int(val, _) => format!("i32 {}", val),
                        _ => format!("i32 {}", i.to_ir()),
                    })
                    .collect();
                format!(
                    "%{} = getelementptr {}, ptr {}, {}",
                    dest,
                    ty.to_ir(),
                    ptr.to_ir(),
                    indices_str.join(", ")
                )
            }
            IrInstruction::ExtractValue {
                dest,
                aggregate,
                indices,
            } => {
                let indices_str: Vec<String> = indices.iter().map(|i| i.to_string()).collect();
                format!(
                    "%{} = extractvalue {} {}, {}",
                    dest,
                    "i8".to_string(),
                    aggregate.to_ir(),
                    indices_str.join(", ")
                )
            }
            IrInstruction::InsertValue {
                dest,
                aggregate,
                value,
                indices,
            } => {
                let indices_str: Vec<String> = indices.iter().map(|i| i.to_string()).collect();
                format!(
                    "%{} = insertvalue {} {}, {} {}",
                    dest,
                    "i8".to_string(),
                    aggregate.to_ir(),
                    value.to_ir(),
                    indices_str.join(", ")
                )
            }
            IrInstruction::Unreachable => "unreachable".to_string(),
            IrInstruction::LandingPad { dest, ty, cleanup } => {
                let cleanup_str = if *cleanup { "cleanup" } else { "" };
                format!("%{} = landingpad {} {}", dest, ty.to_ir(), cleanup_str)
            }
        }
    }

    fn ordering_to_str(&self, ord: &AtomicOrdering) -> &'static str {
        match ord {
            AtomicOrdering::NotAtomic => "notatomic",
            AtomicOrdering::Unordered => "unordered",
            AtomicOrdering::Monotonic => "monotonic",
            AtomicOrdering::Acquire => "acquire",
            AtomicOrdering::Release => "release",
            AtomicOrdering::AcqRel => "acqrel",
            AtomicOrdering::SequentiallyConsistent => "seq_cst",
        }
    }
}

// Helper for string escaping
trait StringEscape {
    fn escape_bytes(&self) -> String;
}

impl StringEscape for String {
    fn escape_bytes(&self) -> String {
        let mut result = String::new();
        for byte in self.bytes() {
            match byte {
                b'\n' => result.push_str("\\0A"),
                b'\r' => result.push_str("\\0D"),
                b'\t' => result.push_str("\\09"),
                b'\\' => result.push_str("\\\\"),
                b'"' => result.push_str("\\22"),
                b'\0' => result.push_str("\\00"),
                _ if byte < 32 || byte >= 127 => {
                    result.push_str(&format!("\\{:02X}", byte));
                }
                _ => result.push(byte as char),
            }
        }
        result
    }
}
