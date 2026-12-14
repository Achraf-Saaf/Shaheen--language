//! # Cross-Pipeline Certification Module
//!
//! Certifies that Old and Arena pipelines produce equivalent output
//! across 4 stages: Parser → Semantic → MIR → LLVM → Runtime.
//!
//! ج: E1 — Cross-Pipeline Certification
//!
//! # Migration status (Compatibility Mode)
//!
//! The "Old" (legacy) pipeline is DEPRECATED and maintained only as the
//! cross-pipeline certification reference during the migration to Arena.
//! Per the plan, the legacy path is frozen (maintenance-only) and will be
//! removed once Arena can compile `compiler/combined_self_host.sha`
//! in-process (it currently reports 449 semantic errors on that source).
//! After removal, differential certification at Level 7 relies on the
//! deterministic-bootstrap gate (byte-identical self-host artifacts) rather
//! than on two in-process pipelines. See `legacy_pipeline_reference.md`.

use crate::arena_to_mir::ArenaToMir;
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

// ── Stage Enum ───────────────────────────────────────────

/// مراحل الترجمة — بالترتيب من الأعلى إلى الأسفل
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Parser,
    Semantic,
    MIR,
    LLVM,
    Runtime,
}

impl Stage {
    pub fn label(&self) -> &'static str {
        match self {
            Stage::Parser => "Parser",
            Stage::Semantic => "Semantic",
            Stage::MIR => "MIR",
            Stage::LLVM => "LLVM",
            Stage::Runtime => "Runtime",
        }
    }

    /// أول مرحلة تختلف — يُحدد مكان الخلل
    pub fn lower_stage(&self) -> Option<Stage> {
        match self {
            Stage::Parser => Some(Stage::Semantic),
            Stage::Semantic => Some(Stage::MIR),
            Stage::MIR => Some(Stage::LLVM),
            Stage::LLVM => Some(Stage::Runtime),
            Stage::Runtime => None,
        }
    }
}

// ── Stage Results ────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct StageDiff {
    pub stage: Stage,
    pub description: String,
    pub old_value: String,
    pub new_value: String,
}

#[derive(Debug, Clone)]
pub struct StageResult {
    pub stage: Stage,
    pub matched: bool,
    pub diffs: Vec<StageDiff>,
}

#[derive(Debug, Clone)]
pub struct CertificationReport {
    pub source: String,
    pub source_name: String,
    pub stages: Vec<StageResult>,
    pub overall: bool,
    /// Critical match: Parser + Semantic only (required for CI)
    pub critical_match: bool,
    /// تحديد الطبقة: أول مرحلة تختلف تُشخص مكان الخلل
    pub layer_localization: Option<(Stage, String)>,
}

impl CertificationReport {
    /// Print human-readable report
    pub fn print(&self) {
        println!();
        println!("╔══════════════════════════════════════════════════╗");
        println!("║     Cross-Pipeline Certification Report          ║");
        println!("╚══════════════════════════════════════════════════╝");
        println!();
        println!(
            " Source: {} ({} chars)",
            self.source_name,
            self.source.len()
        );
        println!();

        for sr in &self.stages {
            let icon = if sr.matched { "✔" } else { "✘" };
            println!(" {} {}:", icon, sr.stage.label());
            for d in &sr.diffs {
                println!("    • {}", d.description);
            }
        }
        println!();

        if self.overall {
            println!(" ✔ ALL STAGES MATCH — Certification PASSED");
        } else {
            println!(" ✘ CERTIFICATION FAILED");
            if let Some((stage, reason)) = &self.layer_localization {
                println!(
                    "    Layer Localization: Problem detected at {}",
                    stage.label()
                );
                println!("    Reason: {}", reason);
            }
        }
        println!();
    }

    /// Return JSON-like status string
    pub fn status_string(&self) -> String {
        if self.overall {
            "PASS".to_string()
        } else {
            "FAIL".to_string()
        }
    }
}

// ── MIR Normalizer ───────────────────────────────────────

