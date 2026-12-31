//! Arena-based AST — AST-1 Phase 1.
//!
//! New AST representation using `Arena<Node>`, `NodeId`, `SymbolId`, and `SpanId`.
//! This coexists with the old trait-based `src/ast.rs` during migration.
//! Phase 3 will remove the old AST and keep only this one.

use crate::intern::{NodeId, SpanId, SymbolId};
use std::fmt;

/// Kind of a conditional branch (if, if let, pattern, switch value, default).
#[derive(Debug, Clone)]
pub enum ConditionalBranchKind {
    /// Simple condition (for if)
    Condition(NodeId),
    /// If let condition (variable, value)
    IfLet(SymbolId, NodeId),
    /// Pattern match (pattern)
    Pattern(NodeId),
    /// Switch case value (value)
    SwitchValue(NodeId),
    /// Default branch
    Default,
}

/// A single branch in a normalized ConditionalExpression
#[derive(Debug, Clone)]
pub struct ConditionalBranch {
    pub kind: ConditionalBranchKind,
    pub consequence: NodeId,
}

/// Kind of normalized loop
#[derive(Debug, Clone)]
pub enum LoopKind {
    /// Infinite loop
    Loop,
    /// While loop (condition)
    While(NodeId),
    /// Repeat loop (count)
    Repeat(NodeId),
    /// For loop (variable, iterable)
    For(NodeId, NodeId),
}

/// Variance of a generic type parameter.
/// Currently ignored. Reserved for future variance analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variance {
    Invariant,
    Covariant,
    Contravariant,
}

/// A node in the arena-allocated AST tree.
///
/// Every variant includes `span: SpanId` (mandatory, no `Option`).
/// Identifiers use `SymbolId` instead of `String`.
/// Child nodes use `NodeId` instead of `Box<dyn Statement/Expression>`.
#[derive(Debug, Clone)]
pub enum Node {
    // ═══ Program ═══════════════════════════════════════════════════
    Program {
        statements: Vec<NodeId>,
        span: SpanId,
    },

    // ═══ Statements ════════════════════════════════════════════════
    ExpressionStatement {
        expression: NodeId,
        span: SpanId,
    },
    LetStatement {
        name: SymbolId,
        value: NodeId,
        mutable: bool,
        type_annotation: Option<NodeId>,
        span: SpanId,
    },
    ConstStatement {
        name: SymbolId,
        value: NodeId,
        span: SpanId,
    },
    ReturnStatement {
        value: Option<NodeId>,
        span: SpanId,
    },
    BlockStatement {
        statements: Vec<NodeId>,
        span: SpanId,
    },
    UnsafeBlockStatement {
        body: NodeId,
        span: SpanId,
    },
    IfStatement {
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
        span: SpanId,
    },
    WhileStatement {
        condition: NodeId,
        body: NodeId,
        span: SpanId,
    },
    ForStatement {
        variable: NodeId,
        iterable: NodeId,
        end: NodeId,
        body: NodeId,
        span: SpanId,
    },
    CStyleForStatement {
        init: Option<NodeId>,
        condition: Option<NodeId>,
        update: Option<NodeId>,
        body: NodeId,
        span: SpanId,
    },
    BreakStatement {
        span: SpanId,
    },
    ContinueStatement {
        span: SpanId,
    },
    SwitchStatement {
        discriminant: NodeId,
        arms: Vec<NodeId>,
        default: Option<NodeId>,
        span: SpanId,
    },
    SwitchArm {
        value: NodeId,
        body: NodeId,
        span: SpanId,
    },
    ImportStatement {
        module_path: Vec<SymbolId>,
        alias: Option<SymbolId>,
        span: SpanId,
    },
    ExternStatement {
        name: SymbolId,
        params: Vec<NodeId>,
        return_type: Option<NodeId>,
        c_symbol: Option<SymbolId>,
        span: SpanId,
    },

