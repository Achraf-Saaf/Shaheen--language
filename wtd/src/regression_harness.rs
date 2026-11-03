//! Regression Harness — Dual Pipeline Comparison
//!
//! Runs both the old and arena pipelines on the same source,
//! compares AST structure, semantic analysis, MIR, and IR output.
//!
//! Usage:
//!   shahin build file.sha --compare
//!   or programmatically via `compare_pipelines(source)`

use crate::convert::convert_program;
use crate::intern::{InternPool, SpanTable};
use crate::lexer::Lexer;
use crate::mir::MirFunction;
use crate::mir_to_ir::generate_ir_from_mir;
use crate::normalizer::normalize_program;
use crate::parser::Parser;
use crate::semantic::SemanticAnalyzer;
use crate::semantic_arena::SemanticArena;
use std::collections::HashMap;

// ── Result Types ──────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct PipelineSnapshot {
    pub source: String,
    pub parser_errors: Vec<String>,
    pub ast_node_count: usize,
    pub ast_type_counts: HashMap<String, usize>,
    pub function_count: usize,
    pub struct_count: usize,
    pub enum_count: usize,
    pub semantic_valid: bool,
    pub semantic_errors: Vec<String>,
    pub mir_function_count: usize,
    pub mir_per_function: Vec<MirFunctionSummary>,
    pub mir_errors: Vec<String>,
    pub llvm_ir: Option<String>,
    pub llvm_ir_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MirFunctionSummary {
    pub name: String,
    pub block_count: usize,
    pub instruction_count: usize,
    pub has_call: bool,
    pub has_return: bool,
}