/// Normalize MIR for comparison: renumber block IDs and local IDs
pub fn normalize_mir(functions: &[MirFunction]) -> Vec<MirFunction> {
    functions
        .iter()
        .map(|f| {
            let mut normalized = f.clone();

            // Renumber blocks: maintain a mapping from old ID → new sequential ID
            let mut block_map: HashMap<usize, usize> = HashMap::new();
            let mut new_blocks = Vec::with_capacity(f.blocks.len());

            // Sort blocks by their original order
            let mut sorted_blocks: Vec<_> = f.blocks.iter().enumerate().collect();
            sorted_blocks.sort_by_key(|(i, _)| *i);

            for (new_id, (_, _block)) in sorted_blocks.iter().enumerate() {
                block_map.insert(_block.id, new_id);
                let mut b = (*_block).clone();
                b.id = new_id;
                new_blocks.push(b);
            }

            normalized.blocks = new_blocks;
            normalized.entry = block_map.get(&f.entry).copied().unwrap_or(0);
            normalized.return_block = f.return_block.and_then(|r| block_map.get(&r).copied());

            // Renumber block references in terminators
            for block in &mut normalized.blocks {
                match &mut block.terminator {
                    crate::mir::Terminator::Goto(target) => {
                        if let Some(&new_target) = block_map.get(target) {
                            *target = new_target;
                        }
                    }
                    crate::mir::Terminator::SwitchInt {
                        targets, otherwise, ..
                    } => {
                        for (_, target) in targets.iter_mut() {
                            if let Some(&new_target) = block_map.get(target) {
                                *target = new_target;
                            }
                        }
                        if let Some(&new_otherwise) = block_map.get(otherwise) {
                            *otherwise = new_otherwise;
                        }
                    }
                    crate::mir::Terminator::Call {
                        destination,
                        target,
                        unwind,
                        ..
                    } => {
                        if let Some((_, ref mut place_block)) = destination {
                            if let Some(&new_t) = block_map.get(place_block) {
                                *place_block = new_t;
                            }
                        }
                        if let Some(&new_target) = block_map.get(target) {
                            *target = new_target;
                        }
                        if let Some(&new_unwind) = block_map.get(unwind) {
                            *unwind = new_unwind;
                        }
                    }
                    crate::mir::Terminator::DropAndContinue(_, target) => {
                        if let Some(&new_t) = block_map.get(target) {
                            *target = new_t;
                        }
                    }
                    crate::mir::Terminator::Throw {
                        catch_block,
                        cleanup_block,
                        ..
                    } => {
                        if let Some(&new_c) = block_map.get(catch_block) {
                            *catch_block = new_c;
                        }
                        if let Some(&new_cl) = block_map.get(cleanup_block) {
                            *cleanup_block = new_cl;
                        }
                    }
                    crate::mir::Terminator::Yield { resume, drop, .. } => {
                        if let Some(&new_r) = block_map.get(resume) {
                            *resume = new_r;
                        }
                        if let Some(drop_target) = drop {
                            if let Some(&new_d) = block_map.get(drop_target) {
                                *drop_target = new_d;
                            }
                        }
                    }
                    crate::mir::Terminator::InlineAsm { target, unwind, .. } => {
                        if let Some(&new_t) = block_map.get(target) {
                            *target = new_t;
                        }
                        if let Some(unwind_target) = unwind {
                            if let Some(&new_u) = block_map.get(unwind_target) {
                                *unwind_target = new_u;
                            }
                        }
                    }
                    crate::mir::Terminator::CoroutineDrop {
                        continue_target,
                        unwind_target,
                    } => {
                        if let Some(&new_c) = block_map.get(continue_target) {
                            *continue_target = new_c;
                        }
                        if let Some(unwind_t) = unwind_target {
                            if let Some(&new_u) = block_map.get(unwind_t) {
                                *unwind_t = new_u;
                            }
                        }
                    }
                    crate::mir::Terminator::Break { target }
                    | crate::mir::Terminator::Continue { target } => {
                        if let Some(&new_t) = block_map.get(target) {
                            *target = new_t;
                        }
                    }
                    crate::mir::Terminator::TailCall { .. }
                    | crate::mir::Terminator::Return { .. }
                    | crate::mir::Terminator::Unreachable => {}
                }
            }

            normalized
        })
        .collect()
}

// ── LLVM IR Canonicalizer ────────────────────────────────

