//! TypeVar Flow Audit
//!
//! This module provides utilities to count and track TypeVars across compiler stages.
//! Used to validate INV-MD40: No unresolved TypeVar may reach LLVM IR generation.

use crate::semantic::ShahinType;

/// Count TypeVars in a ShahinType tree
pub fn count_typevars(ty: &ShahinType) -> usize {
    match ty {
        ShahinType::TypeVar(_) => 1,
        ShahinType::Void => 0,
        ShahinType::Boolean => 0,
        ShahinType::Char => 0,
        ShahinType::Byte => 0,
        ShahinType::Number => 0,
        ShahinType::Int32 => 0,
        ShahinType::Int64 => 0,
        ShahinType::Float => 0,
        ShahinType::Float32 => 0,
        ShahinType::Float64 => 0,
        ShahinType::Str => 0,
        ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
            params.iter().map(count_typevars).sum::<usize>() + count_typevars(ret)
        }
        ShahinType::Future(inner) => count_typevars(inner),
        ShahinType::Array(inner, _) => count_typevars(inner),
        ShahinType::Pointer(inner) => count_typevars(inner),
        ShahinType::Ref(inner, _) => count_typevars(inner),
        ShahinType::Optional(inner) => count_typevars(inner),
        ShahinType::Struct(_, fields) => fields.iter().map(|(_, t)| count_typevars(t)).sum(),
        ShahinType::Enum(_, variants) => variants
            .iter()
            .map(|v| {
                v.fields
                    .iter()
                    .map(|(_, t)| count_typevars(t))
                    .sum::<usize>()
            })
            .sum(),
        ShahinType::EnumVariant(_, _) => 0,
        ShahinType::Generic(_, args) => args.iter().map(count_typevars).sum(),
        ShahinType::Region(inner) => count_typevars(inner),
        ShahinType::TraitObject(_) => 0,
        ShahinType::Send => 0,
        ShahinType::Sync => 0,
        ShahinType::Unknown => 0,
    }
}

/// Collect all TypeVar IDs from a ShahinType tree
pub fn collect_typevar_ids(ty: &ShahinType) -> Vec<usize> {
    match ty {
        ShahinType::TypeVar(id) => vec![*id],
        ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
            let mut ids = params
                .iter()
                .flat_map(collect_typevar_ids)
                .collect::<Vec<_>>();
            ids.extend(collect_typevar_ids(ret));
            ids
        }
        ShahinType::Future(inner) => collect_typevar_ids(inner),
        ShahinType::Array(inner, _) => collect_typevar_ids(inner),
        ShahinType::Pointer(inner) => collect_typevar_ids(inner),
        ShahinType::Ref(inner, _) => collect_typevar_ids(inner),
        ShahinType::Optional(inner) => collect_typevar_ids(inner),
        ShahinType::Struct(_, fields) => fields
            .iter()
            .flat_map(|(_, t)| collect_typevar_ids(t))
            .collect(),
        ShahinType::Enum(_, variants) => variants
            .iter()
            .flat_map(|v| {
                v.fields
                    .iter()
                    .flat_map(|(_, t)| collect_typevar_ids(t))
                    .collect::<Vec<_>>()
            })
            .collect(),
        ShahinType::EnumVariant(_, _) => vec![],
        ShahinType::Generic(_, args) => args.iter().flat_map(collect_typevar_ids).collect(),
        ShahinType::Region(inner) => collect_typevar_ids(inner),
        ShahinType::TraitObject(_) => vec![],
        ShahinType::Send => vec![],
        ShahinType::Sync => vec![],
        ShahinType::Unknown => vec![],
        _ => vec![],
    }
}

/// TypeVar Flow Audit Result
#[derive(Debug, Clone)]
pub struct TypeVarAuditResult {
    pub stage: String,
    pub typevar_count: usize,
    pub typevar_ids: Vec<usize>,
}

impl TypeVarAuditResult {
    pub fn new(stage: String, ty: &ShahinType) -> Self {
        let typevar_count = count_typevars(ty);
        let typevar_ids = collect_typevar_ids(ty);
        Self {
            stage,
            typevar_count,
            typevar_ids,
        }
    }

    pub fn log(&self) {
        // E0.3.4: Debug tracing removed — log() is now a no-op.
        // TypeVar audit data is still available via struct fields for programmatic use.
    }
}

/// Validate INV-MD40: No unresolved TypeVar may reach LLVM IR generation
pub fn validate_inv_md40(stage: &str, typevar_count: usize) -> bool {
    if typevar_count > 0 {
        eprintln!(
            "INV-MD40 VIOLATION: {} TypeVar(s) found at stage '{}'",
            typevar_count, stage
        );
        eprintln!("This violates the TypeVar Resolution invariant (INV-MD40)");
        return false;
    }
    true
}

