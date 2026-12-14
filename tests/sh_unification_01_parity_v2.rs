//! SH-UNIFICATION-01-PARITY-V2
//! Independent expected-contract differential harness.
//! This first slice measures parser + semantic verdicts only; it does not
//! claim MIR, ownership, Drop, backend, or runtime parity.
use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parity_observable::{
    canonical_function_complete_v2, canonical_function_v2, canonical_local_types,
    canonical_ownership_v2, canonical_type, CanonicalMirIds,
};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::{ArenaTypeKind, SemanticArena, TypeId};
use shahin::source_manager::FileId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expected {
    Accept,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Classification {
    Equivalent,
    LegacyDefect,
    ArenaDefect,
    SharedParserDefect,
    UnresolvedDivergence,
}

#[derive(Debug)]
struct Observation {
    parse_errors: Vec<String>,
    legacy_errors: Vec<String>,
    arena_errors: Vec<String>,
    arena_valid: bool,
}

impl Observation {
    fn legacy_accepts(&self) -> bool {
        self.parse_errors.is_empty() && self.legacy_errors.is_empty()
    }

    fn arena_accepts(&self) -> bool {
        self.parse_errors.is_empty() && self.arena_valid && self.arena_errors.is_empty()
    }

    fn classify(&self, expected: Expected) -> Classification {
        if !self.parse_errors.is_empty() {
            return Classification::SharedParserDefect;
        }
        let expected_accept = expected == Expected::Accept;
        let legacy_matches = self.legacy_accepts() == expected_accept;
        let arena_matches = self.arena_accepts() == expected_accept;
        match (legacy_matches, arena_matches) {
            (true, true) => Classification::Equivalent,
            (false, true) => Classification::LegacyDefect,
            (true, false) => Classification::ArenaDefect,
            (false, false) => Classification::UnresolvedDivergence,
        }
    }
}

fn observe(source: &str) -> Observation {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let parse_errors = parser.errors().to_vec();
    let normalized = normalize_program(&program);

    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalized);
    let legacy_errors = legacy.errors();

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (nodes, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut arena = SemanticArena::new();
    arena.set_pool(pool);
    arena.analyze(&nodes, root);
    let arena_errors = arena
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();

    Observation {
        parse_errors,
        legacy_errors,
        arena_errors,
        arena_valid: arena.valid,
    }
}

#[test]
fn parity_v2_independent_contract_accepts_simple_program() {
    let source = "متغير س = 5";
    let observed = observe(source);
    assert_eq!(
        observed.classify(Expected::Accept),
        Classification::Equivalent,
        "valid baseline diverged: {observed:?}"
    );
}

#[test]
fn parity_v2_independent_contract_rejects_assignment_type_mismatch() {
    let source = "متغير س: عدد = \"نص\"";
    let observed = observe(source);
    assert_eq!(
        observed.classify(Expected::Reject),
        Classification::Equivalent,
        "type mismatch contract diverged: {observed:?}"
    );
}

#[test]
fn parity_v2_known_alias_case_is_attributed_to_legacy_not_hidden() {
    // The language contract accepts the documented numeric alias `عدد64`. This
    // cell used to pin the measured LegacyDefect (Legacy rejected, Arena
    // accepted) so the divergence stayed visible.
    //
    // #172 restatement (2026-11-09, AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01):
    // the coercion-table repair closed the defect — Legacy now accepts the
    // alias with no diagnostics — so the cell asserts the contract state (both
    // routes accept) instead of the defect it was created to name. The test
    // name is kept so the red-name ledger stays comparable across runs.
    let source = "متغير س: عدد64 = 42;";
    let observed = observe(source);
    assert_eq!(
        observed.classify(Expected::Accept),
        Classification::Equivalent,
        "the alias divergence must stay closed; inspect both observations: {observed:?}"
    );
    assert!(
        observed.legacy_errors.is_empty(),
        "Legacy must accept the contract-valid alias, got: {:?}",
        observed.legacy_errors
    );
    assert!(
        observed.arena_valid && observed.arena_errors.is_empty(),
        "Arena must continue accepting the contract-valid alias"
    );
}

#[derive(Debug, PartialEq, Eq)]
struct MirShape {
    function: Option<String>,
    parameters: usize,
    local_names: Vec<Option<String>>,
    block_instruction_counts: Vec<usize>,
    instruction_kinds: Vec<Vec<String>>,
    terminator_kinds: Vec<String>,
    borrow_records: usize,
    move_records: usize,
    drop_records: usize,
}

fn mir_shapes(functions: &[shahin::mir::MirFunction]) -> Vec<MirShape> {
    functions
        .iter()
        .map(|function| MirShape {
            function: function.name.clone(),
            parameters: function.param_count,
            local_names: function
                .locals
                .iter()
                .map(|local| local.name.clone())
                .collect(),
            block_instruction_counts: function
                .blocks
                .iter()
                .map(|block| block.instructions.len())
                .collect(),
            instruction_kinds: function
                .blocks
                .iter()
                .map(|block| {
                    block
                        .instructions
                        .iter()
                        .map(|instruction| {
                            let debug = format!("{:?}", instruction);
                            debug
                                .split(['(', '{'])
                                .next()
                                .unwrap_or(&debug)
                                .trim()
                                .to_string()
                        })
                        .collect()
                })
                .collect(),
            terminator_kinds: function
                .blocks
                .iter()
                .map(|block| {
                    let debug = format!("{:?}", block.terminator);
                    debug.split(['(', '{']).next().unwrap_or(&debug).to_string()
                })
                .collect(),
            borrow_records: function.borrows.len(),
            move_records: function.move_records.len(),
            drop_records: function.drop_records.len(),
        })
        .collect()
}

#[test]
fn parity_v2_mir_observation_captures_semantic_shape_without_claiming_equivalence() {
    // Certification's two runners preserve their own semantic tables and
    // lowerers. This test records independent MIR observables; it deliberately
    // does not equate equal counts with semantic MIR equivalence.
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let legacy = shahin::certification::run_old_pipeline(source);
    let arena = shahin::certification::run_arena_pipeline(source);

    assert!(
        legacy.parser_ok && arena.parser_ok,
        "shared parser must accept the MIR baseline: legacy={:?}, arena={:?}",
        legacy.parser_errors,
        arena.parser_errors
    );
    assert!(
        legacy.semantic_valid && arena.semantic_valid,
        "semantic baseline must be valid before MIR comparison: legacy={:?}, arena={:?}",
        legacy.semantic_errors,
        arena.semantic_errors
    );
    assert!(
        legacy.mir_errors.is_empty(),
        "legacy MIR production failed: {:?}",
        legacy.mir_errors
    );
    assert!(
        arena.mir_errors.is_empty(),
        "Arena MIR production failed: {:?}",
        arena.mir_errors
    );

    let legacy_shape = mir_shapes(&legacy.mir_functions);
    let arena_shape = mir_shapes(&arena.mir_functions);
    assert!(
        !legacy_shape.is_empty() && !arena_shape.is_empty(),
        "both lowerers must produce MIR; legacy={legacy_shape:?}, arena={arena_shape:?}"
    );
    eprintln!("[PARITY-V2][MIR] legacy={legacy_shape:?}");
    eprintln!("[PARITY-V2][MIR] arena={arena_shape:?}");

    // Pin the observed divergence so a future change cannot silently erase
    // the evidence without a deliberate contract review.
    //
    // Contract review (2026-12-14): Legacy used to emit
    // `Assign, StorageDead(2), StorageDead(1), StorageDead(0), StorageDead(2)`.
    // Two of those rows were defects, now fixed at the producer: function
    // parameters (0,1) are live from entry in MIR and must not be
    // StorageDead'd, and the return temporary (2) was ended twice in the same
    // block. Legacy now ends the temporary's storage once. The cross-pipeline
    // divergence itself is PRESERVED (Legacy has one lifecycle marker, Arena
    // has none), so this test still "captures semantic shape without claiming
    // equivalence".
    assert_ne!(
        legacy_shape, arena_shape,
        "the current baseline divergence was unexpectedly removed; review and update this pin"
    );
    assert_eq!(
        legacy_shape[0].instruction_kinds[0],
        vec!["Assign", "StorageDead"]
    );
    assert_eq!(arena_shape[0].instruction_kinds[0], vec!["Assign"]);
    // AO-ARENA-FN-NAME-UNSANITIZED-01 (#18) closed: the Arena lowerer now emits
    // the SAME sanitized function symbol as Legacy (NameSanitizer::sanitize), so
    // the two producers no longer diverge on function spelling. This axis was a
    // defect-pin (Arena left the raw Arabic name while Legacy sanitized); it is
    // restated to the corrected contract — equal spellings — via a deliberate
    // contract review, exactly as the alias-defect pin above was restated when
    // its defect closed. The overall shape divergence (assert_ne on the full
    // MirShape above) is PRESERVED: the instruction axis still differs (Legacy
    // one canonical StorageDead vs Arena none), so this test still "captures
    // semantic shape without claiming equivalence". Test name kept for
    // red-name ledger parity.
    assert_eq!(
        legacy_shape[0].function, arena_shape[0].function,
        "after #18 both MIR producers must emit the same sanitized function symbol"
    );
}

/// Full MIR debug evidence is intentionally used only for same-pipeline
/// mutation-sensitivity checks. It is NOT a cross-pipeline canonical form:
/// LocalId, BlockId, TypeId, FactId and DropId belong to pipeline-local
/// identity spaces and must be mapped/resolved before cross-run comparison.
fn raw_mir_evidence(function: &shahin::mir::MirFunction) -> String {
    format!("{function:#?}")
}

#[test]
fn parity_v2_mir_evidence_detects_operand_semantics_mutation() {
    use shahin::mir::{BinaryOp, Instruction, Rvalue};

    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let output = shahin::certification::run_arena_pipeline(source);
    assert!(output.parser_ok && output.semantic_valid && output.mir_errors.is_empty());

    let original = output
        .mir_functions
        .first()
        .expect("Arena must produce the arithmetic MIR fixture");
    let before = raw_mir_evidence(original);
    let mut mutated = original.clone();
    let mut changed = false;

    'blocks: for block in &mut mutated.blocks {
        for instruction in &mut block.instructions {
            if let Instruction::Assign(_, Rvalue::BinaryOp(_, op, _, _)) = instruction {
                assert_eq!(*op, BinaryOp::Add, "fixture must begin with addition");
                *op = BinaryOp::Sub;
                changed = true;
                break 'blocks;
            }
        }
    }

    assert!(
        changed,
        "fixture must expose a BinaryOp assignment to mutate"
    );
    let after = raw_mir_evidence(&mutated);
    assert_ne!(
        before, after,
        "full MIR evidence must change when Add is mutated to Sub"
    );
}