    // ═══ Expressions ═══════════════════════════════════════════════
    Identifier {
        name: SymbolId,
        span: SpanId,
    },
    NumberLiteral {
        value: i64,
        span: SpanId,
    },
    FloatLiteral {
        value: f64,
        span: SpanId,
    },
    StringLiteral {
        value: SymbolId,
        span: SpanId,
    },
    CharLiteral {
        value: char,
        span: SpanId,
    },
    BoolLiteral {
        value: bool,
        span: SpanId,
    },
    PrefixExpression {
        operator: SymbolId,
        right: NodeId,
        span: SpanId,
    },
    CastExpression {
        expression: NodeId,
        target_type: NodeId,
        is_unsafe: bool,
        span: SpanId,
    },
    InfixExpression {
        left: NodeId,
        operator: SymbolId,
        right: NodeId,
        span: SpanId,
    },
    CallExpression {
        function: NodeId,
        arguments: Vec<NodeId>,
        generic_args: Vec<NodeId>,
        span: SpanId,
    },
    IndexExpression {
        left: NodeId,
        index: NodeId,
        span: SpanId,
    },
    ArrayLiteral {
        elements: Vec<NodeId>,
        span: SpanId,
    },
    MapLiteral {
        pairs: Vec<(NodeId, NodeId)>,
        span: SpanId,
    },
    FunctionLiteral {
        params: Vec<NodeId>,
        body: NodeId,
        return_type: Option<NodeId>,
        is_move: bool,
        span: SpanId,
    },
    IfExpression {
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
        span: SpanId,
    },
    MatchExpression {
        value: NodeId,
        arms: Vec<NodeId>,
        span: SpanId,
    },
    // Normalized conditional expression: covers if, if let, match, switch
    ConditionalExpression {
        discriminant: Option<NodeId>,
        branches: Vec<ConditionalBranch>,
        default: Option<NodeId>,
        span: SpanId,
    },
    // Normalized loop expression: covers while, for, loop
    LoopExpression {
        kind: LoopKind,
        body: NodeId,
        span: SpanId,
    },
    StructLiteral {
        name: SymbolId,
        fields: Vec<NodeId>,
        span: SpanId,
    },
    FieldAccess {
        object: NodeId,
        field: SymbolId,
        span: SpanId,
    },
    MethodCall {
        object: NodeId,
        method: SymbolId,
        arguments: Vec<NodeId>,
        span: SpanId,
    },
    ReferenceExpression {
        target: NodeId,
        mutable: bool,
        span: SpanId,
    },
    DereferenceExpression {
        target: NodeId,
        span: SpanId,
    },
    OptionalValue {
        inner: Option<NodeId>,
        span: SpanId,
    },

    // ═══ Patterns ══════════════════════════════════════════════════
    PatternIdentifier {
        name: SymbolId,
        span: SpanId,
    },
    PatternLiteral {
        value: NodeId,
        span: SpanId,
    },
    PatternWildcard {
        span: SpanId,
    },
    PatternStruct {
        name: SymbolId,
        fields: Vec<(SymbolId, NodeId)>,
        rest: bool,
        span: SpanId,
    },
    PatternEnum {
        name: SymbolId,
        variant: SymbolId,
        args: Vec<NodeId>,
        span: SpanId,
    },
    PatternOr {
        patterns: Vec<NodeId>,
        span: SpanId,
    },
    PatternRange {
        low: NodeId,
        high: NodeId,
        span: SpanId,
    },