#[derive(Debug, Clone)]
pub struct ComparisonSection {
    pub label: String,
    pub matched: bool,
    pub old_value: String,
    pub new_value: String,
    pub details: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ComparisonReport {
    pub source: String,
    pub overall_match: bool,
    pub sections: Vec<ComparisonSection>,
    pub diffs: Vec<String>,
}

// ── Arena Node Counter ────────────────────────────────────────

fn count_arena_nodes(
    arena: &crate::intern::Arena<crate::ast_arena::Node>,
) -> (usize, HashMap<String, usize>) {
    let mut count = 0;
    let mut types = HashMap::new();
    for (_, node) in arena.iter() {
        count += 1;
        let name = variant_name(node);
        *types.entry(name).or_insert(0) += 1;
    }
    (count, types)
}

fn variant_name(node: &crate::ast_arena::Node) -> String {
    match node {
        crate::ast_arena::Node::Program { .. } => "Program".to_string(),
        crate::ast_arena::Node::ExpressionStatement { .. } => "ExpressionStatement".to_string(),
        crate::ast_arena::Node::LetStatement { .. } => "LetStatement".to_string(),
        crate::ast_arena::Node::ConstStatement { .. } => "ConstStatement".to_string(),
        crate::ast_arena::Node::ReturnStatement { .. } => "ReturnStatement".to_string(),
        crate::ast_arena::Node::BlockStatement { .. } => "BlockStatement".to_string(),
        crate::ast_arena::Node::IfStatement { .. } => "IfStatement".to_string(),
        crate::ast_arena::Node::WhileStatement { .. } => "WhileStatement".to_string(),
        crate::ast_arena::Node::ForStatement { .. } => "ForStatement".to_string(),
        crate::ast_arena::Node::BreakStatement { .. } => "BreakStatement".to_string(),
        crate::ast_arena::Node::ContinueStatement { .. } => "ContinueStatement".to_string(),
        crate::ast_arena::Node::SwitchStatement { .. } => "SwitchStatement".to_string(),
        crate::ast_arena::Node::SwitchArm { .. } => "SwitchArm".to_string(),
        crate::ast_arena::Node::ImportStatement { .. } => "ImportStatement".to_string(),
        crate::ast_arena::Node::ExternStatement { .. } => "ExternStatement".to_string(),
        crate::ast_arena::Node::Identifier { .. } => "Identifier".to_string(),
        crate::ast_arena::Node::NumberLiteral { .. } => "NumberLiteral".to_string(),
        crate::ast_arena::Node::FloatLiteral { .. } => "FloatLiteral".to_string(),
        crate::ast_arena::Node::StringLiteral { .. } => "StringLiteral".to_string(),
        crate::ast_arena::Node::CharLiteral { .. } => "CharLiteral".to_string(),
        crate::ast_arena::Node::BoolLiteral { .. } => "BoolLiteral".to_string(),
        crate::ast_arena::Node::PrefixExpression { .. } => "PrefixExpression".to_string(),
        crate::ast_arena::Node::InfixExpression { .. } => "InfixExpression".to_string(),
        crate::ast_arena::Node::CallExpression { .. } => "CallExpression".to_string(),
        crate::ast_arena::Node::IndexExpression { .. } => "IndexExpression".to_string(),
        crate::ast_arena::Node::ArrayLiteral { .. } => "ArrayLiteral".to_string(),
        crate::ast_arena::Node::MapLiteral { .. } => "MapLiteral".to_string(),
        crate::ast_arena::Node::FunctionLiteral { .. } => "FunctionLiteral".to_string(),
        crate::ast_arena::Node::IfExpression { .. } => "IfExpression".to_string(),
        crate::ast_arena::Node::MatchExpression { .. } => "MatchExpression".to_string(),
        crate::ast_arena::Node::ConditionalExpression { .. } => "ConditionalExpression".to_string(),
        crate::ast_arena::Node::LoopExpression { .. } => "LoopExpression".to_string(),
        crate::ast_arena::Node::StructLiteral { .. } => "StructLiteral".to_string(),
        crate::ast_arena::Node::FieldAccess { .. } => "FieldAccess".to_string(),
        crate::ast_arena::Node::MethodCall { .. } => "MethodCall".to_string(),
        crate::ast_arena::Node::ReferenceExpression { .. } => "ReferenceExpression".to_string(),
        crate::ast_arena::Node::DereferenceExpression { .. } => "DereferenceExpression".to_string(),
        crate::ast_arena::Node::FunctionDeclaration { .. } => "FunctionDeclaration".to_string(),
        crate::ast_arena::Node::StructDeclaration { .. } => "StructDeclaration".to_string(),
        crate::ast_arena::Node::EnumDeclaration { .. } => "EnumDeclaration".to_string(),
        crate::ast_arena::Node::TraitDeclaration { .. } => "TraitDeclaration".to_string(),
        crate::ast_arena::Node::ImplDeclaration { .. } => "ImplDeclaration".to_string(),
        crate::ast_arena::Node::TypeAliasDeclaration { .. } => "TypeAliasDeclaration".to_string(),
        crate::ast_arena::Node::FunctionParameter { .. } => "FunctionParameter".to_string(),
        crate::ast_arena::Node::StructField { .. } => "StructField".to_string(),
        crate::ast_arena::Node::EnumVariant { .. } => "EnumVariant".to_string(),
        crate::ast_arena::Node::TraitMethod { .. } => "TraitMethod".to_string(),
        crate::ast_arena::Node::TraitAssociatedType { .. } => "TraitAssociatedType".to_string(),
        crate::ast_arena::Node::MatchArm { .. } => "MatchArm".to_string(),
        crate::ast_arena::Node::TypeAnnotation { .. } => "TypeAnnotation".to_string(),
        crate::ast_arena::Node::WhereClause { .. } => "WhereClause".to_string(),
        crate::ast_arena::Node::WhereBound { .. } => "WhereBound".to_string(),
        crate::ast_arena::Node::StructFieldValue { .. } => "StructFieldValue".to_string(),
        _ => format!("{:?}", node),
    }
}

// ── Old AST Node Counter ──────────────────────────────────────

fn count_old_nodes(program: &crate::ast::Program) -> (usize, HashMap<String, usize>) {
    let mut count = 0;
    let mut types = HashMap::new();

    // Count statements at top level
    for stmt in &program.statements {
        count_old_statement(stmt.as_ref(), &mut count, &mut types);
    }

    (count, types)
}

fn count_old_statement(
    stmt: &dyn crate::ast::Statement,
    count: &mut usize,
    types: &mut HashMap<String, usize>,
) {
    *count += 1;
    let any = stmt.as_any();

    macro_rules! inc_type {
        ($name:expr) => {
            *types.entry($name.to_string()).or_insert(0) += 1;
        };
    }

    if let Some(vs) = any.downcast_ref::<crate::ast::VarStatement>() {
        inc_type!("VarStatement");
        if let Some(ref val) = vs.value {
            count_old_expression(val.as_ref(), count, types);
        }
    } else if let Some(fs) = any.downcast_ref::<crate::ast::FunctionStatement>() {
        inc_type!("FunctionStatement");
        for _ in &fs.parameters {
            *count += 1;
            inc_type!("FunctionParameter");
        }
        if let Some(ref _rt) = fs.return_type {
            *count += 1;
            inc_type!("TypeAnnotation");
        }
        // Count body statements
        for inner in &fs.body.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
    } else if let Some(es) = any.downcast_ref::<crate::ast::ExpressionStatement>() {
        inc_type!("ExpressionStatement");
        if let Some(ref expr) = es.expression {
            count_old_expression(expr.as_ref(), count, types);
        }
    } else if let Some(rs) = any.downcast_ref::<crate::ast::ReturnStatement>() {
        inc_type!("ReturnStatement");
        if let Some(ref val) = rs.return_value {
            count_old_expression(val.as_ref(), count, types);
        }
    } else if let Some(ss) = any.downcast_ref::<crate::ast::StructStatement>() {
        inc_type!("StructStatement");
        for _ in &ss.fields {
            *count += 1;
            inc_type!("StructField");
        }
    } else if let Some(es) = any.downcast_ref::<crate::ast::EnumStatement>() {
        inc_type!("EnumStatement");
        for _ in &es.variants {
            *count += 1;
            inc_type!("EnumVariant");
        }
    } else if let Some(bs) = any.downcast_ref::<crate::ast::BlockStatement>() {
        inc_type!("BlockStatement");
        for inner in &bs.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
    } else {
        inc_type!("OtherStatement");
    }
}

fn count_old_expression(
    expr: &dyn crate::ast::Expression,
    count: &mut usize,
    types: &mut HashMap<String, usize>,
) {
    *count += 1;
    let any = expr.as_any();

    macro_rules! inc_type {
        ($name:expr) => {
            *types.entry($name.to_string()).or_insert(0) += 1;
        };
    }

    if any.downcast_ref::<crate::ast::IntegerLiteral>().is_some() {
        inc_type!("IntegerLiteral");
    } else if any.downcast_ref::<crate::ast::FloatLiteral>().is_some() {
        inc_type!("FloatLiteral");
    } else if any.downcast_ref::<crate::ast::BooleanLiteral>().is_some() {
        inc_type!("BooleanLiteral");
    } else if any.downcast_ref::<crate::ast::StringLiteral>().is_some() {
        inc_type!("StringLiteral");
    } else if let Some(_id) = any.downcast_ref::<crate::ast::Identifier>() {
        inc_type!("Identifier");
    } else if let Some(ie) = any.downcast_ref::<crate::ast::InfixExpression>() {
        inc_type!("InfixExpression");
        count_old_expression(ie.left.as_ref(), count, types);
        count_old_expression(ie.right.as_ref(), count, types);
    } else if let Some(pe) = any.downcast_ref::<crate::ast::PrefixExpression>() {
        inc_type!("PrefixExpression");
        count_old_expression(pe.right.as_ref(), count, types);
    } else if let Some(ce) = any.downcast_ref::<crate::ast::CallExpression>() {
        inc_type!("CallExpression");
        count_old_expression(ce.function.as_ref(), count, types);
        for arg in &ce.arguments {
            count_old_expression(arg.as_ref(), count, types);
        }
    } else if let Some(ie) = any.downcast_ref::<crate::ast::IfExpression>() {
        inc_type!("IfExpression");
        count_old_expression(ie.condition.as_ref(), count, types);
        // consequence is a BlockStatement
        for inner in &ie.consequence.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
        // alternative is an Option<Box<dyn Statement>>
        if let Some(ref alt) = ie.alternative {
            count_old_statement(alt.as_ref(), count, types);
        }
    } else if let Some(sl) = any.downcast_ref::<crate::ast::StructLiteral>() {
        inc_type!("StructLiteral");
        for fv in &sl.fields {
            count_old_expression(fv.value.as_ref(), count, types);
            *count += 1;
            inc_type!("StructFieldValue");
        }
    } else if any.downcast_ref::<crate::ast::FieldAccess>().is_some() {
        inc_type!("FieldAccess");
    } else if let Some(be) = any.downcast_ref::<crate::ast::BlockExpression>() {
        inc_type!("BlockExpression");
        for inner in &be.block.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
    } else if let Some(fl) = any.downcast_ref::<crate::ast::FunctionLiteral>() {
        inc_type!("FunctionLiteral");
        for inner in &fl.body.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
    } else if let Some(al) = any.downcast_ref::<crate::ast::ArrayLiteral>() {
        inc_type!("ArrayLiteral");
        for elem in &al.elements {
            count_old_expression(elem.as_ref(), count, types);
        }
    } else if let Some(me) = any.downcast_ref::<crate::ast::MethodCall>() {
        inc_type!("MethodCall");
        count_old_expression(me.object.as_ref(), count, types);
        for arg in &me.arguments {
            count_old_expression(arg.as_ref(), count, types);
        }
    } else if let Some(we) = any.downcast_ref::<crate::ast::WhileExpression>() {
        inc_type!("WhileExpression");
        count_old_expression(we.condition.as_ref(), count, types);
        for inner in &we.body.statements {
            count_old_statement(inner.as_ref(), count, types);
        }
    } else if any.downcast_ref::<crate::ast::MatchExpression>().is_some() {
        inc_type!("MatchExpression");
    } else {
        inc_type!("OtherExpression");
    }
}

// ── Old Pipeline Runner ───────────────────────────────────────

fn run_old_pipeline(source: &str) -> PipelineSnapshot {
    let lexer = Lexer::new(source);
    let mut session = crate::compiler_session::CompilerSession::default();
    let file_id = crate::source_manager::FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors = parser.errors().to_vec();

    if !parser_errors.is_empty() {
        return PipelineSnapshot {
            source: source.to_string(),
            parser_errors,
            ast_node_count: 0,
            ast_type_counts: HashMap::new(),
            function_count: 0,
            struct_count: 0,
            enum_count: 0,
            semantic_valid: false,
            semantic_errors: vec!["Parser errors".to_string()],
            mir_function_count: 0,
            mir_per_function: Vec::new(),
            mir_errors: Vec::new(),
            llvm_ir: None,
            llvm_ir_error: None,
        };
    }

    let (ast_node_count, ast_type_counts) = count_old_nodes(&program);

    let normalized = normalize_program(&program);

    // Count declarations
    let mut function_count = 0;
    let mut struct_count = 0;
    let mut enum_count = 0;
    for stmt in &normalized.statements {
        let any = stmt.as_any();
        if any
            .downcast_ref::<crate::ast::FunctionStatement>()
            .is_some()
        {
            function_count += 1;
        }
        if any.downcast_ref::<crate::ast::StructStatement>().is_some() {
            struct_count += 1;
        }
        if any.downcast_ref::<crate::ast::EnumStatement>().is_some() {
            enum_count += 1;
        }
    }

    let mut analyzer = SemanticAnalyzer::with_stdlib(String::new());
    analyzer.analyze(&normalized);
    let semantic_valid = analyzer.errors().is_empty();
    let semantic_errors: Vec<String> = analyzer
        .errors()
        .iter()
        .map(|e| format!("{:?}", e))
        .collect();

    // Hoisted out of the lowering branch: this arena owns the `TypeId`s the MIR
    // carries, so it is the only table the backend may read them from.
    let mut semantic = crate::semantic_arena::SemanticArena::new();
    let (mir_functions, mut mir_errors) = if semantic_valid {
        let _pool = crate::intern::InternPool::new();
        crate::ast_to_mir::generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut semantic,
        )
    } else {
        let mut dc = crate::diagnostic_collector::DiagnosticCollector::new();
        dc.push_message("Semantic errors, skipping MIR".to_string());
        (Vec::new(), dc)
    };