/// Rebuild the exact Legacy MIR-producing sequence from
/// certification::run_old_pipeline while retaining the SemanticArena that owns
/// every CompilerTypeId referenced by the resulting MIR.
fn capture_legacy_mir_with_types(source: &str) -> (Vec<shahin::mir::MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "Legacy type-capture fixture must parse: {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);

    let mut analyzer = SemanticAnalyzer::with_stdlib(String::new());
    analyzer.analyze(&normalized);
    assert!(
        analyzer.errors().is_empty(),
        "Legacy type-capture fixture must pass semantic analysis: {:?}",
        analyzer.errors()
    );

    let mut semantic = SemanticArena::new();
    let (functions, diagnostics) = shahin::ast_to_mir::generate_mir_from_program(
        &[&normalized],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut semantic,
    );
    assert!(
        diagnostics.is_empty(),
        "Legacy MIR lowering diagnostics: {:?}",
        diagnostics.diagnostics()
    );
    assert_mir_valid(&functions, "Legacy");
    (functions, semantic)
}

/// Rebuild the exact Arena MIR-producing sequence from
/// certification::run_arena_pipeline while retaining its analyzed SemanticArena.
fn capture_arena_mir_with_types(source: &str) -> (Vec<shahin::mir::MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "Arena type-capture fixture must parse: {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut semantic = SemanticArena::new();
    semantic.set_pool(pool);
    semantic.analyze(&arena, root);
    assert!(
        semantic.valid,
        "Arena type-capture fixture must pass semantic analysis: {:?}",
        semantic.diagnostics
    );

    let mut lowerer = ArenaToMir::new(&semantic);
    let (functions, errors) = lowerer.generate_mir(&arena, &semantic, root);
    assert!(errors.is_empty(), "Arena MIR lowering errors: {errors:?}");
    assert_mir_valid(&functions, "Arena");
    (functions, semantic)
}