    // ═══ Declarations ══════════════════════════════════════════════
    FunctionDeclaration {
        name: SymbolId,
        params: Vec<NodeId>,
        return_type: Option<NodeId>,
        body: NodeId,
        is_public: bool,
        is_async: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    StructDeclaration {
        name: SymbolId,
        fields: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    EnumDeclaration {
        name: SymbolId,
        variants: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
        generics: Vec<NodeId>,
    },
    TraitDeclaration {
        name: SymbolId,
        methods: Vec<NodeId>,
        associated_types: Vec<NodeId>,
        bounds: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
    },
    ImplDeclaration {
        type_name: NodeId,
        trait_name: Option<NodeId>,
        /// I9.3 (D1): declared generic params (empty for concrete impls).
        generics: Vec<NodeId>,
        /// I9.3: full impl target pattern interned (e.g. `ت`, `مصفوفة<ت>`, `عدد`).
        target_pattern: Option<SymbolId>,
        methods: Vec<NodeId>,
        associated_types: Vec<NodeId>,
        is_public: bool,
        span: SpanId,
    },
    TypeAliasDeclaration {
        name: SymbolId,
        underlying: NodeId,
        is_public: bool,
        span: SpanId,
    },

    // ═══ Sub-nodes ═════════════════════════════════════════════════
    FunctionParameter {
        name: SymbolId,
        type_annotation: Option<NodeId>,
        mutable: bool,
        span: SpanId,
    },
    StructField {
        name: SymbolId,
        type_annotation: NodeId,
        is_public: bool,
        span: SpanId,
    },
    EnumVariant {
        name: SymbolId,
        fields: Vec<NodeId>,
        /// C2 (D5): the optional explicit discriminant expression (`أحمر = 2 + 3`),
        /// carried into the arena so the const-eval engine (not an index fallback)
        /// decides the variant's tag value.
        discriminant: Option<NodeId>,
        span: SpanId,
    },
    TraitMethod {
        name: SymbolId,
        params: Vec<NodeId>,
        return_type: Option<NodeId>,
        default_body: Option<NodeId>,
        is_async: bool,
        span: SpanId,
    },
    /// Associated type declaration: `type Item;` (in trait) or `type Item = u32;` (in impl)
    TraitAssociatedType {
        name: SymbolId,
        bounds: Vec<NodeId>,
        underlying_type: Option<NodeId>,
        span: SpanId,
    },
    MatchArm {
        pattern: NodeId,
        guard: Option<NodeId>,
        body: NodeId,
        span: SpanId,
    },
    TypeAnnotation {
        name: SymbolId,
        params: Vec<NodeId>,
        span: SpanId,
    },
    WhereClause {
        bounds: Vec<NodeId>,
        span: SpanId,
    },
    WhereBound {
        type_param: NodeId,
        trait_name: SymbolId,
        span: SpanId,
    },
    /// Generic type or const parameter declaration.
    ///
    /// - Type param (e.g., `<ت: قابل_للطباعة>`): `const_type` is `None`, `bounds` has trait bounds.
    /// - Const param (e.g., `<ثابت N: عدد>`): `const_type` is `Some(TypeAnnotation for عدد)`, `bounds` is empty.
    /// Canonical representation: arena carries metadata, semantic phases consume it.
    GenericParam {
        name: SymbolId,
        bounds: Vec<NodeId>,          // Trait bounds (type params only)
        const_type: Option<NodeId>,   // None → type param, Some(ty) → const param with this type
        where_clause: Option<NodeId>, // Reserved for future lowering once where-clause support is added.
        variance: Variance,           // Currently ignored. Reserved for future variance analysis.
        span: SpanId,
    },
    StructFieldValue {
        name: SymbolId,
        value: NodeId,
        span: SpanId,
    },
}

/// Helper: get the `SymbolId` name from common node variants.
pub fn get_node_name(node: &Node) -> Option<SymbolId> {
    match node {
        Node::Identifier { name, .. }
        | Node::LetStatement { name, .. }
        | Node::ConstStatement { name, .. }
        | Node::FunctionDeclaration { name, .. }
        | Node::StructDeclaration { name, .. }
        | Node::EnumDeclaration { name, .. }
        | Node::TraitDeclaration { name, .. }
        | Node::TypeAliasDeclaration { name, .. }
        | Node::FunctionParameter { name, .. }
        | Node::StructField { name, .. }
        | Node::EnumVariant { name, .. }
        | Node::TraitMethod { name, .. }
        | Node::TraitAssociatedType { name, .. }
        | Node::PatternIdentifier { name, .. }
        | Node::StructFieldValue { name, .. }
        | Node::GenericParam { name, .. } => Some(*name),
        _ => None,
    }
}

impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Program { statements, .. } => write!(f, "Program({} nodes)", statements.len()),
            Node::LetStatement { name, .. } => write!(f, "Let({})", name.0),
            Node::ConstStatement { name, .. } => write!(f, "Const({})", name.0),
            Node::ReturnStatement { .. } => write!(f, "Return"),
            Node::BlockStatement { statements, .. } => {
                write!(f, "Block({} stmts)", statements.len())
            }
            Node::UnsafeBlockStatement { .. } => write!(f, "UnsafeBlock"),
            Node::IfStatement { .. } => write!(f, "If"),
            Node::WhileStatement { .. } => write!(f, "While"),
            Node::ForStatement { .. } => write!(f, "For"),
            Node::CStyleForStatement { .. } => write!(f, "CStyleFor"),
            Node::BreakStatement { .. } => write!(f, "Break"),
            Node::ContinueStatement { .. } => write!(f, "Continue"),
            Node::SwitchStatement { arms, .. } => write!(f, "Switch({} arms)", arms.len()),
            Node::SwitchArm { .. } => write!(f, "SwitchArm"),
            Node::ImportStatement { module_path, .. } => {
                write!(f, "Import({} parts)", module_path.len())
            }
            Node::ExternStatement { name, .. } => write!(f, "Extern({})", name.0),
            Node::ExpressionStatement { .. } => write!(f, "ExprStmt"),
            Node::Identifier { name, .. } => write!(f, "Ident({})", name.0),
            Node::NumberLiteral { value, .. } => write!(f, "Num({})", value),
            Node::FloatLiteral { value, .. } => write!(f, "Float({})", value),
            Node::StringLiteral { .. } => write!(f, "Str"),
            Node::CharLiteral { value, .. } => write!(f, "Char('{}')", value),
            Node::BoolLiteral { value, .. } => write!(f, "Bool({})", value),
            Node::PrefixExpression { operator, .. } => write!(f, "Prefix({})", operator.0),
            Node::CastExpression { is_unsafe, .. } => {
                if *is_unsafe {
                    write!(f, "UnsafeCast")
                } else {
                    write!(f, "Cast")
                }
            }
            Node::InfixExpression { operator, .. } => write!(f, "Infix({})", operator.0),
            Node::CallExpression { .. } => write!(f, "Call"),
            Node::IndexExpression { .. } => write!(f, "Index"),
            Node::ArrayLiteral { elements, .. } => write!(f, "Array({} elems)", elements.len()),
            Node::MapLiteral { pairs, .. } => write!(f, "Map({} pairs)", pairs.len()),
            Node::FunctionLiteral { .. } => write!(f, "FnLit"),
            Node::IfExpression { .. } => write!(f, "IfExpr"),
            Node::MatchExpression { arms, .. } => write!(f, "Match({} arms)", arms.len()),
            Node::ConditionalExpression { branches, .. } => {
                write!(f, "Conditional({} branches)", branches.len())
            }
            Node::LoopExpression { kind, .. } => match kind {
                LoopKind::Loop => write!(f, "Loop"),
                LoopKind::While(_) => write!(f, "Loop(While)"),
                LoopKind::Repeat(_) => write!(f, "Loop(Repeat)"),
                LoopKind::For(..) => write!(f, "Loop(For)"),
            },
            Node::StructLiteral { name, .. } => write!(f, "StructLit({})", name.0),
            Node::FieldAccess { field, .. } => write!(f, "FieldAcc({})", field.0),
            Node::MethodCall { method, .. } => write!(f, "MethCall({})", method.0),
            Node::FunctionDeclaration { name, .. } => write!(f, "Fn({})", name.0),
            Node::StructDeclaration { name, .. } => write!(f, "Struct({})", name.0),
            Node::EnumDeclaration { name, .. } => write!(f, "Enum({})", name.0),
            Node::TraitDeclaration {
                name,
                associated_types,
                ..
            } => write!(f, "Trait({}, assoc={})", name.0, associated_types.len()),
            Node::ImplDeclaration {
                associated_types, ..
            } => write!(f, "Impl(assoc={})", associated_types.len()),
            Node::TypeAliasDeclaration { name, .. } => write!(f, "TypeAlias({})", name.0),
            Node::PatternIdentifier { name, .. } => write!(f, "PatIdent({})", name.0),
            Node::PatternLiteral { .. } => write!(f, "PatLit"),
            Node::PatternWildcard { .. } => write!(f, "PatWild"),
            Node::PatternStruct { name, .. } => write!(f, "PatStruct({})", name.0),
            Node::PatternEnum { name, .. } => write!(f, "PatEnum({})", name.0),
            Node::PatternOr { patterns, .. } => write!(f, "PatOr({})", patterns.len()),
            Node::PatternRange { .. } => write!(f, "PatRange"),
            Node::FunctionParameter { name, .. } => write!(f, "Param({})", name.0),
            Node::StructField { name, .. } => write!(f, "Field({})", name.0),
            Node::EnumVariant { name, .. } => write!(f, "Variant({})", name.0),
            Node::TraitMethod { name, .. } => write!(f, "TraitMeth({})", name.0),
            Node::TraitAssociatedType { name, .. } => write!(f, "AssocType({})", name.0),
            Node::MatchArm { .. } => write!(f, "MatchArm"),
            Node::TypeAnnotation { name, .. } => write!(f, "Type({})", name.0),
            Node::WhereClause { .. } => write!(f, "Where"),
            Node::WhereBound { .. } => write!(f, "WhereBound"),
            Node::GenericParam {
                name,
                bounds,
                const_type,
                ..
            } => {
                if const_type.is_some() {
                    write!(f, "ConstParam({} const)", name.0)
                } else {
                    write!(f, "GenericParam({} bounds={})", name.0, bounds.len())
                }
            }
            Node::StructFieldValue { name, .. } => write!(f, "FieldVal({})", name.0),
            Node::ReferenceExpression { mutable, .. } => {
                if *mutable {
                    write!(f, "RefMut")
                } else {
                    write!(f, "Ref")
                }
            }
            Node::DereferenceExpression { .. } => write!(f, "Deref"),
            Node::OptionalValue { inner, .. } => {
                if inner.is_some() {
                    write!(f, "SomeVal")
                } else {
                    write!(f, "NoneVal")
                }
            }
        }
    }
}