    if mir_errors.is_empty() {
        let validation_res = crate::mir_validator::validate_all_mir(&mir_functions);
        for (name, res) in validation_res {
            if !res.valid {
                for err in res.errors {
                    mir_errors.push_message(format!(
                        "MIR Validation error in {}: {}",
                        name.as_deref().unwrap_or("<unnamed>"),
                        err.message
                    ));
                }
            }
        }
    }

    let mir_summaries: Vec<MirFunctionSummary> =
        mir_functions.iter().map(|f| summarize_mir(f)).collect();

    let (llvm_ir, llvm_ir_error) = if mir_errors.is_empty() && !mir_functions.is_empty() {
        match generate_ir_from_mir(
            &mir_functions,
            "old_module",
            &mut semantic,
            &HashMap::new(),
            &HashMap::new(),
        ) {
            Ok(ir) => (Some(ir), None),
            Err(e) => (None, Some(e)),
        }
    } else {
        (None, None)
    };

    PipelineSnapshot {
        source: source.to_string(),
        parser_errors,
        ast_node_count,
        ast_type_counts,
        function_count,
        struct_count,
        enum_count,
        semantic_valid,
        semantic_errors,
        mir_function_count: mir_functions.len(),
        mir_per_function: mir_summaries,
        mir_errors: mir_errors
            .diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect(),
        llvm_ir,
        llvm_ir_error,
    }
}