/// Canonicalize LLVM IR for comparison — per E0 contract
pub fn canonicalize_llvm_ir(ir: &str) -> String {
    let mut result = String::new();
    let mut ssa_counter = 0usize;
    let mut block_counter = 0usize;
    let mut ssa_map: HashMap<String, String> = HashMap::new();
    let mut block_map: HashMap<String, String> = HashMap::new();

    for line in ir.lines() {
        let trimmed = line.trim();

        // Skip empty lines and comments
        if trimmed.is_empty() || trimmed.starts_with(';') {
            continue;
        }

        // Skip source_filename
        if trimmed.starts_with("source_filename") {
            continue;
        }

        // Skip metadata definitions (!<number> = ...)
        if trimmed.starts_with('!') && trimmed.contains('=') {
            continue;
        }

        // Skip attribute groups (#<number> = ...)
        if trimmed.starts_with('#') && trimmed.contains('=') {
            continue;
        }

        // Skip dso_local
        let processed = trimmed.replace("dso_local ", "");

        // Remove align <number>
        let processed = remove_align(&processed);

        // Remove nuw/nsw/exact flags
        let processed = remove_optional_flags(&processed);

        // Check if this is a block label line (ends with ':' and is not an instruction)
        let output_line = if let Some(label_name) = extract_block_label(&processed) {
            let new_label = format!("bb{}", block_counter);
            block_map.insert(label_name.to_string(), new_label.clone());
            block_counter += 1;
            format!("{}:", new_label)
        } else {
            // Normalize SSA value references
            normalize_ssa_line(&processed, &mut ssa_counter, &mut ssa_map, &block_map)
        };

        result.push_str(&output_line);
        result.push('\n');
    }

    // Sort global declarations for deterministic comparison
    result = sort_globals(&result);

    result
}

fn remove_align(s: &str) -> String {
    // Remove align <number> patterns
    let re = regex_lite::Regex::new(r"\balign \d+\b");
    re.replace_all(s, "").to_string()
}

fn remove_optional_flags(s: &str) -> String {
    let mut s = s.to_string();
    for flag in &[
        "nuw",
        "nsw",
        "exact",
        "inbounds",
        "uwtable",
        "nobuiltin",
        "noundef",
        "nonnull",
        "readnone",
        "readonly",
        "writeonly",
        "argmemonly",
        "nounwind",
        "willreturn",
        "mustprogress",
        "noinline",
        "alwaysinline",
        "optnone",
        "optsize",
        "minsize",
        "noreturn",
        "returns_twice",
        "safestack",
        "sanitize_address",
        "sanitize_memory",
        "sanitize_thread",
    ] {
        // Match whole word
        let pattern = format!(r"\b{}\b", flag);
        let re = regex_lite::Regex::new(&pattern);
        s = re.replace_all(&s, "").to_string();
    }
    s
}

fn extract_block_label<'a>(line: &'a str) -> Option<&'a str> {
    // Block labels end with ':' and don't contain '=' or '('
    if line.ends_with(':') && !line.contains('=') && !line.contains('(') {
        let label = line.trim_end_matches(':');
        if !label.is_empty() && !label.starts_with('!') && !label.starts_with('#') {
            return Some(label);
        }
    }
    None
}

fn normalize_ssa_line(
    line: &str,
    ssa_counter: &mut usize,
    ssa_map: &mut HashMap<String, String>,
    block_map: &HashMap<String, String>,
) -> String {
    // Handle SSA value definitions: %<name> = ...
    // Also rename %<name> references in operands
    let mut result = String::new();
    let mut i = 0;
    let chars: Vec<char> = line.chars().collect();

    while i < chars.len() {
        if chars[i] == '%' {
            i += 1;
            // Extract the SSA value name (alphanumeric + underscore)
            let mut name = String::new();
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || chars[i] == '_'
                    || chars[i] == '.'
                    || chars[i] == '-'
                    || chars[i] == '"')
            {
                name.push(chars[i]);
                i += 1;
            }
            if !name.is_empty() {
                // Check if it's a block label reference
                if let Some(new_block) = block_map.get(name.as_str()) {
                    result.push_str(&format!("%{}", new_block));
                } else {
                    // Check if we've seen this SSA name before
                    if !ssa_map.contains_key(&name) {
                        let new_name = format!("v{}", *ssa_counter);
                        ssa_map.insert(name.clone(), new_name);
                        *ssa_counter += 1;
                    }
                    result.push_str(&format!("%{}", ssa_map[&name]));
                }
            } else {
                result.push('%');
            }
        } else if chars[i] == '@' {
            // Global references: @name — keep as-is
            i += 1;
            let mut name = String::new();
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || chars[i] == '_'
                    || chars[i] == '.'
                    || chars[i] == '-')
            {
                name.push(chars[i]);
                i += 1;
            }
            result.push('@');
            result.push_str(&name);
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }

    result
}