fn assert_mir_valid(functions: &[shahin::mir::MirFunction], producer: &str) {
    let validation = shahin::mir_validator::validate_all_mir(functions);
    let errors: Vec<String> = validation
        .into_iter()
        .flat_map(|(name, result)| {
            result.errors.into_iter().map(move |error| {
                format!(
                    "{} MIR validation error in {}: {}",
                    producer,
                    name.as_deref().unwrap_or("<unnamed>"),
                    error.message
                )
            })
        })
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn parity_v2_canonical_type_capture_compares_owned_type_contexts() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (legacy_functions, legacy_semantic) = capture_legacy_mir_with_types(source);
    let (arena_functions, arena_semantic) = capture_arena_mir_with_types(source);

    assert_eq!(legacy_functions.len(), 1);
    assert_eq!(arena_functions.len(), 1);
    let legacy = &legacy_functions[0];
    let arena = &arena_functions[0];

    let legacy_types = canonical_local_types(legacy, &legacy_semantic)
        .expect("Legacy MIR local types must resolve in their owning SemanticArena");
    let arena_types = canonical_local_types(arena, &arena_semantic)
        .expect("Arena MIR local types must resolve in their owning SemanticArena");
    assert_eq!(
        legacy_types, arena_types,
        "canonical local type structures diverged; Legacy={legacy_types:?}, Arena={arena_types:?}"
    );

    let legacy_return = legacy
        .return_type
        .map(|ty| canonical_type(ty, &legacy_semantic).expect("Legacy return type must resolve"));
    let arena_return = arena
        .return_type
        .map(|ty| canonical_type(ty, &arena_semantic).expect("Arena return type must resolve"));
    assert_eq!(
        legacy_return, arena_return,
        "canonical return type structures diverged"
    );
}

