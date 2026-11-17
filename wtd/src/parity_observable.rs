//! SH-UNIFICATION-01 — production canonical observable contract (PARITY-V2 promoted).
//!
//! Provenance: the canonical encoders below were promoted from the test-only
//! harness `tests/sh_unification_01_parity_v2.rs` (Stage 0b instrument upgrade,
//! owner authorization 2026-11-11 "ترقية أداة القياس أولاً"). They are the SAME
//! fail-closed encoders the differential tests pin; moving them here lets the
//! SHIPPING path emit its own observable contract at the authoritative gate
//! point, so cross-route parity is measured on what actually ships rather than
//! on an in-process replica that skips ownership.
//!
//! Design (pre-registered in
//! `docs/compiler/SH-UNIFICATION-01-STAGE-0B-INSTRUMENT-PREREG-2026-11-11.md`,
//! addendum A): the front end combines stdlib source, resolves an import root,
//! builds a `SourceManager`/`CliSpanResolver`, and runs the full ownership chain
//! before the gate. Replicating that orchestration in-process is artifact-prone.
//! Instead the shipping driver calls [`observable_contract`] right after
//! `OwnershipForward::evaluate`, behind the inert `--dump-observable` flag, and
//! serializes the result. This module is PURE OBSERVABILITY: it decides nothing,
//! gates nothing, and changes no verdict.
//!
//! Identity rule: `LocalId`/`BlockId`/`TypeId`/`FactId`/`DropId`/`RegionId` are
//! pipeline-local. They are never compared raw. [`CanonicalMirIds`] normalizes
//! local/block ids to declaration order after uniqueness + total-reference
//! checks; types resolve through the owning [`SemanticArena`]; regions collapse
//! to first-occurrence classes; `DropId` proves the instruction↔record bijection
//! and is then erased. Unsupported variants FAIL CLOSED (`Err`), never Debug
//! text or raw identity numbers.

