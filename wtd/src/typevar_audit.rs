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
        ShahinType::Function(params, ret) => {
            params.iter().map(count_typevars).sum::<usize>() + count_typevars(ret)
        }
        ShahinType::Future(inner) => count_typevars(inner),
        ShahinType::Array(inner, _) => count_typevars(inner),
        ShahinType::Pointer(inner) => count_typevars(inner),
        ShahinType::Ref(inner, _) => count_typevars(inner),
        ShahinType::Optional(inner) => count_typevars(inner),
        ShahinType::Struct(_, fields) => {
            fields.iter().map(|(_, t)| count_typevars(t)).sum()
        }
        ShahinType::Enum(_, variants) => {
            variants.iter().map(|v| {
                v.fields.iter().map(|(_, t)| count_typevars(t)).sum::<usize>()
            }).sum()
        }
        ShahinType::EnumVariant(_, _) => 0,
        ShahinType::Generic(_, args) => {
            args.iter().map(count_typevars).sum()
        }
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
        ShahinType::Function(params, ret) => {
            let mut ids = params.iter().flat_map(collect_typevar_ids).collect::<Vec<_>>();
            ids.extend(collect_typevar_ids(ret));
            ids
        }
        ShahinType::Future(inner) => collect_typevar_ids(inner),
        ShahinType::Array(inner, _) => collect_typevar_ids(inner),
        ShahinType::Pointer(inner) => collect_typevar_ids(inner),
        ShahinType::Ref(inner, _) => collect_typevar_ids(inner),
        ShahinType::Optional(inner) => collect_typevar_ids(inner),
        ShahinType::Struct(_, fields) => {
            fields.iter().flat_map(|(_, t)| collect_typevar_ids(t)).collect()
        }
        ShahinType::Enum(_, variants) => {
            variants.iter().flat_map(|v| {
                v.fields.iter().flat_map(|(_, t)| collect_typevar_ids(t)).collect::<Vec<_>>()
            }).collect()
        }
        ShahinType::EnumVariant(_, _) => vec![],
        ShahinType::Generic(_, args) => {
            args.iter().flat_map(collect_typevar_ids).collect()
        }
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
        eprintln!("=== TypeVar Audit: {} ===", self.stage);
        eprintln!("TypeVar Count: {}", self.typevar_count);
        if !self.typevar_ids.is_empty() {
            eprintln!("TypeVar IDs: {:?}", self.typevar_ids);
        }
        eprintln!("==============================");
    }
}

/// Validate INV-MD40: No unresolved TypeVar may reach LLVM IR generation
pub fn validate_inv_md40(stage: &str, typevar_count: usize) -> bool {
    if typevar_count > 0 {
        eprintln!("INV-MD40 VIOLATION: {} TypeVar(s) found at stage '{}'", typevar_count, stage);
        eprintln!("This violates the TypeVar Resolution invariant (INV-MD40)");
        return false;
    }
    true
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