#[test]
fn parity_v2_canonical_type_encoder_detects_type_mutation() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, mut semantic) = capture_arena_mir_with_types(source);
    let original = functions.first().expect("Arena MIR fixture must exist");
    let before =
        canonical_type(original.locals[0].ty, &semantic).expect("original local type must resolve");

    let injected_type = TypeId(semantic.types.len());
    semantic.types.push(ArenaTypeKind::Str);
    let mut mutated = original.clone();
    mutated.locals[0].ty = injected_type;
    let after =
        canonical_type(mutated.locals[0].ty, &semantic).expect("mutated local type must resolve");

    assert_ne!(
        before, after,
        "canonical type evidence must change when the local type changes"
    );
}

/// First executable slice of the cross-pipeline MIR canonical form.
/// IDs are normalized only within their owning function; types are resolved
/// through that function's owning SemanticArena. Unsupported variants fail
/// closed rather than falling back to Debug text or raw identity numbers.
fn canonical_place(place: &shahin::mir::Place, semantic: &SemanticArena) -> Result<String, String> {
    use shahin::mir::{Place, Projection};
    match place {
        Place::Local { local, projection } => {
            let mut result = format!("local[{local}]");
            for item in projection {
                let part = match item {
                    Projection::Field(field) => format!(".field[{field}]"),
                    Projection::Index(local) => format!("[local[{local}]]"),
                    Projection::ConstantIndex {
                        offset,
                        min_length,
                        from_end,
                    } => format!("[const-index:{offset}:{min_length}:{from_end}]"),
                    Projection::Subslice { from, to, from_end } => {
                        format!("[slice:{from}:{to}:{from_end}]")
                    }
                    Projection::Downcast(variant) => format!(".variant[{variant}]"),
                    Projection::Deref => ".deref".to_string(),
                };
                result.push_str(&part);
            }
            if *local >= usize::MAX / 2 {
                return Err("invalid local identity sentinel".to_string());
            }
            let _ = semantic;
            Ok(result)
        }
    }
}

fn canonical_operand(
    operand: &shahin::mir::Operand,
    semantic: &SemanticArena,
) -> Result<String, String> {
    use shahin::mir::{Constant, Operand};
    match operand {
        Operand::Copy(ty, place) => Ok(format!(
            "copy<{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_place(place, semantic)?
        )),
        Operand::Move(ty, place) => Ok(format!(
            "move<{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_place(place, semantic)?
        )),
        Operand::Constant(ty, value) => {
            let value = match value {
                Constant::Int(value) => format!("int:{value}"),
                Constant::Float(value) => format!("float:{:016x}", value.to_bits()),
                Constant::Bool(value) => format!("bool:{value}"),
                Constant::Char(value) => format!("char:{:x}", *value as u32),
                Constant::String(value) => format!("string:{value:?}"),
            };
            Ok(format!(
                "constant<{}>({value})",
                canonical_type(*ty, semantic)?
            ))
        }
    }
}