use crate::intern::SymbolId;
use crate::mir::MirFunction;
use crate::ownership_gate::{GateReport, GateVerdict};
use crate::semantic_arena::{ArenaTypeKind, SemanticArena, TypeId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ── Symbol / type encoders ───────────────────────────────────

/// Resolve symbols through the SemanticArena that owns the MIR type table.
/// `InternPool::get` deliberately returns an empty string for an invalid ID, so
/// an empty result is converted into a hard unresolved-identity failure.
pub fn canonical_symbol(id: SymbolId, semantic: &SemanticArena) -> Result<String, String> {
    let name = semantic.pool().get(id);
    if name.is_empty() {
        return Err(format!("unresolved SymbolId({})", id.0));
    }
    Ok(format!("{name:?}"))
}

pub fn canonical_type(ty: TypeId, semantic: &SemanticArena) -> Result<String, String> {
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

pub fn canonical_local_types(
    function: &MirFunction,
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

// ── Identity normalization ───────────────────────────────────

/// Validated per-function identity maps. IDs are not semantic values: they are
/// translated to declaration order only after uniqueness and total-reference
/// checks. This prevents accidental equality caused by two pipelines assigning
/// the same numeric IDs to different graph nodes.
pub struct CanonicalMirIds {
    locals: HashMap<usize, usize>,
    blocks: HashMap<usize, usize>,
}

impl CanonicalMirIds {
    pub fn new(function: &MirFunction) -> Result<Self, String> {
        let mut locals = HashMap::new();
        for (canonical, local) in function.locals.iter().enumerate() {
            if locals.insert(canonical, canonical).is_some() {
                return Err(format!("duplicate local declaration index {canonical}"));
            }
            let _ = local;
        }
        let mut blocks = HashMap::new();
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

    pub fn local(&self, id: usize) -> Result<usize, String> {
        self.locals
            .get(&id)
            .copied()
            .ok_or_else(|| format!("dangling local id {id}"))
    }

    pub fn block(&self, id: usize) -> Result<usize, String> {
        self.blocks
            .get(&id)
            .copied()
            .ok_or_else(|| format!("dangling block id {id}"))
    }
}

// ── MIR v2 encoders (full contract, fail-closed) ─────────────

pub fn canonical_place_v2(place: &crate::mir::Place, ids: &CanonicalMirIds) -> Result<String, String> {
    use crate::mir::{Place, Projection};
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

pub fn canonical_operand_v2(
    operand: &crate::mir::Operand,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use crate::mir::{Constant, Operand};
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

pub fn canonical_rvalue_v2(
    value: &crate::mir::Rvalue,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use crate::mir::{Rvalue, UnaryOp};
    let operand = |value: &crate::mir::Operand| canonical_operand_v2(value, semantic, ids);
    let place = |value: &crate::mir::Place| canonical_place_v2(value, ids);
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

pub fn canonical_terminator_v2(
    term: &crate::mir::Terminator,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    use crate::mir::{InlineAsmOperand, Terminator};
    let operand = |value: &crate::mir::Operand| canonical_operand_v2(value, semantic, ids);
    let place = |value: &crate::mir::Place| canonical_place_v2(value, ids);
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

pub fn canonical_function_v2(
    function: &MirFunction,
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
                crate::mir::Instruction::StorageLive(local) => {
                    format!("storage-live(local[{}])", ids.local(*local)?)
                }
                crate::mir::Instruction::StorageDead(local) => {
                    format!("storage-dead(local[{}])", ids.local(*local)?)
                }
                crate::mir::Instruction::Assign(place, value) => format!(
                    "assign({};{})",
                    canonical_place_v2(place, &ids)?,
                    canonical_rvalue_v2(value, semantic, &ids)?
                ),
                crate::mir::Instruction::Drop(place, id) => {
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

pub fn canonical_location_v2(
    location: crate::mir::Location,
    ids: &CanonicalMirIds,
) -> Result<String, String> {
    let block = ids.block(location.block)?;
    let statement = if location.statement == crate::mir::ORPHAN_SENTINEL {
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
pub fn canonical_ownership_v2(
    function: &MirFunction,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<Vec<String>, String> {
    use crate::mir::{DropRetireReason, Instruction, DROP_ID_UNASSIGNED, ORPHAN_BLOCK_SENTINEL};
    let mut result = Vec::new();
    let mut region_classes = HashMap::new();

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

    let mut emitted_drops = HashMap::new();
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

    let mut recorded_ids = HashSet::new();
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

pub fn canonical_function_metadata_v2(
    function: &MirFunction,
    semantic: &SemanticArena,
    ids: &CanonicalMirIds,
) -> Result<Vec<String>, String> {
    use crate::mir::CoroutineKind;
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
                crate::mir::MethodOrigin::Struct(name) => format!("struct:{name}"),
                crate::mir::MethodOrigin::TraitBound {
                    typevar_id,
                    trait_name,
                    method_name,
                } => format!(
                    "trait-bound:typevar={typevar_id};trait={trait_name};method={method_name}"
                ),
            };
            Ok::<String, String>(format!("method-origin:block[{block}]={origin}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    method_origins.sort();
    result.extend(method_origins);

    let mut layouts = Vec::new();
    for (type_id, fields) in &function.struct_layouts {
        let ty = canonical_type(TypeId(*type_id), semantic)?;
        let mut encoded = Vec::new();
        for (name, field_type) in fields {
            encoded.push(format!(
                "{name}:{}",
                canonical_type(TypeId(*field_type), semantic)?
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

/// The complete per-function observable contract: MIR body + metadata +
/// ownership evidence, all canonical and fail-closed.
pub fn canonical_function_complete_v2(
    function: &MirFunction,
    semantic: &SemanticArena,
) -> Result<Vec<String>, String> {
    let ids = CanonicalMirIds::new(function)?;
    let mut result = canonical_function_v2(function, semantic)?;
    result.extend(canonical_function_metadata_v2(function, semantic, &ids)?);
    result.extend(canonical_ownership_v2(function, semantic, &ids)?);
    Ok(result)
}

// ── Gate stats line (byte-identical to the shipping [GATE-STATS]) ──

/// Reproduces the EXACT payload of the shipping `[GATE-STATS]` emission
/// (`main.rs`, both gate sites). Keeping the format here lets the observable
/// contract be cross-checked byte-for-byte against the CLI's own stats line
/// (pre-registered threshold T2′). This is observability only.
pub fn gate_stats_line(report: &GateReport) -> String {
    format!(
        "borrows_checked={} uam_checked={} uam_unresolved={} false_move={} false_copy={} oga07={} moves_classified={} move_unresolved={} move_false_move={} move_false_copy={} borrows_classified={} borrow_unresolved={} borrow_false_record={} borrow_false_promise={} borrow_false_identity={} nll_checked={} nll_uncovered={} nll_violation={} drop_sites_checked={} drop_gap={} drop_violation={} dblfree_sites_checked={} dblfree_gap={} dblfree_violation={} dblfree_unanchored={} dblfree_unanchored_reasons={} deref_store_checked={} deref_store_violations={}",
        report.borrows_checked, report.uam_checked, report.uam_unresolved_count, report.false_move_count, report.false_copy_count, report.oga_07_count,
        report.moves_classified, report.move_unresolved_count, report.move_false_move_count, report.move_false_copy_count,
        report.borrows_classified, report.borrow_unresolved_count, report.borrow_false_record_count, report.borrow_false_promise_count, report.borrow_false_identity_count,
        report.nll_checked, report.nll_uncovered_count, report.nll_violation_count,
        report.drop_sites_checked, report.drop_gap_count, report.drop_violation_count,
        report.dblfree_sites_checked, report.dblfree_gap_count, report.dblfree_violation_count,
        report.dblfree_unanchored_count,
        report.dblfree_unanchored_reasons.iter().map(|(reason, count)| format!("{}:{}", reason, count)).collect::<Vec<_>>().join(","),
        report.deref_store_checked, report.deref_store_violations,
    )
}

// ── Observable contract (serializable) ───────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObservableObligation {
    pub code: String,
    pub name: String,
    pub status: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObservableFunction {
    pub name: String,
    pub index: usize,
    /// Canonical complete contract lines. Empty when `error` is set.
    pub lines: Vec<String>,
    /// Fail-closed encoding error, if any. Never silently skipped.
    pub error: Option<String>,
}

/// The full observable contract of ONE shipping route on ONE program, captured
/// at the authoritative gate point. Two `Observable`s (legacy + arena) are
/// compared by [`compare_observable`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Observable {
    pub version: u32,
    pub route: String,
    pub program: String,
    pub gate_verdict: String,
    pub gate_stats: String,
    pub obligations: Vec<ObservableObligation>,
    pub diagnostics: Vec<String>,
    pub functions: Vec<ObservableFunction>,
}

/// Build the observable contract from the SHIPPING gate report and MIR. Called
/// by the driver right after `OwnershipForward::evaluate`, behind the inert
/// `--dump-observable` flag. Pure observability: reads only, decides nothing.
pub fn observable_contract(
    route: &str,
    program: &str,
    report: &GateReport,
    functions: &[MirFunction],
    semantic: &SemanticArena,
) -> Observable {
    let gate_verdict = match report.verdict {
        GateVerdict::Accept => "Accept",
        GateVerdict::Reject => "Reject",
        GateVerdict::Unavailable => "Unavailable",
    }
    .to_string();

    let obligations = report
        .obligations
        .iter()
        .map(|o| ObservableObligation {
            code: o.code.to_string(),
            name: o.name.clone(),
            status: format!("{:?}", o.status),
            reason: o.reason.clone(),
        })
        .collect();

    let diagnostics = report.diagnostics.iter().map(|d| d.render()).collect();

    let functions = functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            let name = function
                .name
                .clone()
                .unwrap_or_else(|| "<unnamed>".to_string());
            match canonical_function_complete_v2(function, semantic) {
                Ok(lines) => ObservableFunction {
                    name,
                    index,
                    lines,
                    error: None,
                },
                Err(error) => ObservableFunction {
                    name,
                    index,
                    lines: Vec::new(),
                    error: Some(error),
                },
            }
        })
        .collect();

    Observable {
        version: 1,
        route: route.to_string(),
        program: program.to_string(),
        gate_verdict,
        gate_stats: gate_stats_line(report),
        obligations,
        diagnostics,
        functions,
    }
}

/// One section-level divergence between two routes' observable contracts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Divergence {
    pub section: String,
    pub detail: String,
}

/// Compare two observable contracts on the FULL contract (not counts). Every
/// difference is reported with its section so a reader can attribute it. An
/// encoding error on either side is itself a divergence (fail-closed is visible,
/// never hidden as equality).
pub fn compare_observable(old: &Observable, new: &Observable) -> Vec<Divergence> {
    let mut diffs = Vec::new();

    if old.gate_verdict != new.gate_verdict {
        diffs.push(Divergence {
            section: "gate-verdict".to_string(),
            detail: format!("legacy={} arena={}", old.gate_verdict, new.gate_verdict),
        });
    }
    if old.gate_stats != new.gate_stats {
        diffs.push(Divergence {
            section: "gate-stats".to_string(),
            detail: format!("legacy=[{}] arena=[{}]", old.gate_stats, new.gate_stats),
        });
    }
    if old.obligations != new.obligations {
        diffs.push(Divergence {
            section: "gate-obligations".to_string(),
            detail: format!(
                "legacy={} arena={}",
                old.obligations.len(),
                new.obligations.len()
            ),
        });
    }
    if old.diagnostics != new.diagnostics {
        diffs.push(Divergence {
            section: "gate-diagnostics".to_string(),
            detail: format!(
                "legacy={} arena={}",
                old.diagnostics.len(),
                new.diagnostics.len()
            ),
        });
    }

    // Function-set divergence by name (declaration order is captured by index).
    let old_names: Vec<&str> = old.functions.iter().map(|f| f.name.as_str()).collect();
    let new_names: Vec<&str> = new.functions.iter().map(|f| f.name.as_str()).collect();
    if old_names != new_names {
        diffs.push(Divergence {
            section: "function-set".to_string(),
            detail: format!("legacy={old_names:?} arena={new_names:?}"),
        });
    }

    // Per-function contract divergence, matched by name.
    for old_fn in &old.functions {
        if let Some(new_fn) = new.functions.iter().find(|f| f.name == old_fn.name) {
            if old_fn.error.is_some() || new_fn.error.is_some() {
                if old_fn.error != new_fn.error {
                    diffs.push(Divergence {
                        section: format!("fn:{}:encoding", old_fn.name),
                        detail: format!(
                            "legacy={:?} arena={:?}",
                            old_fn.error, new_fn.error
                        ),
                    });
                }
            }
            if old_fn.lines != new_fn.lines {
                // Report the first differing line plus the count, so the
                // divergence is attributable without dumping the whole body.
                let first = old_fn
                    .lines
                    .iter()
                    .zip(new_fn.lines.iter())
                    .position(|(a, b)| a != b);
                let detail = match first {
                    Some(i) => format!(
                        "line[{i}] legacy={:?} arena={:?} (legacy_lines={} arena_lines={})",
                        old_fn.lines[i],
                        new_fn.lines[i],
                        old_fn.lines.len(),
                        new_fn.lines.len()
                    ),
                    None => format!(
                        "length legacy={} arena={}",
                        old_fn.lines.len(),
                        new_fn.lines.len()
                    ),
                };
                diffs.push(Divergence {
                    section: format!("fn:{}:contract", old_fn.name),
                    detail,
                });
            }
        }
    }

    diffs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{Instruction, Place, DROP_ID_UNASSIGNED};

    /// A minimal owned MIR function fixture (entry block 0, one local, return).
    /// Built through the real `MirFunction::new()` constructor so every metadata
    /// field is initialized exactly as shipping initializes it.
    fn fixture() -> (MirFunction, SemanticArena) {
        let mut semantic = SemanticArena::new();
        let number = semantic.number_type();
        let mut function = MirFunction::new();
        function.name = Some("جمع".to_string());
        function.param_count = 0;
        function.locals.push(crate::mir::LocalDecl {
            ty: number,
            mutability: crate::mir::Mutability::Immutable,
            name: None,
        });
        function.return_type = Some(number);
        function.entry = 0;
        function.blocks.push(crate::mir::BasicBlock {
            id: 0,
            instructions: vec![],
            terminator: crate::mir::Terminator::Return { value: None },
        });
        (function, semantic)
    }

    /// Build an `Observable` directly from a fixture function. `observable_contract`
    /// itself is verified against a REAL shipping `GateReport` in the Slice 2 CLI
    /// oracle (`GateReport` has no public constructor — it is only produced by
    /// `OwnershipForward::evaluate`), so the unit layer tests the encoders,
    /// serialization, and comparison without fabricating a gate report.
    fn observable_from_fixture(route: &str) -> Observable {
        let (function, semantic) = fixture();
        let lines = canonical_function_complete_v2(&function, &semantic)
            .expect("fixture must encode");
        Observable {
            version: 1,
            route: route.to_string(),
            program: "fixture.sha".to_string(),
            gate_verdict: "Accept".to_string(),
            gate_stats: "borrows_checked=0".to_string(),
            obligations: vec![],
            diagnostics: vec![],
            functions: vec![ObservableFunction {
                name: "جمع".to_string(),
                index: 0,
                lines,
                error: None,
            }],
        }
    }

    #[test]
    fn complete_contract_encodes_a_minimal_function() {
        let (function, semantic) = fixture();
        let lines = canonical_function_complete_v2(&function, &semantic)
            .expect("minimal fixture must encode");
        assert!(lines.iter().any(|l| l.starts_with("params=")));
        assert!(lines.iter().any(|l| l == "block[0].terminator=return(void)"));
    }

    #[test]
    fn identity_normalization_rejects_dangling_entry() {
        let (mut function, semantic) = fixture();
        function.entry = usize::MAX - 1;
        assert!(canonical_function_complete_v2(&function, &semantic).is_err());
    }

    #[test]
    fn block_id_renumbering_is_not_a_false_difference() {
        let (function, semantic) = fixture();
        let baseline = canonical_function_v2(&function, &semantic).expect("baseline encodes");
        let mut renumbered = function.clone();
        renumbered.blocks[0].id += 40;
        renumbered.entry += 40;
        let after = canonical_function_v2(&renumbered, &semantic).expect("renumbered encodes");
        assert_eq!(baseline, after);
    }

    #[test]
    fn uncommitted_drop_fails_closed() {
        let (mut function, semantic) = fixture();
        function.blocks[0]
            .instructions
            .push(Instruction::Drop(Place::local_only(0), DROP_ID_UNASSIGNED));
        let ids = CanonicalMirIds::new(&function).expect("identities validate");
        assert!(canonical_ownership_v2(&function, &semantic, &ids).is_err());
    }

    #[test]
    fn observable_round_trips_through_json() {
        let obs = observable_from_fixture("legacy");
        let json = serde_json::to_string(&obs).expect("serialize");
        let back: Observable = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(obs, back);
        assert!(compare_observable(&obs, &back).is_empty());
    }

    #[test]
    fn compare_detects_verdict_and_contract_mutation() {
        let old = observable_from_fixture("legacy");
        let mut new = observable_from_fixture("arena");
        new.gate_verdict = "Reject".to_string();
        new.functions[0].lines.push("injected-line".to_string());
        let diffs = compare_observable(&old, &new);
        assert!(diffs.iter().any(|d| d.section == "gate-verdict"));
        assert!(diffs.iter().any(|d| d.section == "fn:جمع:contract"));
    }

    #[test]
    fn compare_reports_encoding_error_as_divergence() {
        let old = observable_from_fixture("legacy");
        let mut new = observable_from_fixture("arena");
        new.functions[0].error = Some("unsupported variant".to_string());
        new.functions[0].lines.clear();
        let diffs = compare_observable(&old, &new);
        assert!(diffs.iter().any(|d| d.section == "fn:جمع:encoding"));
        assert!(diffs.iter().any(|d| d.section == "fn:جمع:contract"));
    }
}