fn sort_globals(ir: &str) -> String {
    let mut globals: Vec<String> = Vec::new();
    let mut non_globals: Vec<String> = Vec::new();
    let mut in_global_section = false;

    for line in ir.lines() {
        if line.starts_with('@') && line.contains('=') {
            globals.push(line.to_string());
            in_global_section = true;
        } else {
            if in_global_section && line.trim().is_empty() {
                // End of global section
                in_global_section = false;
            }
            non_globals.push(line.to_string());
        }
    }

    globals.sort();
    let mut result = String::new();
    for g in &globals {
        result.push_str(g);
        result.push('\n');
    }
    if !globals.is_empty() && !non_globals.is_empty() {
        result.push('\n');
    }
    for ng in &non_globals {
        result.push_str(ng);
        result.push('\n');
    }
    result
}

// ── Pipeline Runners ─────────────────────────────────────

/// Run old (legacy) pipeline and return structured data for comparison.
///
/// DEPRECATED (Compatibility Mode): the legacy pipeline is the current
/// authoritative implementation (default binary path, `crate::check`, tests,
/// self-host bootstrap). It is frozen and will be removed when Arena can
/// compile the self-host source in-process. Do not add features here; see
/// `legacy_pipeline_reference.md` for the migration plan.
pub fn run_old_pipeline(source: &str) -> OldPipelineOutput {
    let lexer = Lexer::new(source);
    let mut session = crate::compiler_session::CompilerSession::default();
    let file_id = crate::source_manager::FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors: Vec<String> = parser.errors().to_vec();

    let parser_ok = parser_errors.is_empty();

    let normalized = normalize_program(&program);

    let mut analyzer = SemanticAnalyzer::with_stdlib(String::new());
    analyzer.analyze(&normalized);
    let semantic_valid = analyzer.errors().is_empty();
    let semantic_errors: Vec<String> = analyzer
        .errors()
        .iter()
        .map(|e| format!("{:?}", e))
        .collect();

    // The arena that produces the MIR `TypeId`s is the only authority that can
    // read them back. It is created here, not inside the lowering branch, so
    // the backend below receives the SAME table the front end interned into —
    // handing it a fresh arena would resolve `TypeId(14)` against an unrelated
    // table (the M1-ABI-AUTHORITY ICE on `نتيجة<..>` returns).
    let mut semantic = crate::semantic_arena::SemanticArena::new();

    let (mir_functions, mut mir_errors) = if parser_ok && semantic_valid {
        let (fns, dc) = crate::ast_to_mir::generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut semantic,
        );
        let errs: Vec<String> = if !dc.is_empty() {
            dc.diagnostics().iter().map(|d| d.message.clone()).collect()
        } else {
            Vec::new()
        };
        (fns, errs)
    } else {
        (
            Vec::new(),
            vec!["Semantic errors, skipping MIR".to_string()],
        )
    };

    if mir_errors.is_empty() && !mir_functions.is_empty() {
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

    let mir_ok = mir_errors.is_empty();

    let (llvm_ir, llvm_ir_error) = if mir_ok && !mir_functions.is_empty() {
        // Pass the arena that interned the MIR `TypeId`s (see above), never a
        // fresh one: the backend resolves return types and local types through
        // it, and a foreign table turns a valid `TypeId` into a bogus one.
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

    OldPipelineOutput {
        parser_ok,
        parser_errors,
        semantic_valid,
        semantic_errors,
        mir_functions,
        mir_errors,
        llvm_ir,
        llvm_ir_error,
    }
}

/// Run arena pipeline and return structured data for comparison
pub fn run_arena_pipeline(source: &str) -> ArenaPipelineOutput {
    let lexer = Lexer::new(source);
    let mut session = crate::compiler_session::CompilerSession::default();
    let file_id = crate::source_manager::FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors: Vec<String> = parser.errors().to_vec();

    let parser_ok = parser_errors.is_empty();

    let normalized = if parser_ok {
        normalize_program(&program)
    } else {
        program
    };

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = if parser_ok {
        convert_program(&normalized, &mut pool, &mut spans)
    } else {
        (crate::intern::Arena::new(), crate::intern::NodeId(0))
    };

    let mut sema = SemanticArena::new();
    if parser_ok {
        sema.set_pool(pool);
        sema.analyze(&arena, root);
    }
    let semantic_valid = sema.valid;
    let semantic_errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

    let (mir_functions, mut mir_errors) = if parser_ok && semantic_valid {
        let mut a2m = ArenaToMir::new(&sema);
        let (fns, errs) = a2m.generate_mir(&arena, &sema, root);
        (fns, errs)
    } else {
        (
            Vec::new(),
            vec!["Semantic errors, skipping MIR".to_string()],
        )
    };

    if mir_errors.is_empty() && !mir_functions.is_empty() {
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

    let mir_ok = mir_errors.is_empty();

    let (llvm_ir, llvm_ir_error) = if mir_ok && !mir_functions.is_empty() {
        // Same rule as the legacy branch: the arena that analysed the program
        // owns the `TypeId` space the MIR refers to.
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

    ArenaPipelineOutput {
        parser_ok,
        parser_errors,
        semantic_valid,
        semantic_errors,
        mir_functions,
        mir_errors,
        llvm_ir,
        llvm_ir_error,
    }
}

// ── Pipeline Output Types ────────────────────────────────

pub struct OldPipelineOutput {
    pub parser_ok: bool,
    pub parser_errors: Vec<String>,
    pub semantic_valid: bool,
    pub semantic_errors: Vec<String>,
    pub mir_functions: Vec<MirFunction>,
    pub mir_errors: Vec<String>,
    pub llvm_ir: Option<String>,
    pub llvm_ir_error: Option<String>,
}

pub struct ArenaPipelineOutput {
    pub parser_ok: bool,
    pub parser_errors: Vec<String>,
    pub semantic_valid: bool,
    pub semantic_errors: Vec<String>,
    pub mir_functions: Vec<MirFunction>,
    pub mir_errors: Vec<String>,
    pub llvm_ir: Option<String>,
    pub llvm_ir_error: Option<String>,
}

// ── Certification Core ───────────────────────────────────

/// Certify that Old and Arena pipelines produce equivalent output for a source
pub fn certify_source(source: &str, name: &str) -> CertificationReport {
    let old = run_old_pipeline(source);
    let arena = run_arena_pipeline(source);
    let mut stages = Vec::new();

    // 1. Parser Stage
    let parser_result = compare_parser(&old, &arena);
    stages.push(parser_result);

    // 2. Semantic Stage
    let semantic_result = compare_semantic(&old, &arena);
    stages.push(semantic_result);

    // 3. MIR Stage
    let mir_result = compare_mir(&old, &arena);
    stages.push(mir_result);

    // 4. LLVM Stage
    let llvm_result = compare_llvm(&old, &arena);
    stages.push(llvm_result);

    // 5. Runtime Stage (structural check — actual execution requires binary)
    let runtime_result = compare_runtime(&old, &arena);
    stages.push(runtime_result);

    // Determine overall pass/fail
    let overall = stages.iter().all(|s| s.matched);

    // Critical match: only Parser + Semantic (MIR/LLVM/Runtime may differ during migration)
    let critical_match = stages
        .iter()
        .filter(|s| matches!(s.stage, Stage::Parser | Stage::Semantic))
        .all(|s| s.matched);

    // Layer localization
    let layer_localization = if !overall {
        // Find first failing stage
        stages.iter().find(|s| !s.matched).map(|first_fail| {
            let reason = if !first_fail.diffs.is_empty() {
                first_fail.diffs[0].description.clone()
            } else {
                format!("{} stage outputs differ", first_fail.stage.label())
            };
            (first_fail.stage, reason)
        })
    } else {
        None
    };

    CertificationReport {
        source: source.to_string(),
        source_name: name.to_string(),
        stages,
        overall,
        critical_match,
        layer_localization,
    }
}

// ── Per-Stage Comparators ────────────────────────────────

fn compare_parser(old: &OldPipelineOutput, arena: &ArenaPipelineOutput) -> StageResult {
    let mut diffs = Vec::new();

    if old.parser_ok != arena.parser_ok {
        diffs.push(StageDiff {
            stage: Stage::Parser,
            description: "Parser success/fail differs".to_string(),
            old_value: format!("ok={}", old.parser_ok),
            new_value: format!("ok={}", arena.parser_ok),
        });
    }

    if old.parser_errors != arena.parser_errors {
        // Compare error messages
        for (i, (o, a)) in old
            .parser_errors
            .iter()
            .zip(arena.parser_errors.iter())
            .enumerate()
        {
            if o != a {
                diffs.push(StageDiff {
                    stage: Stage::Parser,
                    description: format!("Parser error #{} differs", i),
                    old_value: o.clone(),
                    new_value: a.clone(),
                });
            }
        }
        if old.parser_errors.len() != arena.parser_errors.len() {
            diffs.push(StageDiff {
                stage: Stage::Parser,
                description: "Parser error count differs".to_string(),
                old_value: format!("{} errors", old.parser_errors.len()),
                new_value: format!("{} errors", arena.parser_errors.len()),
            });
        }
    }

    StageResult {
        stage: Stage::Parser,
        matched: diffs.is_empty(),
        diffs,
    }
}

fn compare_semantic(old: &OldPipelineOutput, arena: &ArenaPipelineOutput) -> StageResult {
    let mut diffs = Vec::new();

    if old.semantic_valid != arena.semantic_valid {
        diffs.push(StageDiff {
            stage: Stage::Semantic,
            description: "Semantic validity differs".to_string(),
            old_value: format!("valid={}", old.semantic_valid),
            new_value: format!("valid={}", arena.semantic_valid),
        });
    }

    if old.semantic_errors.len() != arena.semantic_errors.len() {
        diffs.push(StageDiff {
            stage: Stage::Semantic,
            description: "Semantic error count differs".to_string(),
            old_value: format!("{} errors", old.semantic_errors.len()),
            new_value: format!("{} errors", arena.semantic_errors.len()),
        });
    }

    // Compare error messages (order-independent)
    let mut old_sorted = old.semantic_errors.clone();
    let mut arena_sorted = arena.semantic_errors.clone();
    old_sorted.sort();
    arena_sorted.sort();
    if old_sorted != arena_sorted {
        diffs.push(StageDiff {
            stage: Stage::Semantic,
            description: "Semantic error messages differ".to_string(),
            old_value: format!("{:?}", old_sorted),
            new_value: format!("{:?}", arena_sorted),
        });
    }

    StageResult {
        stage: Stage::Semantic,
        matched: diffs.is_empty(),
        diffs,
    }
}

fn compare_mir(old: &OldPipelineOutput, arena: &ArenaPipelineOutput) -> StageResult {
    let mut diffs = Vec::new();

    // Compare MIR errors
    if old.mir_errors.len() != arena.mir_errors.len() {
        diffs.push(StageDiff {
            stage: Stage::MIR,
            description: "MIR error count differs".to_string(),
            old_value: format!("{} errors", old.mir_errors.len()),
            new_value: format!("{} errors", arena.mir_errors.len()),
        });
    }

    // Compare function count
    if old.mir_functions.len() != arena.mir_functions.len() {
        diffs.push(StageDiff {
            stage: Stage::MIR,
            description: "MIR function count differs".to_string(),
            old_value: format!("{} functions", old.mir_functions.len()),
            new_value: format!("{} functions", arena.mir_functions.len()),
        });
    }

    // Compare normalized MIR
    let old_norm = normalize_mir(&old.mir_functions);
    let arena_norm = normalize_mir(&arena.mir_functions);

    if old_norm.len() == arena_norm.len() {
        for (i, (old_f, arena_f)) in old_norm.iter().zip(arena_norm.iter()).enumerate() {
            if old_f.blocks.len() != arena_f.blocks.len() {
                diffs.push(StageDiff {
                    stage: Stage::MIR,
                    description: format!("Function #{}: block count differs", i),
                    old_value: format!("{} blocks", old_f.blocks.len()),
                    new_value: format!("{} blocks", arena_f.blocks.len()),
                });
            }
            if old_f.locals.len() != arena_f.locals.len() {
                diffs.push(StageDiff {
                    stage: Stage::MIR,
                    description: format!("Function #{}: local count differs", i),
                    old_value: format!("{} locals", old_f.locals.len()),
                    new_value: format!("{} locals", arena_f.locals.len()),
                });
            }
        }
    }

    StageResult {
        stage: Stage::MIR,
        matched: diffs.is_empty(),
        diffs,
    }
}

fn compare_llvm(old: &OldPipelineOutput, arena: &ArenaPipelineOutput) -> StageResult {
    let mut diffs = Vec::new();

    if old.llvm_ir_error.is_some() || arena.llvm_ir_error.is_some() {
        diffs.push(StageDiff {
            stage: Stage::LLVM,
            description: "Backend IR generation failed".to_string(),
            old_value: old
                .llvm_ir_error
                .clone()
                .unwrap_or_else(|| "ok".to_string()),
            new_value: arena
                .llvm_ir_error
                .clone()
                .unwrap_or_else(|| "ok".to_string()),
        });
        return StageResult {
            stage: Stage::LLVM,
            matched: false,
            diffs,
        };
    }

    match (&old.llvm_ir, &arena.llvm_ir) {
        (Some(old_ir), Some(arena_ir)) => {
            let old_canon = canonicalize_llvm_ir(old_ir);
            let arena_canon = canonicalize_llvm_ir(arena_ir);

            if old_canon != arena_canon {
                // Find first difference
                let old_lines: Vec<&str> = old_canon.lines().collect();
                let arena_lines: Vec<&str> = arena_canon.lines().collect();

                let max_lines = old_lines.len().max(arena_lines.len());
                let mut first_diff_line: Option<(usize, String, String)> = None;

                for i in 0..max_lines {
                    let have_old = i < old_lines.len();
                    let have_arena = i < arena_lines.len();
                    match (have_old, have_arena) {
                        (true, true) => {
                            if old_lines[i] != arena_lines[i] {
                                first_diff_line =
                                    Some((i, old_lines[i].to_string(), arena_lines[i].to_string()));
                                break;
                            }
                        }
                        (true, false) => {
                            first_diff_line =
                                Some((i, old_lines[i].to_string(), "<missing>".to_string()));
                            break;
                        }
                        (false, true) => {
                            first_diff_line =
                                Some((i, "<missing>".to_string(), arena_lines[i].to_string()));
                            break;
                        }
                        _ => {}
                    }
                }

                if let Some((line, o, a)) = first_diff_line {
                    diffs.push(StageDiff {
                        stage: Stage::LLVM,
                        description: format!("LLVM IR differs at line {}", line + 1),
                        old_value: o,
                        new_value: a,
                    });
                } else {
                    diffs.push(StageDiff {
                        stage: Stage::LLVM,
                        description: "LLVM IR differs structurally".to_string(),
                        old_value: format!("{} chars", old_ir.len()),
                        new_value: format!("{} chars", arena_ir.len()),
                    });
                }
            }
        }
        (Some(_), None) => {
            diffs.push(StageDiff {
                stage: Stage::LLVM,
                description: "Old pipeline produces LLVM IR but Arena does not".to_string(),
                old_value: "Some".to_string(),
                new_value: "None".to_string(),
            });
        }
        (None, Some(_)) => {
            diffs.push(StageDiff {
                stage: Stage::LLVM,
                description: "Arena pipeline produces LLVM IR but Old does not".to_string(),
                old_value: "None".to_string(),
                new_value: "Some".to_string(),
            });
        }
        (None, None) => {} // Both produce no IR — OK
    }

    StageResult {
        stage: Stage::LLVM,
        matched: diffs.is_empty(),
        diffs,
    }
}

fn compare_runtime(old: &OldPipelineOutput, arena: &ArenaPipelineOutput) -> StageResult {
    let mut diffs = Vec::new();

    // Runtime comparison is structural: check if both produce runnable output
    let old_runnable = old.llvm_ir.is_some();
    let arena_runnable = arena.llvm_ir.is_some();

    if old_runnable != arena_runnable {
        diffs.push(StageDiff {
            stage: Stage::Runtime,
            description: "Runnable output availability differs".to_string(),
            old_value: format!("runnable={}", old_runnable),
            new_value: format!("runnable={}", arena_runnable),
        });
    }

    // Note: actual execution (stdout/stderr/exit code) comparison
    // requires compiling to binary — done in higher-level tests
    if !diffs.is_empty() {
        diffs.push(StageDiff {
            stage: Stage::Runtime,
            description: "Structural runtime comparison only — binary execution required for full verification".to_string(),
            old_value: String::new(),
            new_value: String::new(),
        });
    }

    StageResult {
        stage: Stage::Runtime,
        matched: diffs.is_empty(),
        diffs,
    }
}

// ── Certification Suite ──────────────────────────────────

/// A suite of certification tests — can be used to certify a corpus
pub struct CertificationSuite {
    pub reports: Vec<CertificationReport>,
}

impl CertificationSuite {
    pub fn new() -> Self {
        CertificationSuite {
            reports: Vec::new(),
        }
    }

    pub fn certify(&mut self, source: &str, name: &str) -> &CertificationReport {
        let report = certify_source(source, name);
        self.reports.push(report);
        self.reports.last().unwrap()
    }

    pub fn summary(&self) -> String {
        let total = self.reports.len();
        let passed = self.reports.iter().filter(|r| r.overall).count();
        let failed = total - passed;

        let mut output = String::new();
        output.push_str(&format!(
            "\n Certification Suite Summary — {} programs\n",
            total
        ));
        output.push_str(&format!("   ✔ Passed: {}\n", passed));
        output.push_str(&format!("   ✘ Failed: {}\n", failed));

        if failed > 0 {
            output.push_str("\n   Failed programs:\n");
            for r in &self.reports {
                if !r.overall {
                    let stage = r
                        .layer_localization
                        .as_ref()
                        .map(|(s, _)| s.label())
                        .unwrap_or("Unknown");
                    output.push_str(&format!("     ✘ {} — failed at {}\n", r.source_name, stage));
                }
            }
        }

        output
    }

    pub fn total_passed(&self) -> usize {
        self.reports.iter().filter(|r| r.overall).count()
    }

    pub fn total_failed(&self) -> usize {
        self.reports.iter().filter(|r| !r.overall).count()
    }
}

// ── Simple regex-like helper (no dependency) ─────────────

mod regex_lite {
    pub struct Regex {
        pattern: String,
    }

    impl Regex {
        pub fn new(pattern: &str) -> Self {
            Regex {
                pattern: pattern.to_string(),
            }
        }

        pub fn replace_all(&self, text: &str, replacement: &str) -> String {
            let mut result = String::new();
            let mut i = 0;
            let chars: Vec<char> = text.chars().collect();

            while i < chars.len() {
                if self.match_at(text, i) {
                    result.push_str(replacement);
                    i += self.pattern.len();
                    // Skip extra whitespace
                    while i < chars.len() && chars[i] == ' ' {
                        i += 1;
                    }
                } else {
                    result.push(chars[i]);
                    i += 1;
                }
            }

            result
        }

        fn match_at(&self, text: &str, pos: usize) -> bool {
            // Simple literal matching with \b word boundary support
            let chars: Vec<char> = text.chars().collect();
            let pattern_chars: Vec<char> = self.pattern.chars().collect();
            let mut pi = 0;

            if pos >= chars.len() {
                return false;
            }

            // Handle leading \b
            if pattern_chars.get(0) == Some(&'\\') && pattern_chars.get(1) == Some(&'b') {
                pi = 2;
                // At start or after non-alphanumeric
                if pos > 0 && (chars[pos - 1].is_alphanumeric() || chars[pos - 1] == '_') {
                    return false;
                }
            }

            let mut ci = pos;

            while pi < pattern_chars.len() && ci < chars.len() {
                if pattern_chars.get(pi) == Some(&'\\') && pattern_chars.get(pi + 1) == Some(&'b') {
                    pi += 2;
                    // Trailing \b: at end or before non-alphanumeric
                    if ci < chars.len() && (chars[ci].is_alphanumeric() || chars[ci] == '_') {
                        return false;
                    }
                    continue;
                }
                if pattern_chars[pi] == chars[ci] {
                    pi += 1;
                    ci += 1;
                } else {
                    return false;
                }
            }

            // Check trailing \b was satisfied
            while pi < pattern_chars.len() {
                if pattern_chars.get(pi) == Some(&'\\') && pattern_chars.get(pi + 1) == Some(&'b') {
                    if ci < chars.len() && (chars[ci].is_alphanumeric() || chars[ci] == '_') {
                        return false;
                    }
                    pi += 2;
                } else {
                    break;
                }
            }

            pi >= pattern_chars.len()
        }
    }
}