fn canonical_rvalue(
    value: &shahin::mir::Rvalue,
    semantic: &SemanticArena,
) -> Result<String, String> {
    use shahin::mir::{Rvalue, UnaryOp};
    match value {
        Rvalue::Use(ty, operand) => Ok(format!(
            "use<{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_operand(operand, semantic)?
        )),
        Rvalue::Borrow(ty, kind, place) => Ok(format!(
            "borrow<{};{:?}>({})",
            canonical_type(*ty, semantic)?,
            kind,
            canonical_place(place, semantic)?
        )),
        Rvalue::BinaryOp(ty, op, left, right) => Ok(format!(
            "binary<{};{:?}>({},{})",
            canonical_type(*ty, semantic)?,
            op,
            canonical_operand(left, semantic)?,
            canonical_operand(right, semantic)?
        )),
        Rvalue::UnaryOp(ty, op, operand) => {
            let op = match op {
                UnaryOp::Not => "not",
                UnaryOp::Neg => "neg",
            };
            Ok(format!(
                "unary<{};{op}>({})",
                canonical_type(*ty, semantic)?,
                canonical_operand(operand, semantic)?
            ))
        }
        Rvalue::Cast(ty, operand, target) => Ok(format!(
            "cast<{}->{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_type(*target, semantic)?,
            canonical_operand(operand, semantic)?
        )),
        _ => Err(format!(
            "unsupported Rvalue variant in canonical MIR v1: {value:?}"
        )),
    }
}

fn canonical_instruction(
    instruction: &shahin::mir::Instruction,
    semantic: &SemanticArena,
) -> Result<String, String> {
    use shahin::mir::Instruction;
    match instruction {
        Instruction::StorageLive(local) => Ok(format!("storage-live(local[{local}])")),
        Instruction::StorageDead(local) => Ok(format!("storage-dead(local[{local}])")),
        Instruction::Assign(place, value) => Ok(format!(
            "assign({},{})",
            canonical_place(place, semantic)?,
            canonical_rvalue(value, semantic)?
        )),
        Instruction::Drop(place, id) => Ok(format!(
            "drop(site={id};{})",
            canonical_place(place, semantic)?
        )),
    }
}

fn canonical_terminator(
    terminator: &shahin::mir::Terminator,
    semantic: &SemanticArena,
) -> Result<String, String> {
    use shahin::mir::Terminator;
    match terminator {
        Terminator::Goto(target) => Ok(format!("goto(block[{target}])")),
        Terminator::Return { value: Some(value) } => {
            Ok(format!("return({})", canonical_operand(value, semantic)?))
        }
        Terminator::Return { value: None } => Ok("return(void)".to_string()),
        Terminator::Unreachable => Ok("unreachable".to_string()),
        _ => Err(format!(
            "unsupported Terminator variant in canonical MIR v1: {terminator:?}"
        )),
    }
}

fn canonical_function_core(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    result.push(format!("params={}", function.param_count));
    result.push(format!("entry={}", function.entry));
    result.push(format!(
        "return={:?}",
        function
            .return_type
            .map(|ty| canonical_type(ty, semantic))
            .transpose()?
    ));
    for (index, local) in function.locals.iter().enumerate() {
        result.push(format!(
            "local[{index}]:type={};mutability={:?}",
            canonical_type(local.ty, semantic)?,
            local.mutability
        ));
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        result.push(format!("block[{block_index}]:id={}", block.id));
        for (statement_index, instruction) in block.instructions.iter().enumerate() {
            result.push(format!(
                "block[{block_index}].statement[{statement_index}]={}",
                canonical_instruction(instruction, semantic)?
            ));
        }
        result.push(format!(
            "block[{block_index}].terminator={}",
            canonical_terminator(&block.terminator, semantic)?
        ));
    }
    Ok(result)
}

#[test]
fn parity_v2_canonical_mir_core_exposes_real_instruction_divergence() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (legacy_functions, legacy_semantic) = capture_legacy_mir_with_types(source);
    let (arena_functions, arena_semantic) = capture_arena_mir_with_types(source);
    let legacy = canonical_function_core(&legacy_functions[0], &legacy_semantic)
        .expect("Legacy core MIR fixture must be representable");
    let arena = canonical_function_core(&arena_functions[0], &arena_semantic)
        .expect("Arena core MIR fixture must be representable");

    eprintln!("[PARITY-V2][CANONICAL-MIR][LEGACY] {legacy:#?}");
    eprintln!("[PARITY-V2][CANONICAL-MIR][ARENA] {arena:#?}");
    assert_ne!(
        legacy, arena,
        "the known StorageDead divergence must remain visible until its lifecycle semantics are reconciled"
    );
    assert!(
        legacy.iter().any(|line| line.contains("storage-dead")),
        "Legacy lifecycle evidence must be represented"
    );
    assert!(
        !arena.iter().any(|line| line.contains("storage-dead")),
        "Arena lifecycle evidence must be represented independently"
    );
}