// ── Arena Pipeline Runner ─────────────────────────────────────

fn run_arena_pipeline(source: &str) -> PipelineSnapshot {
    let lexer = Lexer::new(source);
    let mut session = crate::compiler_session::CompilerSession::default();
    let file_id = crate::source_manager::FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors = parser.errors().to_vec();

    if !parser_errors.is_empty() {
        return PipelineSnapshot {
            source: source.to_string(),
            parser_errors,
            ast_node_count: 0,
            ast_type_counts: HashMap::new(),
            function_count: 0,
            struct_count: 0,
            enum_count: 0,
            semantic_valid: false,
            semantic_errors: vec!["Parser errors".to_string()],
            mir_function_count: 0,
            mir_per_function: Vec::new(),
            mir_errors: Vec::new(),
            llvm_ir: None,
            llvm_ir_error: None,
        };
    }

    let normalized = normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let (ast_node_count, ast_type_counts) = count_arena_nodes(&arena);

    // Count declarations
    let mut function_count = 0;
    let mut struct_count = 0;
    let mut enum_count = 0;
    if let crate::ast_arena::Node::Program { statements, .. } = arena.get(root) {
        for &stmt_id in statements {
            match arena.get(stmt_id) {
                crate::ast_arena::Node::FunctionDeclaration { .. } => function_count += 1,
                crate::ast_arena::Node::StructDeclaration { .. } => struct_count += 1,
                crate::ast_arena::Node::EnumDeclaration { .. } => enum_count += 1,
                _ => {}
            }
        }
    }

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let semantic_valid = sema.valid;
    let semantic_errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

    let (arena_mir_functions, mut mir_errors) = if semantic_valid {
        let mut a2m = crate::arena_to_mir::ArenaToMir::new(&sema);
        let (fns, errs) = a2m.generate_mir(&arena, &sema, root);
        (fns, errs)
    } else {
        (
            Vec::new(),
            vec!["Semantic errors, skipping MIR".to_string()],
        )
    };
    // NOTE: `sema` keeps its intern pool. It used to be `take_pool()`ed here
    // and discarded, which left the arena name-blind; the backend below reads
    // struct/field names out of this same arena, so the pool has to stay.
    let mir_functions = arena_mir_functions;

    if mir_errors.is_empty() {
        let validation_res = crate::mir_validator::validate_all_mir(&mir_functions);
        for (name, res) in validation_res {
            if !res.valid {
                for err in res.errors {
                    mir_errors.push(format!(
                        "MIR Validation error in {}: {}",
                        name.as_deref().unwrap_or("<unnamed>"),
                        err.message
                    ));
                }
            }
        }
    }

    let mir_summaries: Vec<MirFunctionSummary> =
        mir_functions.iter().map(|f| summarize_mir(f)).collect();

    let (llvm_ir, llvm_ir_error) = if mir_errors.is_empty() && !mir_functions.is_empty() {
        // `sema` is the arena that analysed this program and interned every
        // `TypeId` its MIR carries — the backend must use it, not a fresh table.
        match generate_ir_from_mir(
            &mir_functions,
            "arena_module",
            &mut sema,
            &HashMap::new(),
            &HashMap::new(),
        ) {
            Ok(ir) => (Some(ir), None),
            Err(e) => (None, Some(e)),
        }
    } else {
        (None, None)
    };

    PipelineSnapshot {
        source: source.to_string(),
        parser_errors,
        ast_node_count,
        ast_type_counts,
        function_count,
        struct_count,
        enum_count,
        semantic_valid,
        semantic_errors,
        mir_function_count: mir_functions.len(),
        mir_per_function: mir_summaries,
        mir_errors,
        llvm_ir,
        llvm_ir_error,
    }
}

