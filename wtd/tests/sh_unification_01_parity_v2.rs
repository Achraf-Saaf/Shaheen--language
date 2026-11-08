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
    // The language contract accepts the documented numeric alias. The current
    // capability audit records that the Legacy analyzer rejects this while
    // Arena accepts it; preserve that as a named, asserted defect.
    let source = "متغير س: عدد64 = 42;";
    let observed = observe(source);
    assert_eq!(
        observed.classify(Expected::Accept),
        Classification::LegacyDefect,
        "known alias divergence changed or moved; inspect both observations: {observed:?}"
    );
    assert!(
        !observed.legacy_errors.is_empty(),
        "expected Legacy rejection evidence to remain visible"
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
    assert_ne!(
        legacy_shape, arena_shape,
        "the current baseline divergence was unexpectedly removed; review and update this pin"
    );
    assert_eq!(
        legacy_shape[0].instruction_kinds[0],
        vec![
            "Assign",
            "StorageDead",
            "StorageDead",
            "StorageDead",
            "StorageDead"
        ]
    );
    assert_eq!(arena_shape[0].instruction_kinds[0], vec!["Assign"]);
    assert_ne!(
        legacy_shape[0].function, arena_shape[0].function,
        "the two current MIR producers use different function symbol spellings"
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

/// Resolve symbols through the SemanticArena that owns the MIR type table.
/// InternPool::get deliberately returns an empty string for an invalid ID, so
/// an empty result is converted into a hard unresolved-identity failure.
fn canonical_symbol(
    id: shahin::intern::SymbolId,
    semantic: &SemanticArena,
) -> Result<String, String> {
    let name = semantic.pool().get(id);
    if name.is_empty() {
        return Err(format!("unresolved SymbolId({})", id.0));
    }
    Ok(format!("{name:?}"))
}

fn canonical_type(ty: TypeId, semantic: &SemanticArena) -> Result<String, String> {
    canonical_type_inner(ty, semantic, &mut Vec::new())
}

fn canonical_type_inner(
    ty: TypeId,
    semantic: &SemanticArena,
    recursion_stack: &mut Vec<usize>,
) -> Result<String, String> {
    let kind = semantic
        .types
        .get(ty.0)
        .ok_or_else(|| format!("unresolved TypeId({})", ty.0))?;

    if let Some(position) = recursion_stack.iter().position(|seen| *seen == ty.0) {
        return Ok(format!(
            "recursive-ref({})",
            recursion_stack.len() - position
        ));
    }

    recursion_stack.push(ty.0);
    let encoded = match kind {
        ArenaTypeKind::Number => Ok("number".to_string()),
        ArenaTypeKind::Float => Ok("float".to_string()),
        ArenaTypeKind::Int32 => Ok("int32".to_string()),
        ArenaTypeKind::Int64 => Ok("int64".to_string()),
        ArenaTypeKind::Float32 => Ok("float32".to_string()),
        ArenaTypeKind::Float64 => Ok("float64".to_string()),
        ArenaTypeKind::Boolean => Ok("boolean".to_string()),
        ArenaTypeKind::Char => Ok("char".to_string()),
        ArenaTypeKind::Byte => Ok("byte".to_string()),
        ArenaTypeKind::Str => Ok("str".to_string()),
        ArenaTypeKind::Void => Ok("void".to_string()),
        ArenaTypeKind::Function(params, ret) => {
            let params = params
                .iter()
                .map(|param| canonical_type_inner(*param, semantic, recursion_stack))
                .collect::<Result<Vec<_>, _>>()?;
            let ret = canonical_type_inner(*ret, semantic, recursion_stack)?;
            Ok(format!("fn({})->{ret}", params.join(",")))
        }
        ArenaTypeKind::UnsafeFunction(params, ret) => {
            let params = params
                .iter()
                .map(|param| canonical_type_inner(*param, semantic, recursion_stack))
                .collect::<Result<Vec<_>, _>>()?;
            let ret = canonical_type_inner(*ret, semantic, recursion_stack)?;
            Ok(format!("unsafe-fn({})->{ret}", params.join(",")))
        }
        ArenaTypeKind::Future(inner) => Ok(format!(
            "future<{}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?
        )),
        ArenaTypeKind::Array(inner, length) => Ok(format!(
            "array<{};{}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?,
            length
                .as_ref()
                .map(|value| format!("{value:?}"))
                .unwrap_or_else(|| "dynamic".to_string())
        )),
        ArenaTypeKind::Pointer(inner) => Ok(format!(
            "ptr<{}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?
        )),
        ArenaTypeKind::Ref(inner, mutable) => Ok(format!(
            "ref<{};mutable={mutable}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?
        )),
        ArenaTypeKind::Optional(inner) => Ok(format!(
            "optional<{}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?
        )),
        ArenaTypeKind::Result(ok, err) => Ok(format!(
            "result<{},{}>",
            canonical_type_inner(*ok, semantic, recursion_stack)?,
            canonical_type_inner(*err, semantic, recursion_stack)?
        )),
        ArenaTypeKind::Struct(name, fields) => {
            let name = canonical_symbol(*name, semantic)?;
            let fields = fields
                .iter()
                .map(|(field_name, field_ty)| {
                    Ok(format!(
                        "{}:{}",
                        canonical_symbol(*field_name, semantic)?,
                        canonical_type_inner(*field_ty, semantic, recursion_stack)?
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(format!("struct {name}{{{}}}", fields.join(",")))
        }
        ArenaTypeKind::Enum(name, variants) => {
            let name = canonical_symbol(*name, semantic)?;
            let variants = variants
                .iter()
                .map(|variant| {
                    let variant_name = canonical_symbol(variant.name, semantic)?;
                    let fields = variant
                        .fields
                        .iter()
                        .map(|(field_name, field_ty)| {
                            let field_name = field_name
                                .map(|id| canonical_symbol(id, semantic))
                                .transpose()?
                                .unwrap_or_else(|| "_".to_string());
                            Ok(format!(
                                "{field_name}:{}",
                                canonical_type_inner(*field_ty, semantic, recursion_stack)?
                            ))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    Ok(format!(
                        "{variant_name}({})={}",
                        fields.join(","),
                        variant.discriminant
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(format!("enum {name}{{{}}}", variants.join(",")))
        }
        ArenaTypeKind::EnumVariant(name, variant) => Ok(format!(
            "enum-variant<{},{}>",
            canonical_symbol(*name, semantic)?,
            canonical_symbol(*variant, semantic)?
        )),
        ArenaTypeKind::TypeVar(index) => Ok(format!("type-var({index})")),
        ArenaTypeKind::Generic(name, args) => {
            let name = canonical_symbol(*name, semantic)?;
            let args = args
                .iter()
                .map(|arg| canonical_type_inner(*arg, semantic, recursion_stack))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("generic<{name};{}>", args.join(",")))
        }
        ArenaTypeKind::Send => Ok("send".to_string()),
        ArenaTypeKind::Sync => Ok("sync".to_string()),
        ArenaTypeKind::Region(inner) => Ok(format!(
            "region<{}>",
            canonical_type_inner(*inner, semantic, recursion_stack)?
        )),
        ArenaTypeKind::TraitObject(name) => Ok(format!(
            "trait-object<{}>",
            canonical_symbol(*name, semantic)?
        )),
        ArenaTypeKind::Unknown => Err(format!(
            "unresolved ArenaTypeKind::Unknown at TypeId({})",
            ty.0
        )),
    };
    recursion_stack.pop();
    encoded
}

fn canonical_local_types(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
) -> Result<Vec<String>, String> {
    function
        .locals
        .iter()
        .enumerate()
        .map(|(index, local)| {
            canonical_type(local.ty, semantic).map_err(|error| format!("local {index}: {error}"))
        })
        .collect()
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

/// Validated per-function identity maps. IDs are not semantic values: they are
/// translated to declaration order only after uniqueness and total-reference
/// checks. This prevents accidental equality caused by two pipelines assigning
/// the same numeric IDs to different graph nodes.
struct CanonicalMirIds {
    locals: std::collections::HashMap<usize, usize>,
    blocks: std::collections::HashMap<usize, usize>,
}

impl CanonicalMirIds {
    fn new(function: &shahin::mir::MirFunction) -> Result<Self, String> {
        let mut locals = std::collections::HashMap::new();
        for (canonical, local) in function.locals.iter().enumerate() {
            if locals.insert(canonical, canonical).is_some() {
                return Err(format!("duplicate local declaration index {canonical}"));
            }
            let _ = local;
        }
        let mut blocks = std::collections::HashMap::new();
        for (canonical, block) in function.blocks.iter().enumerate() {
            if blocks.insert(block.id, canonical).is_some() {
                return Err(format!("duplicate BasicBlock id {}", block.id));
            }
        }
        if !blocks.contains_key(&function.entry) {
            return Err(format!("entry block {} is not declared", function.entry));
        }
        Ok(Self { locals, blocks })
    }

    fn local(&self, id: usize) -> Result<usize, String> {
        self.locals
            .get(&id)
            .copied()
            .ok_or_else(|| format!("dangling local id {id}"))
    }

    fn block(&self, id: usize) -> Result<usize, String> {
        self.blocks
            .get(&id)
            .copied()
            .ok_or_else(|| format!("dangling block id {id}"))
    }
}

fn canonical_place_v2(place: &shahin::mir::Place, ids: &CanonicalMirIds) -> Result<String, String> {
    use shahin::mir::{Place, Projection};
    match place {
        Place::Local { local, projection } => {
            let mut result = format!("local[{}]", ids.local(*local)?);
            for item in projection {
                result.push_str(&match item {
                    Projection::Field(field) => format!(".field[{field}]"),
                    Projection::Index(local) => format!("[local[{}]]", ids.local(*local)?),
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
                });
            }
            Ok(result)
        }
    }
}

fn canonical_operand_v2(
    operand: &shahin::mir::Operand,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use shahin::mir::{Constant, Operand};
    match operand {
        Operand::Copy(ty, place) => Ok(format!(
            "copy<{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_place_v2(place, ids)?
        )),
        Operand::Move(ty, place) => Ok(format!(
            "move<{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_place_v2(place, ids)?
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

fn canonical_rvalue_v2(
    value: &shahin::mir::Rvalue,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use shahin::mir::{Rvalue, UnaryOp};
    let operand = |value: &shahin::mir::Operand| canonical_operand_v2(value, semantic, ids);
    let place = |value: &shahin::mir::Place| canonical_place_v2(value, ids);
    match value {
        Rvalue::Use(ty, value) => Ok(format!(
            "use<{}>({})",
            canonical_type(*ty, semantic)?,
            operand(value)?
        )),
        Rvalue::Borrow(ty, kind, value) => Ok(format!(
            "borrow<{};{kind:?}>({})",
            canonical_type(*ty, semantic)?,
            place(value)?
        )),
        Rvalue::BinaryOp(ty, op, left, right) => Ok(format!(
            "binary<{};{op:?}>({},{})",
            canonical_type(*ty, semantic)?,
            operand(left)?,
            operand(right)?
        )),
        Rvalue::UnaryOp(ty, op, value) => {
            let op = match op {
                UnaryOp::Not => "not",
                UnaryOp::Neg => "neg",
            };
            Ok(format!(
                "unary<{};{op}>({})",
                canonical_type(*ty, semantic)?,
                operand(value)?
            ))
        }
        Rvalue::Cast(ty, value, target) => Ok(format!(
            "cast<{}->{}>({})",
            canonical_type(*ty, semantic)?,
            canonical_type(*target, semantic)?,
            operand(value)?
        )),
        Rvalue::FieldAccess {
            result_ty,
            object,
            field,
            struct_type,
        } => Ok(format!(
            "field-access<{};{struct_type}.{field}>({})",
            canonical_type(*result_ty, semantic)?,
            operand(object)?
        )),
        Rvalue::StructConstruct {
            result_ty,
            struct_type,
            fields,
        } => {
            let fields = fields
                .iter()
                .map(|(name, value)| Ok(format!("{name}:{}", operand(value)?)))
                .collect::<Result<Vec<_>, String>>()?;
            Ok(format!(
                "struct-construct<{};{struct_type}>{{{}}}",
                canonical_type(*result_ty, semantic)?,
                fields.join(",")
            ))
        }
        Rvalue::Dereference(ty, value) => Ok(format!(
            "dereference<{}>({})",
            canonical_type(*ty, semantic)?,
            place(value)?
        )),
        Rvalue::VirtualCall {
            result_ty,
            receiver,
            vtable,
            method_index,
            method_name,
            args,
        } => {
            let args = args.iter().map(operand).collect::<Result<Vec<_>, _>>()?;
            Ok(format!(
                "virtual-call<{};{method_index};{method_name}>({};{};{})",
                canonical_type(*result_ty, semantic)?,
                place(receiver)?,
                place(vtable)?,
                args.join(",")
            ))
        }
    }
}

fn canonical_terminator_v2(
    term: &shahin::mir::Terminator,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use shahin::mir::{InlineAsmOperand, Terminator};
    let operand = |value: &shahin::mir::Operand| canonical_operand_v2(value, semantic, ids);
    let place = |value: &shahin::mir::Place| canonical_place_v2(value, ids);
    let block = |value: usize| ids.block(value).map(|v| format!("block[{v}]"));
    match term {
        Terminator::Goto(target) => Ok(format!("goto({})", block(*target)?)),
        Terminator::SwitchInt {
            discr,
            targets,
            otherwise,
        } => {
            let targets = targets
                .iter()
                .map(|(value, target)| Ok(format!("{value}:{}", block(*target)?)))
                .collect::<Result<Vec<_>, String>>()?;
            Ok(format!(
                "switch-int({};{};otherwise={})",
                operand(discr)?,
                targets.join(","),
                block(*otherwise)?
            ))
        }
        Terminator::Call {
            func,
            args,
            destination,
            target,
            unwind,
            return_type,
        } => {
            let args = args.iter().map(operand).collect::<Result<Vec<_>, _>>()?;
            let destination = destination
                .as_ref()
                .map(|(place_value, target)| {
                    Ok::<String, String>(format!("{}:{}", place(place_value)?, block(*target)?))
                })
                .transpose()?
                .unwrap_or_else(|| "none".to_string());
            let return_type = return_type
                .map(|ty| canonical_type(ty, semantic))
                .transpose()?
                .unwrap_or_else(|| "void".to_string());
            Ok(format!(
                "call<{return_type}>({};{};dest={destination};target={};unwind={})",
                operand(func)?,
                args.join(","),
                block(*target)?,
                block(*unwind)?
            ))
        }
        Terminator::Return { value: Some(value) } => Ok(format!("return({})", operand(value)?)),
        Terminator::Return { value: None } => Ok("return(void)".to_string()),
        Terminator::DropAndContinue(value, target) => Ok(format!(
            "drop-and-continue({};{})",
            place(value)?,
            block(*target)?
        )),
        Terminator::Unreachable => Ok("unreachable".to_string()),
        Terminator::Throw {
            value,
            catch_block,
            cleanup_block,
            catch_local_id,
        } => Ok(format!(
            "throw({};catch={};cleanup={};local={})",
            operand(value)?,
            block(*catch_block)?,
            block(*cleanup_block)?,
            ids.local(*catch_local_id)?
        )),
        Terminator::TailCall { func, args } => {
            let args = args.iter().map(operand).collect::<Result<Vec<_>, _>>()?;
            Ok(format!("tail-call({};{})", operand(func)?, args.join(",")))
        }
        Terminator::Yield {
            value,
            resume,
            drop,
        } => Ok(format!(
            "yield({};resume={};drop={})",
            operand(value)?,
            block(*resume)?,
            drop.map(block)
                .transpose()?
                .unwrap_or_else(|| "none".to_string())
        )),
        Terminator::InlineAsm {
            template,
            operands,
            is_volatile,
            target,
            unwind,
        } => {
            let operands = operands
                .iter()
                .map(|item| match item {
                    InlineAsmOperand::In { reg, value } => {
                        Ok(format!("in:{reg}:{}", operand(value)?))
                    }
                    InlineAsmOperand::Out {
                        reg,
                        place: value,
                        is_rw,
                    } => Ok(format!(
                        "out:{reg}:{}:rw={is_rw}",
                        value
                            .as_ref()
                            .map(place)
                            .transpose()?
                            .unwrap_or_else(|| "none".to_string())
                    )),
                    InlineAsmOperand::InOut {
                        reg,
                        in_value,
                        out_place,
                    } => Ok(format!(
                        "inout:{reg}:{}:{}",
                        operand(in_value)?,
                        out_place
                            .as_ref()
                            .map(place)
                            .transpose()?
                            .unwrap_or_else(|| "none".to_string())
                    )),
                    InlineAsmOperand::Const { value } => Ok(format!("const:{value:?}")),
                    InlineAsmOperand::SymFn { function } => Ok(format!("sym-fn:{function:?}")),
                    InlineAsmOperand::SymStatic { static_name } => {
                        Ok(format!("sym-static:{static_name:?}"))
                    }
                    InlineAsmOperand::Label { block: target } => {
                        Ok(format!("label:{}", block(*target)?))
                    }
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(format!(
                "inline-asm<{is_volatile};{}>({};target={};unwind={})",
                template,
                operands.join(","),
                block(*target)?,
                unwind
                    .map(block)
                    .transpose()?
                    .unwrap_or_else(|| "none".to_string())
            ))
        }
        Terminator::CoroutineDrop {
            continue_target,
            unwind_target,
        } => Ok(format!(
            "coroutine-drop(continue={};unwind={})",
            block(*continue_target)?,
            unwind_target
                .map(block)
                .transpose()?
                .unwrap_or_else(|| "none".to_string())
        )),
        Terminator::Break { target } => Ok(format!("break({})", block(*target)?)),
        Terminator::Continue { target } => Ok(format!("continue({})", block(*target)?)),
    }
}

fn canonical_function_v2(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
) -> Result<Vec<String>, String> {
    let ids = CanonicalMirIds::new(function)?;
    let mut result = vec![
        format!("params={}", function.param_count),
        format!("entry={}", ids.block(function.entry)?),
        format!(
            "return={:?}",
            function
                .return_type
                .map(|ty| canonical_type(ty, semantic))
                .transpose()?
        ),
    ];
    for (index, local) in function.locals.iter().enumerate() {
        result.push(format!(
            "local[{index}]:type={};mutability={:?}",
            canonical_type(local.ty, semantic)?,
            local.mutability
        ));
    }
    for (index, block) in function.blocks.iter().enumerate() {
        if ids.block(block.id)? != index {
            return Err(format!(
                "block canonicalization is not declaration-order stable at index {index}"
            ));
        }
        for (statement, instruction) in block.instructions.iter().enumerate() {
            let encoded = match instruction {
                shahin::mir::Instruction::StorageLive(local) => {
                    format!("storage-live(local[{}])", ids.local(*local)?)
                }
                shahin::mir::Instruction::StorageDead(local) => {
                    format!("storage-dead(local[{}])", ids.local(*local)?)
                }
                shahin::mir::Instruction::Assign(place, value) => format!(
                    "assign({};{})",
                    canonical_place_v2(place, &ids)?,
                    canonical_rvalue_v2(value, semantic, &ids)?
                ),
                shahin::mir::Instruction::Drop(place, id) => {
                    format!("drop(site={id};{})", canonical_place_v2(place, &ids)?)
                }
            };
            result.push(format!("block[{index}].statement[{statement}]={encoded}"));
        }
        result.push(format!(
            "block[{index}].terminator={}",
            canonical_terminator_v2(&block.terminator, semantic, &ids)?
        ));
    }
    Ok(result)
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

fn canonical_location_v2(
    location: shahin::mir::Location,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    let block = ids.block(location.block)?;
    let statement = if location.statement == shahin::mir::ORPHAN_SENTINEL {
        "orphan".to_string()
    } else {
        location.statement.to_string()
    };
    Ok(format!("block[{block}]/statement[{statement}]"))
}

/// Ownership records are encoded as evidence, not authority. FactId and
/// RegionId are arena-local; only presence and first-occurrence region classes
/// are comparable. DropId is used solely to prove the local instruction↔record
/// bijection, then erased from the canonical cross-pipeline form.
fn canonical_ownership_v2(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<Vec<String>, String> {
    use shahin::mir::{DropRetireReason, Instruction, DROP_ID_UNASSIGNED, ORPHAN_BLOCK_SENTINEL};
    let mut result = Vec::new();
    let mut region_classes = std::collections::HashMap::new();

    for borrow in &function.borrows {
        let next_region = region_classes.len();
        let region = *region_classes.entry(borrow.region).or_insert(next_region);
        result.push(format!(
            "borrow:place={};kind={:?};region-class={region};origin={:?};fact-present={};at={}",
            canonical_place_v2(&borrow.place, ids)?,
            borrow.kind,
            borrow.origin,
            borrow.fact.is_some(),
            canonical_location_v2(borrow.location, ids)?
        ));
    }

    for movement in &function.move_records {
        let location = if movement.terminal {
            let block = ids.block(movement.location.block)?;
            let count = function
                .blocks
                .iter()
                .find(|candidate| candidate.id == movement.location.block)
                .ok_or_else(|| {
                    format!(
                        "move record points to missing block {}",
                        movement.location.block
                    )
                })?
                .instructions
                .len();
            format!("block[{block}]/statement[{count}]/terminal")
        } else {
            canonical_location_v2(movement.location, ids)?
        };
        result.push(format!(
            "move:place={};type={};terminal={};fact-present={};at={location}",
            canonical_place_v2(&movement.place, ids)?,
            canonical_type(movement.ty, semantic)?,
            movement.terminal,
            movement.fact.is_some()
        ));
    }

    let mut emitted_drops = std::collections::HashMap::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (statement_index, instruction) in block.instructions.iter().enumerate() {
            if let Instruction::Drop(place, drop_id) = instruction {
                if *drop_id == DROP_ID_UNASSIGNED {
                    return Err(format!(
                        "uncommitted DropId at block[{block_index}]/statement[{statement_index}]"
                    ));
                }
                if emitted_drops
                    .insert(*drop_id, (block.id, statement_index, place))
                    .is_some()
                {
                    return Err(format!("duplicate emitted DropId {drop_id}"));
                }
            }
        }
    }

    let mut recorded_ids = std::collections::HashSet::new();
    for record in &function.drop_records {
        if record.id == DROP_ID_UNASSIGNED {
            return Err("drop record carries unassigned DropId".to_string());
        }
        if !recorded_ids.insert(record.id) {
            return Err(format!("duplicate drop record id {}", record.id));
        }
        if let Some(reason) = record.retired {
            let reason = match reason {
                DropRetireReason::Unreachable => "unreachable",
            };
            result.push(format!(
                "drop-retired:place={};type={};reason={};fact-present={}",
                canonical_place_v2(&record.place, ids)?,
                canonical_type(record.ty, semantic)?,
                reason,
                record.fact.is_some()
            ));
            continue;
        }
        let (emitted_block, emitted_statement, emitted_place) =
            emitted_drops.get(&record.id).copied().ok_or_else(|| {
                format!(
                    "active drop record {} has no emitted instruction",
                    record.id
                )
            })?;
        if emitted_place != &record.place {
            return Err(format!(
                "drop record {} place differs from its emitted instruction",
                record.id
            ));
        }
        let expected_statement = if record.terminal {
            function
                .blocks
                .iter()
                .find(|candidate| candidate.id == record.location.block)
                .ok_or_else(|| format!("drop record {} points to missing block", record.id))?
                .instructions
                .len()
        } else {
            record.location.statement
        };
        if emitted_block != record.location.block || emitted_statement != expected_statement {
            return Err(format!(
                "drop record {} location does not match emitted instruction: record={:?}, emitted=({emitted_block},{emitted_statement})",
                record.id, record.location
            ));
        }
        result.push(format!(
            "drop:place={};type={};terminal={};fact-present={};at={}",
            canonical_place_v2(&record.place, ids)?,
            canonical_type(record.ty, semantic)?,
            record.terminal,
            record.fact.is_some(),
            if record.terminal {
                format!(
                    "block[{}]/statement[{expected_statement}]/terminal",
                    ids.block(emitted_block)?
                )
            } else {
                canonical_location_v2(record.location, ids)?
            }
        ));
    }

    for id in emitted_drops.keys() {
        if !recorded_ids.contains(id) {
            return Err(format!("emitted DropId {id} has no schedule record"));
        }
    }

    let _ = ORPHAN_BLOCK_SENTINEL; // Block-orphan identity is checked by the owner-specific record audit.
    Ok(result)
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

fn canonical_function_metadata_v2(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<Vec<String>, String> {
    use shahin::mir::CoroutineKind;
    let mut result = vec![
        format!(
            "return-block={}",
            function
                .return_block
                .map(|id| ids.block(id).map(|id| id.to_string()))
                .transpose()?
                .unwrap_or_else(|| "none".to_string())
        ),
        format!("returns-struct={}", function.returns_struct),
        format!(
            "entry-point={};priority={}",
            function.is_entry, function.entry_priority
        ),
        format!("typed-locals={}", function.typed_locals_count),
    ];
    if !function.borrow_source.is_empty() && function.borrow_source.len() != function.locals.len() {
        return Err(format!(
            "borrow_source length {} differs from locals length {}",
            function.borrow_source.len(),
            function.locals.len()
        ));
    }
    if function.borrow_source.is_empty() {
        result.push("borrow-source=not-materialized".to_string());
    }
    for (local, source) in function.borrow_source.iter().enumerate() {
        result.push(format!(
            "borrow-source[{}]={}",
            ids.local(local)?,
            source
                .map(|id| ids.local(id).map(|id| id.to_string()))
                .transpose()?
                .unwrap_or_else(|| "none".to_string())
        ));
    }
    let mut pointer_params = function
        .pointer_params
        .iter()
        .map(|id| ids.local(*id))
        .collect::<Result<Vec<_>, _>>()?;
    pointer_params.sort_unstable();
    if pointer_params.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("duplicate pointer parameter metadata".to_string());
    }
    result.push(format!("pointer-params={pointer_params:?}"));

    let mut method_origins = function
        .method_origins
        .iter()
        .map(|(block, origin)| {
            let block = ids.block(*block)?;
            let origin = match origin {
                shahin::mir::MethodOrigin::Struct(name) => format!("struct:{name}"),
                shahin::mir::MethodOrigin::TraitBound {
                    typevar_id,
                    trait_name,
                    method_name,
                } => format!(
                    "trait-bound:typevar={typevar_id};trait={trait_name};method={method_name}"
                ),
            };
            Ok::<String, String>(format!("method-origin:block[{block}]={origin}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    method_origins.sort();
    result.extend(method_origins);

    let mut layouts = Vec::new();
    for (type_id, fields) in &function.struct_layouts {
        let ty = canonical_type(shahin::semantic_arena::TypeId(*type_id), semantic)?;
        let mut encoded = Vec::new();
        for (name, field_type) in fields {
            encoded.push(format!(
                "{name}:{}",
                canonical_type(shahin::semantic_arena::TypeId(*field_type), semantic)?
            ));
        }
        layouts.push(format!("struct-layout<{ty}>{{{}}}", encoded.join(",")));
    }
    layouts.sort();
    result.extend(layouts);

    for (local, sites) in &function.escape_drop_sites {
        let local = ids.local(*local)?;
        for (block, statement) in sites {
            result.push(format!(
                "escape-drop:local[{local}]:block[{}]:statement[{statement}]",
                ids.block(*block)?
            ));
        }
    }
    for opaque in &function.opaque_types {
        let hidden = opaque
            .hidden_type
            .map(|ty| canonical_type(ty, semantic))
            .transpose()?
            .unwrap_or_else(|| "none".to_string());
        result.push(format!(
            "opaque:def={};name={};hidden={hidden};defining={}",
            opaque.def_id, opaque.name, opaque.is_defining_use
        ));
    }
    if let Some(coroutine) = &function.coroutine_info {
        let kind = match coroutine.kind {
            CoroutineKind::Coroutine => "coroutine",
            CoroutineKind::Async => "async",
            CoroutineKind::AsyncClosure => "async-closure",
        };
        result.push(format!(
            "coroutine:{kind};yield={};resume={};return={};movable={}",
            coroutine
                .yield_ty
                .map(|ty| canonical_type(ty, semantic))
                .transpose()?
                .unwrap_or_else(|| "none".to_string()),
            coroutine
                .resume_ty
                .map(|ty| canonical_type(ty, semantic))
                .transpose()?
                .unwrap_or_else(|| "none".to_string()),
            coroutine
                .return_ty
                .map(|ty| canonical_type(ty, semantic))
                .transpose()?
                .unwrap_or_else(|| "none".to_string()),
            coroutine.is_movable
        ));
        for point in &coroutine.yield_points {
            result.push(format!(
                "yield-point:{};resume={};drop={:?}",
                canonical_location_v2(point.location, ids)?,
                ids.block(point.resume_block)?,
                point.drop_block.map(|id| ids.block(id)).transpose()?
            ));
        }
        let mut upvars = coroutine
            .upvars
            .iter()
            .map(|id| ids.local(*id))
            .collect::<Result<Vec<_>, _>>()?;
        upvars.sort_unstable();
        result.push(format!("coroutine-upvars={upvars:?}"));
    } else {
        result.push("coroutine=none".to_string());
    }
    if !function.promoted.is_empty() {
        return Err("promoted MIR metadata is not yet supported by canonical v2".to_string());
    }
    result.push("promoted=none".to_string());
    Ok(result)
}

fn canonical_function_complete_v2(
    function: &shahin::mir::MirFunction,
    semantic: &SemanticArena,
) -> Result<Vec<String>, String> {
    let ids = CanonicalMirIds::new(function)?;
    let mut result = canonical_function_v2(function, semantic)?;
    result.extend(canonical_function_metadata_v2(function, semantic, &ids)?);
    result.extend(canonical_ownership_v2(function, semantic, &ids)?);
    Ok(result)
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