pub fn scan_mir_typevars(
    functions: &[crate::mir::MirFunction],
    sem: &crate::semantic_arena::SemanticArena,
) -> usize {
    scan_mir_typevars_detailed(functions, sem)
        .iter()
        .map(|leak| leak.typevar_count)
        .sum()
}

/// A single unresolved-TypeVar occurrence site found in MIR (E0.3.1 diagnostics).
#[derive(Debug, Clone)]
pub struct TypeVarLeak {
    /// Mangled IR name of the function containing the leak, if known.
    pub function: Option<String>,
    /// Human-readable location (local index or instruction position).
    pub location: String,
    pub typevar_count: usize,
    pub typevar_ids: Vec<usize>,
}

/// Like [`scan_mir_typevars`], but reports WHERE each unresolved TypeVar lives.
pub fn scan_mir_typevars_detailed(
    functions: &[crate::mir::MirFunction],
    sem: &crate::semantic_arena::SemanticArena,
) -> Vec<TypeVarLeak> {
    use crate::mir::{Instruction, Operand, Rvalue, Terminator};

    let mut leaks: Vec<TypeVarLeak> = Vec::new();

    let mut push =
        |function: Option<String>, location: String, ty: crate::type_id::CompilerTypeId| {
            if let Some(shahin_ty) = sem.type_id_to_shahin_type_opt(ty) {
                let n = count_typevars(&shahin_ty);
                if n > 0 {
                    leaks.push(TypeVarLeak {
                        function,
                        location,
                        typevar_count: n,
                        typevar_ids: collect_typevar_ids(&shahin_ty),
                    });
                }
            }
        };

    for func in functions {
        let fname = func.name.clone();
        for (i, local) in func.locals.iter().enumerate() {
            push(fname.clone(), format!("local #{}", i), local.ty);
        }

        for block in &func.blocks {
            for instr in &block.instructions {
                if let Instruction::Assign(_, rvalue) = instr {
                    let loc = |what: &str| format!("bb{} {}", block.id, what);
                    match rvalue {
                        Rvalue::Use(ty, _) => push(fname.clone(), loc("Use"), *ty),
                        Rvalue::Borrow(ty, _, _) => push(fname.clone(), loc("Borrow"), *ty),
                        Rvalue::UnaryOp(ty, _, _) => push(fname.clone(), loc("UnaryOp"), *ty),
                        Rvalue::BinaryOp(ty, _, _, _) => push(fname.clone(), loc("BinaryOp"), *ty),
                        Rvalue::Cast(ty, _, _) => push(fname.clone(), loc("Cast"), *ty),
                        Rvalue::Dereference(ty, _) => push(fname.clone(), loc("Dereference"), *ty),
                        Rvalue::FieldAccess { result_ty, .. } => {
                            push(fname.clone(), loc("FieldAccess"), *result_ty)
                        }
                        Rvalue::StructConstruct { result_ty, .. } => {
                            push(fname.clone(), loc("StructConstruct"), *result_ty)
                        }
                        Rvalue::VirtualCall { result_ty, .. } => {
                            push(fname.clone(), loc("VirtualCall"), *result_ty)
                        }
                        _ => {}
                    }
                }
            }

            let tloc = |what: &str| format!("bb{} terminator {}", block.id, what);
            match &block.terminator {
                Terminator::Return { value: Some(op) } => {
                    if let Operand::Constant(ty, _) | Operand::Copy(ty, _) | Operand::Move(ty, _) =
                        op
                    {
                        push(fname.clone(), tloc("Return"), *ty);
                    }
                }
                Terminator::Call { args, .. } => {
                    for arg in args {
                        if let Operand::Constant(ty, _)
                        | Operand::Copy(ty, _)
                        | Operand::Move(ty, _) = arg
                        {
                            push(fname.clone(), tloc("Call arg"), *ty);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    leaks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_count_typevars_simple() {
        let ty = ShahinType::TypeVar(0);
        assert_eq!(count_typevars(&ty), 1);
    }

    #[test]
    fn test_count_typevars_struct() {
        let ty = ShahinType::Struct(
            "Box".to_string(),
            vec![("value".to_string(), ShahinType::TypeVar(0))],
        );
        assert_eq!(count_typevars(&ty), 1);
    }

    #[test]
    fn test_count_typevars_function() {
        let ty = ShahinType::Function(
            vec![ShahinType::TypeVar(0)],
            Box::new(ShahinType::TypeVar(1)),
        );
        assert_eq!(count_typevars(&ty), 2);
    }

    #[test]
    fn test_count_typevars_concrete() {
        let ty = ShahinType::Number;
        assert_eq!(count_typevars(&ty), 0);
    }

    #[test]
    fn test_collect_typevar_ids() {
        let ty = ShahinType::Struct(
            "Box".to_string(),
            vec![
                ("value".to_string(), ShahinType::TypeVar(0)),
                ("other".to_string(), ShahinType::TypeVar(1)),
            ],
        );
        let ids = collect_typevar_ids(&ty);
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&0));
        assert!(ids.contains(&1));
    }
}