// ── Helpers ───────────────────────────────────────────────────

fn summarize_mir(f: &MirFunction) -> MirFunctionSummary {
    let block_count = f.blocks.len();
    let mut instruction_count = 0;
    let mut has_call = false;
    let mut has_return = false;

    for block in &f.blocks {
        instruction_count += block.instructions.len();
        match &block.terminator {
            crate::mir::Terminator::Call { .. } => has_call = true,
            crate::mir::Terminator::Return { .. } => has_return = true,
            _ => {}
        }
    }

    MirFunctionSummary {
        name: f.name.clone().unwrap_or_else(|| "<unnamed>".to_string()),
        block_count,
        instruction_count,
        has_call,
        has_return,
    }
}

// ── Comparison Engine ─────────────────────────────────────────

pub fn compare_pipelines(source: &str) -> ComparisonReport {
    let old = run_old_pipeline(source);
    let new = run_arena_pipeline(source);
    let mut diffs = Vec::new();
    let mut sections = Vec::new();

    // 1. Parser Errors
    let parser_match = old.parser_errors == new.parser_errors;
    if !parser_match {
        diffs.push("Parser errors differ".to_string());
    }
    sections.push(ComparisonSection {
        label: "Parser".to_string(),
        matched: parser_match,
        old_value: format!("{:?}", old.parser_errors),
        new_value: format!("{:?}", new.parser_errors),
        details: vec![],
    });

    // 2. AST Node Count
    let ast_total_match = old.ast_node_count == new.ast_node_count;
    if !ast_total_match {
        diffs.push(format!(
            "AST node count: old={}, new={}",
            old.ast_node_count, new.ast_node_count
        ));
    }
    let mut ast_details = Vec::new();
    let mut all_keys: Vec<&String> = old
        .ast_type_counts
        .keys()
        .chain(new.ast_type_counts.keys())
        .collect();
    all_keys.sort();
    all_keys.dedup();
    for key in all_keys {
        let ov = old.ast_type_counts.get(key).copied().unwrap_or(0);
        let nv = new.ast_type_counts.get(key).copied().unwrap_or(0);
        if ov != nv {
            ast_details.push(format!("  {}: old={}, new={}", key, ov, nv));
        }
    }
    sections.push(ComparisonSection {
        label: "AST".to_string(),
        matched: ast_total_match,
        old_value: format!("{} nodes", old.ast_node_count),
        new_value: format!("{} nodes", new.ast_node_count),
        details: ast_details,
    });

    // 3. Declaration counts
    let dec_match = old.function_count == new.function_count
        && old.struct_count == new.struct_count
        && old.enum_count == new.enum_count;
    if !dec_match {
        diffs.push(format!(
            "Declarations differ: funcs old={} new={}, structs old={} new={}, enums old={} new={}",
            old.function_count,
            new.function_count,
            old.struct_count,
            new.struct_count,
            old.enum_count,
            new.enum_count,
        ));
    }
    sections.push(ComparisonSection {
        label: "Declarations".to_string(),
        matched: dec_match,
        old_value: format!(
            "fns={}, structs={}, enums={}",
            old.function_count, old.struct_count, old.enum_count
        ),
        new_value: format!(
            "fns={}, structs={}, enums={}",
            new.function_count, new.struct_count, new.enum_count
        ),
        details: vec![],
    });

    // 4. Semantic
    let sem_match = old.semantic_valid == new.semantic_valid
        && old.semantic_errors.len() == new.semantic_errors.len();
    if !sem_match {
        diffs.push(format!(
            "Semantic differ: old valid={} ({} errors), new valid={} ({} errors)",
            old.semantic_valid,
            old.semantic_errors.len(),
            new.semantic_valid,
            new.semantic_errors.len(),
        ));
    }
    let mut sem_details = Vec::new();
    if old.semantic_errors != new.semantic_errors {
        for (i, e) in old.semantic_errors.iter().enumerate() {
            let ne = new
                .semantic_errors
                .get(i)
                .map(|s| s.as_str())
                .unwrap_or("<missing>");
            if e != ne {
                sem_details.push(format!("  Error {}: old='{}' new='{}'", i, e, ne));
            }
        }
        if old.semantic_errors.len() != new.semantic_errors.len() {
            sem_details.push(format!(
                "  Count: old={} new={}",
                old.semantic_errors.len(),
                new.semantic_errors.len()
            ));
        }
    }
    sections.push(ComparisonSection {
        label: "Semantic".to_string(),
        matched: sem_match,
        old_value: format!(
            "valid={}, errors={}",
            old.semantic_valid,
            old.semantic_errors.len()
        ),
        new_value: format!(
            "valid={}, errors={}",
            new.semantic_valid,
            new.semantic_errors.len()
        ),
        details: sem_details,
    });

    // 5. MIR
    let mir_match = old.mir_function_count == new.mir_function_count
        && old.mir_errors.len() == new.mir_errors.len()
        && mir_functions_match(&old.mir_per_function, &new.mir_per_function);
    if !mir_match {
        diffs.push(format!(
            "MIR differ: old {} fns ({} errors), new {} fns ({} errors)",
            old.mir_function_count,
            old.mir_errors.len(),
            new.mir_function_count,
            new.mir_errors.len(),
        ));
    }
    let mut mir_details = Vec::new();
    for (i, (old_f, new_f)) in old
        .mir_per_function
        .iter()
        .zip(new.mir_per_function.iter())
        .enumerate()
    {
        if old_f.block_count != new_f.block_count {
            mir_details.push(format!(
                "  Function #{} ({}): blocks old={} new={}",
                i, old_f.name, old_f.block_count, new_f.block_count
            ));
        }
        if old_f.instruction_count != new_f.instruction_count {
            mir_details.push(format!(
                "  Function #{} ({}): instructions old={} new={}",
                i, old_f.name, old_f.instruction_count, new_f.instruction_count
            ));
        }
    }
    if old.mir_per_function.len() != new.mir_per_function.len() {
        mir_details.push(format!(
            "  Function count: old={} new={}",
            old.mir_per_function.len(),
            new.mir_per_function.len()
        ));
    }
    sections.push(ComparisonSection {
        label: "MIR".to_string(),
        matched: mir_match,
        old_value: format!(
            "{} functions, {} errors",
            old.mir_function_count,
            old.mir_errors.len()
        ),
        new_value: format!(
            "{} functions, {} errors",
            new.mir_function_count,
            new.mir_errors.len()
        ),
        details: mir_details,
    });

    // 6. IR comparison
    let ir_match = if old.llvm_ir_error.is_some() || new.llvm_ir_error.is_some() {
        false
    } else {
        match (&old.llvm_ir, &new.llvm_ir) {
            (Some(a), Some(b)) => normalize_ir(a) == normalize_ir(b),
            (None, None) => true,
            _ => false,
        }
    };
    if !ir_match {
        diffs.push("LLVM IR output differs".to_string());
    }
    sections.push(ComparisonSection {
        label: "LLVM IR".to_string(),
        matched: ir_match,
        old_value: if old.llvm_ir.is_some() {
            format!("{} chars", old.llvm_ir.as_ref().unwrap().len())
        } else {
            "None".to_string()
        },
        new_value: if new.llvm_ir.is_some() {
            format!("{} chars", new.llvm_ir.as_ref().unwrap().len())
        } else {
            "None".to_string()
        },
        details: vec![],
    });

    // Every section printed to the user is part of the verdict. In
    // particular, MIR/LLVM IR drift must never be hidden by green front-end
    // sections.
    let overall_match = all_sections_match(&sections);

    ComparisonReport {
        source: source.to_string(),
        overall_match,
        sections,
        diffs,
    }
}