/// Helper: get the `SpanId` from any node variant.
pub fn get_node_span(node: &Node) -> SpanId {
    match node {
        Node::Program { span, .. }
        | Node::ExpressionStatement { span, .. }
        | Node::LetStatement { span, .. }
        | Node::ConstStatement { span, .. }
        | Node::ReturnStatement { span, .. }
        | Node::BlockStatement { span, .. }
        | Node::UnsafeBlockStatement { span, .. }
        | Node::IfStatement { span, .. }
        | Node::WhileStatement { span, .. }
        | Node::ForStatement { span, .. }
        | Node::CStyleForStatement { span, .. }
        | Node::BreakStatement { span }
        | Node::ContinueStatement { span }
        | Node::SwitchStatement { span, .. }
        | Node::SwitchArm { span, .. }
        | Node::ImportStatement { span, .. }
        | Node::ExternStatement { span, .. }
        | Node::Identifier { span, .. }
        | Node::NumberLiteral { span, .. }
        | Node::FloatLiteral { span, .. }
        | Node::StringLiteral { span, .. }
        | Node::CharLiteral { span, .. }
        | Node::BoolLiteral { span, .. }
        | Node::PrefixExpression { span, .. }
        | Node::CastExpression { span, .. }
        | Node::InfixExpression { span, .. }
        | Node::CallExpression { span, .. }
        | Node::IndexExpression { span, .. }
        | Node::ArrayLiteral { span, .. }
        | Node::MapLiteral { span, .. }
        | Node::FunctionLiteral { span, .. }
        | Node::IfExpression { span, .. }
        | Node::MatchExpression { span, .. }
        | Node::ConditionalExpression { span, .. }
        | Node::LoopExpression { span, .. }
        | Node::StructLiteral { span, .. }
        | Node::PatternIdentifier { span, .. }
        | Node::PatternLiteral { span, .. }
        | Node::PatternWildcard { span }
        | Node::PatternStruct { span, .. }
        | Node::PatternEnum { span, .. }
        | Node::PatternOr { span, .. }
        | Node::PatternRange { span, .. }
        | Node::FunctionDeclaration { span, .. }
        | Node::StructDeclaration { span, .. }
        | Node::EnumDeclaration { span, .. }
        | Node::TraitDeclaration { span, .. }
        | Node::ImplDeclaration { span, .. }
        | Node::TypeAliasDeclaration { span, .. }
        | Node::FunctionParameter { span, .. }
        | Node::StructField { span, .. }
        | Node::EnumVariant { span, .. }
        | Node::TraitMethod { span, .. }
        | Node::TraitAssociatedType { span, .. }
        | Node::MatchArm { span, .. }
        | Node::TypeAnnotation { span, .. }
        | Node::WhereClause { span, .. }
        | Node::WhereBound { span, .. }
        | Node::GenericParam { span, .. }
        | Node::StructFieldValue { span, .. }
        | Node::FieldAccess { span, .. }
        | Node::MethodCall { span, .. }
        | Node::ReferenceExpression { span, .. }
        | Node::DereferenceExpression { span, .. }
        | Node::OptionalValue { span, .. } => *span,
    }
}