#[test]
fn parity_v2_canonical_mir_core_detects_arithmetic_mutation() {
    use shahin::mir::{BinaryOp, Instruction, Rvalue};
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let original = functions.first().expect("Arena fixture must exist");
    let before = canonical_function_core(original, &semantic)
        .expect("original MIR must be canonically representable");
    let mut mutated = original.clone();
    let mut changed = false;
    'blocks: for block in &mut mutated.blocks {
        for instruction in &mut block.instructions {
            if let Instruction::Assign(_, Rvalue::BinaryOp(_, op, _, _)) = instruction {
                assert_eq!(*op, BinaryOp::Add);
                *op = BinaryOp::Sub;
                changed = true;
                break 'blocks;
            }
        }
    }
    assert!(changed, "fixture must contain an arithmetic assignment");
    let after = canonical_function_core(&mutated, &semantic)
        .expect("mutated MIR must remain canonically representable");
    assert_ne!(before, after, "canonical MIR must detect Add→Sub mutation");
}

#[test]
fn parity_v2_canonical_mir_v2_normalizes_local_and_block_id_spaces() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let original = &functions[0];
    let baseline = canonical_function_v2(original, &semantic).expect("baseline MIR must encode");
    let mut renumbered = original.clone();
    for block in &mut renumbered.blocks {
        block.id += 40;
        match &mut block.terminator {
            shahin::mir::Terminator::Goto(target) => *target += 40,
            shahin::mir::Terminator::SwitchInt {
                targets, otherwise, ..
            } => {
                for (_, target) in targets {
                    *target += 40;
                }
                *otherwise += 40;
            }
            _ => {}
        }
    }
    renumbered.entry += 40;
    assert_eq!(
        baseline,
        canonical_function_v2(&renumbered, &semantic).expect("renumbered IDs must canonicalize"),
        "pure block-ID renumbering must not create a false semantic difference"
    );
}

#[test]
fn parity_v2_canonical_mir_v2_fails_closed_on_dangling_entry_block() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let mut mutated = functions[0].clone();
    mutated.entry = usize::MAX - 1;
    assert!(
        canonical_function_v2(&mutated, &semantic).is_err(),
        "a dangling entry block must be a hard canonicalization failure"
    );
}

#[test]
fn parity_v2_canonical_ownership_v2_rejects_drop_schedule_emission_gaps() {
    use shahin::mir::{Instruction, Place, DROP_ID_UNASSIGNED};
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let mut mutated = functions[0].clone();
    mutated.blocks[0]
        .instructions
        .push(Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED));
    let ids = CanonicalMirIds::new(&mutated).expect("fixture identities must validate");
    assert!(
        canonical_ownership_v2(&mutated, &semantic, &ids).is_err(),
        "uncommitted and unrecorded destruction sites must fail closed"
    );
}

#[test]
fn parity_v2_canonical_ownership_v2_accepts_empty_ownership_evidence() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let ids = CanonicalMirIds::new(&functions[0]).expect("fixture identities must validate");
    assert!(canonical_ownership_v2(&functions[0], &semantic, &ids)
        .expect("empty ownership evidence is a valid explicit snapshot")
        .is_empty());
}

#[test]
fn parity_v2_complete_mir_metadata_detects_abi_and_entry_mutations() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let baseline = canonical_function_complete_v2(&functions[0], &semantic)
        .expect("complete baseline MIR metadata must encode");
    let mut abi = functions[0].clone();
    abi.returns_struct = !abi.returns_struct;
    assert_ne!(
        baseline,
        canonical_function_complete_v2(&abi, &semantic).expect("ABI mutation must encode")
    );
    let mut entry = functions[0].clone();
    entry.is_entry = !entry.is_entry;
    assert_ne!(
        baseline,
        canonical_function_complete_v2(&entry, &semantic).expect("entry mutation must encode")
    );
}

#[test]
fn parity_v2_complete_mir_metadata_rejects_dangling_metadata_references() {
    let source = "دالة جمع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }";
    let (functions, semantic) = capture_arena_mir_with_types(source);
    let mut mutated = functions[0].clone();
    mutated.pointer_params.push(usize::MAX - 3);
    assert!(
        canonical_function_complete_v2(&mutated, &semantic).is_err(),
        "pointer parameter metadata must resolve to a declared local"
    );
}