fn all_sections_match(sections: &[ComparisonSection]) -> bool {
    !sections.is_empty() && sections.iter().all(|section| section.matched)
}

fn mir_functions_match(old: &[MirFunctionSummary], new: &[MirFunctionSummary]) -> bool {
    if old.len() != new.len() {
        return false;
    }
    for (a, b) in old.iter().zip(new.iter()) {
        if a.block_count != b.block_count
            || a.instruction_count != b.instruction_count
            || a.has_call != b.has_call
            || a.has_return != b.has_return
        {
            return false;
        }
    }
    true
}

fn normalize_ir(ir: &str) -> String {
    ir.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("source_filename"))
        .map(|l| {
            l.replace("old_module", "__MODULE__")
                .replace("arena_module", "__MODULE__")
                .replace("test_module", "__MODULE__")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ── Display ───────────────────────────────────────────────────

impl ComparisonReport {
    pub fn print_report(&self) {
        println!();
        println!("╔══════════════════════════════════════════╗");
        println!("║     Regression Harness — Comparison      ║");
        println!("╚══════════════════════════════════════════╝");
        println!();
        println!("Source ({} chars):", self.source.len());
        for line in self.source.lines().take(10) {
            println!("  │ {}", line);
        }
        if self.source.lines().count() > 10 {
            println!("  │ ... ({} more lines)", self.source.lines().count() - 10);
        }
        println!();

        for section in &self.sections {
            let status = if section.matched { "✅" } else { "❌" };
            println!("{} {}:", status, section.label);
            println!("   Old: {}", section.old_value);
            println!("   New: {}", section.new_value);
            for detail in &section.details {
                println!("{}", detail);
            }
            println!();
        }

        if self.overall_match {
            println!("✅ ALL SECTIONS MATCH");
        } else {
            println!("❌ DIFFERENCES FOUND:");
            for d in &self.diffs {
                println!("   • {}", d);
            }
        }
        println!();
    }
}

// ── Test Harness ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_printed_section_mismatch_fails_the_overall_verdict() {
        let sections = vec![
            ComparisonSection {
                label: "Parser".to_string(),
                matched: true,
                old_value: "same".to_string(),
                new_value: "same".to_string(),
                details: vec![],
            },
            ComparisonSection {
                label: "Declarations".to_string(),
                matched: true,
                old_value: "same".to_string(),
                new_value: "same".to_string(),
                details: vec![],
            },
            ComparisonSection {
                label: "Semantic".to_string(),
                matched: true,
                old_value: "same".to_string(),
                new_value: "same".to_string(),
                details: vec![],
            },
            ComparisonSection {
                label: "MIR".to_string(),
                matched: false,
                old_value: "3 blocks".to_string(),
                new_value: "2 blocks".to_string(),
                details: vec!["injected MIR drift".to_string()],
            },
            ComparisonSection {
                label: "LLVM IR".to_string(),
                matched: false,
                old_value: "old".to_string(),
                new_value: "new".to_string(),
                details: vec![],
            },
        ];

        assert!(!all_sections_match(&sections));
        assert!(!all_sections_match(&[]));
    }

    /// Run comparison and print report even on success for visibility
    fn check_report(source: &str) -> ComparisonReport {
        let report = compare_pipelines(source);
        if !report.overall_match {
            report.print_report();
        }
        report
    }

    #[test]
    fn test_compare_empty_function() {
        let r = check_report("دالة foo() { }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched,
            "Parser should match"
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched,
            "Declarations should match"
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched,
            "Semantic should match"
        );
        eprintln!(
            "Empty function: AST old={} new={}, MIR old={} new={}",
            r.sections
                .iter()
                .find(|s| s.label == "AST")
                .unwrap()
                .old_value,
            r.sections
                .iter()
                .find(|s| s.label == "AST")
                .unwrap()
                .new_value,
            r.sections
                .iter()
                .find(|s| s.label == "MIR")
                .unwrap()
                .old_value,
            r.sections
                .iter()
                .find(|s| s.label == "MIR")
                .unwrap()
                .new_value,
        );
    }

    #[test]
    fn test_compare_let_number() {
        let r = check_report("دالة foo() { متغير س = 42; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_binary_add() {
        let r = check_report("دالة foo() { متغير س = 1 + 2; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_if_else() {
        let r = check_report(
            "دالة foo() { متغير س = 10; إذا (س > 5) { متغير ص = 1; } وإلا { متغير ص = 2; } }",
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_return() {
        let r = check_report("دالة foo() -> عدد { أعد 42; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_for_loop() {
        let r = check_report("دالة foo() { لكل س من 1 إلى 5 { متغير ص = س; } }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_struct_literal() {
        let r = check_report(
            "هيكل نقطة { س: عدد, ص: عدد, } دالة foo() { متغير ن = نقطة { س: 1, ص: 2 }; }",
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_field_access() {
        let r = check_report("هيكل نقطة { س: عدد, ص: عدد, } دالة foo() { متغير ن = نقطة { س: 1, ص: 2 }; متغير س = ن.س; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_not_prefix() {
        let r = check_report("دالة foo() { متغير س = !1; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_multiple_functions() {
        let r = check_report("دالة foo() { } دالة bar() { }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_complex_expression() {
        let r = check_report("دالة foo() { متغير س = 1 + 2 * 3 - 4 / 5; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_informational() {
        // Run a comprehensive example and print report for visibility
        let source = "\
دالة foo() {
    متغير س = 42;
    متغير ص = س + 1;
    إذا (ص > 10) {
        أعد ص;
    }
    أعد 0;
}";
        let r = compare_pipelines(source);
        r.print_report();
        // Just check parser and declarations match
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_impl_method() {
        let r = check_report("هيكل نقطة {} دالة نقطة#احسب() {}");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_method_call() {
        let r = check_report("هيكل نقطة { س: عدد, } دالة نقطة#احسب(ذات) {} دالة foo() { متغير ن = نقطة { س: 1 }; ن.احسب(); }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_trait_impl() {
        let r = check_report("سمة قابل_للطباعة { دالة اطبع(ذات); } هيكل نقطة {} تطبيق قابل_للطباعة لـ نقطة { دالة اطبع(ذات) {} }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_implicit_main() {
        let r = check_report("متغير س = 42; متغير ص = س + 1;");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }

    #[test]
    fn test_compare_method_return_type() {
        let r =
            check_report("هيكل نقطة { س: عدد, } دالة نقطة#جديد() -> نقطة { أعد نقطة { س: 0 }; }");
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Parser")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Declarations")
                .unwrap()
                .matched
        );
        assert!(
            r.sections
                .iter()
                .find(|s| s.label == "Semantic")
                .unwrap()
                .matched
        );
    }
}
