//! Runtime ABI Verification (P1)
//!
//! Single source of truth for Compiler ↔ Runtime ABI.
//! Validates consistency between semantic ownership signatures,
//! LLVM IR declarations, C runtime definitions, and name mappings.
//!
//! Invariants: INV-RT-01 through INV-RT-06

use crate::ownership::ParamOwnership;
use std::collections::{HashMap, HashSet};

pub const RUNTIME_ABI_VERSION: &str = "v1";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LlvmType {
    Void, I1, I32, I64, F32, F64, Ptr, Double,
}

impl LlvmType {
    pub fn as_str(&self) -> &'static str {
        match self {
            LlvmType::Void => "void",
            LlvmType::I1 => "i1",
            LlvmType::I32 => "i32",
            LlvmType::I64 => "i64",
            LlvmType::F32 => "float",
            LlvmType::F64 => "double",
            LlvmType::Ptr => "i8*",
            LlvmType::Double => "double",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeAbiSection {
    Print, Read, Memory, Array, Array2d, String, Dict, File, Time, Math, Random, Char, Bounds, Other,
}

#[derive(Debug, Clone)]
pub struct RuntimeAbiFunction {
    pub c_name: &'static str,
    pub llvm_decl: &'static str,
    pub arabic_names: Vec<&'static str>,
    pub sanitized_prefixes: Vec<&'static str>,
    pub param_types: Vec<LlvmType>,
    pub return_type: LlvmType,
    pub param_ownership: Vec<ParamOwnership>,
    pub mutates_state: bool,
    pub section: RuntimeAbiSection,
}

impl RuntimeAbiFunction {
    pub fn new(c_name: &'static str, llvm_decl: &'static str) -> Self {
        Self {
            c_name,
            llvm_decl,
            arabic_names: Vec::new(),
            sanitized_prefixes: Vec::new(),
            param_types: Vec::new(),
            return_type: LlvmType::Void,
            param_ownership: Vec::new(),
            mutates_state: false,
            section: RuntimeAbiSection::Other,
        }
    }

    pub fn with_arabic_names(mut self, names: Vec<&'static str>) -> Self {
        self.arabic_names = names;
        self
    }

    pub fn with_sanitized_prefixes(mut self, prefixes: Vec<&'static str>) -> Self {
        self.sanitized_prefixes = prefixes;
        self
    }

    pub fn with_param_types(mut self, types: Vec<LlvmType>) -> Self {
        self.param_types = types;
        self
    }

    pub fn with_return_type(mut self, ty: LlvmType) -> Self {
        self.return_type = ty;
        self
    }

    pub fn with_ownership(mut self, ownership: Vec<ParamOwnership>) -> Self {
        self.param_ownership = ownership;
        self
    }

    pub fn with_section(mut self, section: RuntimeAbiSection) -> Self {
        self.section = section;
        self
    }

    pub fn with_state_mutation(mut self, mutates: bool) -> Self {
        self.mutates_state = mutates;
        self
    }

    pub fn is_void(&self) -> bool {
        self.return_type == LlvmType::Void
    }

    pub fn param_count(&self) -> usize {
        self.param_types.len()
    }
}

pub struct RuntimeAbiRegistry {
    functions: HashMap<&'static str, RuntimeAbiFunction>,
    by_arabic: HashMap<&'static str, &'static str>,
    by_prefix: HashMap<&'static str, &'static str>,
}

impl RuntimeAbiRegistry {
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            by_arabic: HashMap::new(),
            by_prefix: HashMap::new(),
        }
    }

    pub fn register(&mut self, func: RuntimeAbiFunction) {
        let c_name = func.c_name;
        self.functions.insert(c_name, func.clone());
        for arabic in &func.arabic_names {
            self.by_arabic.insert(*arabic, c_name);
        }
        for prefix in &func.sanitized_prefixes {
            self.by_prefix.insert(*prefix, c_name);
        }
    }

    pub fn get(&self, c_name: &str) -> Option<&RuntimeAbiFunction> {
        self.functions.get(c_name)
    }

    pub fn get_by_arabic(&self, arabic: &str) -> Option<&RuntimeAbiFunction> {
        self.by_arabic.get(arabic).and_then(|c| self.functions.get(c))
    }

    pub fn get_by_prefix(&self, prefix: &str) -> Option<&RuntimeAbiFunction> {
        self.by_prefix.get(prefix).and_then(|c| self.functions.get(c))
    }

    pub fn all_functions(&self) -> impl Iterator<Item = &RuntimeAbiFunction> {
        self.functions.values()
    }

    pub fn len(&self) -> usize {
        self.functions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    pub fn by_section(&self, section: RuntimeAbiSection) -> Vec<&RuntimeAbiFunction> {
        self.functions.values().filter(|f| f.section == section).collect()
    }

    pub fn verify_all(&self) -> Vec<String> {
        let mut errors = Vec::new();

        for func in self.functions.values() {
            if func.llvm_decl.is_empty() {
                errors.push(format!(
                    "INV-RT-01 VIOLATION: {} has empty LLVM declaration",
                    func.c_name
                ));
            }
            if func.param_types.len() != func.param_ownership.len() {
                errors.push(format!(
                    "INV-RT-02 VIOLATION: {} has {} params but {} ownership entries",
                    func.c_name,
                    func.param_types.len(),
                    func.param_ownership.len()
                ));
            }
        }

        let mut arabic_counts: HashMap<&str, usize> = HashMap::new();
        for func in self.functions.values() {
            for name in &func.arabic_names {
                *arabic_counts.entry(*name).or_insert(0) += 1;
            }
        }
        for (name, count) in arabic_counts {
            if count > 1 {
                errors.push(format!(
                    "INV-RT-03 VIOLATION: Arabic name '{}' registered to {} functions",
                    name, count
                ));
            }
        }

        let mut prefix_counts: HashMap<&str, usize> = HashMap::new();
        for func in self.functions.values() {
            for prefix in &func.sanitized_prefixes {
                *prefix_counts.entry(*prefix).or_insert(0) += 1;
            }
        }
        for (prefix, count) in prefix_counts {
            if count > 1 {
                errors.push(format!(
                    "INV-RT-04 VIOLATION: Sanitized prefix '{}' registered to {} functions",
                    prefix, count
                ));
            }
        }

        errors
    }
}

impl Default for RuntimeAbiRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RuntimeAbiVerifier<'a> {
    registry: &'a RuntimeAbiRegistry,
}

impl<'a> RuntimeAbiVerifier<'a> {
    pub fn new(registry: &'a RuntimeAbiRegistry) -> Self {
        Self { registry }
    }

    pub fn verify_ir_declarations(&self, ir_lines: &[String]) -> Vec<String> {
        let mut errors = Vec::new();
        let mut declared_functions: HashSet<&str> = HashSet::new();

        for line in ir_lines {
            if line.starts_with("declare ") || line.starts_with("define ") {
                if let Some(name_start) = line.rfind('@') {
                    let rest = &line[name_start + 1..];
                    if let Some(paren) = rest.find('(') {
                        let func_name = &rest[..paren];
                        declared_functions.insert(func_name);
                    }
                }
            }
        }

        for func in self.registry.all_functions() {
            if let Some(name_start) = func.llvm_decl.rfind('@') {
                let rest = &func.llvm_decl[name_start + 1..];
                if let Some(paren) = rest.find('(') {
                    let decl_name = &rest[..paren];
                    if !declared_functions.contains(decl_name) {
                        errors.push(format!(
                            "INV-RT-05 VIOLATION: Runtime function '{}' is in registry but not declared in IR",
                            decl_name
                        ));
                    }
                }
            }
        }

        errors
    }

    pub fn verify_extern_declarations(
        &self,
        extern_decls: &[(String, Vec<String>, String)],
    ) -> Vec<String> {
        let mut errors = Vec::new();

        for (name, params, ret) in extern_decls {
            if let Some(func) = self.registry.get_by_arabic(name.as_str()) {
                if params.len() != func.param_count() {
                    errors.push(format!(
                        "INV-RT-06 VIOLATION: extern '{}' has {} params but runtime expects {}",
                        name,
                        params.len(),
                        func.param_count()
                    ));
                }
            } else if let Some(func) = self.registry.get(name.as_str()) {
                if params.len() != func.param_count() {
                    errors.push(format!(
                        "INV-RT-06 VIOLATION: extern '{}' has {} params but runtime expects {}",
                        name,
                        params.len(),
                        func.param_count()
                    ));
                }
            }
        }

        errors
    }

    pub fn verify_abi_version(&self, runtime_version: &str) -> Vec<String> {
        let mut errors = Vec::new();
        if runtime_version != RUNTIME_ABI_VERSION {
            errors.push(format!(
                "INV-RT-07 VIOLATION: Runtime ABI version mismatch: compiler expects '{}', runtime provides '{}'",
                RUNTIME_ABI_VERSION, runtime_version
            ));
        }
        errors
    }

    pub fn generate_report(&self) -> String {
        let mut report = String::new();
        report.push_str("=== Runtime ABI Verification Report ===\n\n");

        let sections = [
            (RuntimeAbiSection::Print, "Print"),
            (RuntimeAbiSection::Read, "Read"),
            (RuntimeAbiSection::Memory, "Memory"),
            (RuntimeAbiSection::Array, "Array"),
            (RuntimeAbiSection::Array2d, "Array2D"),
            (RuntimeAbiSection::String, "String"),
            (RuntimeAbiSection::Dict, "Dict"),
            (RuntimeAbiSection::File, "File"),
            (RuntimeAbiSection::Time, "Time"),
            (RuntimeAbiSection::Math, "Math"),
            (RuntimeAbiSection::Random, "Random"),
            (RuntimeAbiSection::Char, "Char"),
            (RuntimeAbiSection::Bounds, "Bounds"),
            (RuntimeAbiSection::Other, "Other"),
        ];

        for (section, label) in &sections {
            let funcs = self.registry.by_section(*section);
            if !funcs.is_empty() {
                report.push_str(&format!("--- {} ---\n", label));
                for func in funcs {
                    report.push_str(&format!(
                        "  {} -> {} ({} params, return: {})\n",
                        func.c_name,
                        func.llvm_decl,
                        func.param_count(),
                        func.return_type.as_str()
                    ));
                }
                report.push_str("\n");
            }
        }

        report.push_str(&format!("Total registered runtime functions: {}\n", self.registry.len()));
        report
    }
}

pub fn create_default_registry() -> RuntimeAbiRegistry {
    let mut registry = RuntimeAbiRegistry::new();

    registry.register(
        RuntimeAbiFunction::new("print_i64", "declare void @print_i64(i64)")
            .with_arabic_names(vec!["اطبع_عدد"])
            .with_sanitized_prefixes(vec!["w_x627x637x628x639"])
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Print),
    );
    registry.register(
        RuntimeAbiFunction::new("print_double", "declare void @print_double(double)")
            .with_arabic_names(vec!["اطبع_عشري"])
            .with_sanitized_prefixes(vec!["w_x627x637x628x639_x639x62fx64fx62f"])
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Print),
    );
    registry.register(
        RuntimeAbiFunction::new("print_str", "declare void @print_str(i8*)")
            .with_arabic_names(vec!["اطبع_نص"])
            .with_sanitized_prefixes(vec!["w_x637x628x627x639x647"])
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Print),
    );

    registry.register(
        RuntimeAbiFunction::new("read_i64", "declare i64 @read_i64()")
            .with_arabic_names(vec!["ادخل"])
            .with_sanitized_prefixes(vec!["w_x642x631x623"])
            .with_param_types(vec![])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Read),
    );
    registry.register(
        RuntimeAbiFunction::new("read_double", "declare double @read_double()")
            .with_param_types(vec![])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Read),
    );
    registry.register(
        RuntimeAbiFunction::new("read_str", "declare i8* @read_str()")
            .with_param_types(vec![])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Read),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_malloc", "declare i8* @shahin_malloc(i64)")
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Memory),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_free", "declare void @shahin_free(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Move])
            .with_section(RuntimeAbiSection::Memory),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_copy_memory", "declare void @shahin_copy_memory(i8*, i8*, i64)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr, LlvmType::I64])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Memory),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_strdup", "declare i8* @shahin_strdup(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Memory),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_array_new", "declare i8* @shahin_array_new(i64)")
            .with_arabic_names(vec!["\u{0645}\u{0635}\u{0641}\u{0648}\u{0641}\u{0629}_\u{062c}\u{062f}\u{064a}\u{062f}\u{0629}", "\u{0645}\u{0635}\u{0641}\u{0648}\u{0641}\u{0647}_\u{062c}\u{062f}\u{064a}\u{062f}\u{0647}"])
            .with_sanitized_prefixes(vec!["w_x645x635x641x648x641x647_x62cx62fx64ax62f"])
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Array),
    );
    // E0.3.6 ABI-GOLDEN-DRIFT: register the canonical B.2 typed array ABI.
    // These are the functions the arena lowering (arena_to_mir B.2.2/B.2.3)
    // and mir_to_ir declarations actually emit; runtime.c implements them
    // directly (`shahin_array_new_typed` at runtime.c, `shahin_array_new`
    // remains as a thin compatibility wrapper delegating to the typed form).
    registry.register(
        RuntimeAbiFunction::new(
            "shahin_array_new_typed",
            "declare i8* @shahin_array_new_typed(i64, i64)",
        )
        .with_param_types(vec![LlvmType::I64, LlvmType::I64])
        .with_return_type(LlvmType::Ptr)
        .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
        .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new(
            "shahin_array_copy_out",
            "declare void @shahin_array_copy_out(i8*, i64, i8*, i64)",
        )
        .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::Ptr, LlvmType::I64])
        .with_return_type(LlvmType::Void)
        .with_ownership(vec![
            ParamOwnership::Borrow,
            ParamOwnership::Copy,
            ParamOwnership::Borrow,
            ParamOwnership::Copy,
        ])
        .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new(
            "shahin_array_copy_in",
            "declare void @shahin_array_copy_in(i8*, i64, i8*, i64)",
        )
        .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::Ptr, LlvmType::I64])
        .with_return_type(LlvmType::Void)
        .with_ownership(vec![
            ParamOwnership::Borrow,
            ParamOwnership::Copy,
            ParamOwnership::Borrow,
            ParamOwnership::Copy,
        ])
        .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new(
            "shahin_array_push_copy",
            "declare i8* @shahin_array_push_copy(i8*, i8*, i64)",
        )
        .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr, LlvmType::I64])
        .with_return_type(LlvmType::Ptr)
        .with_ownership(vec![
            ParamOwnership::Borrow,
            ParamOwnership::Borrow,
            ParamOwnership::Copy,
        ])
        .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new(
            "shahin_array_element_ptr",
            "declare i8* @shahin_array_element_ptr(i8*, i64)",
        )
        .with_param_types(vec![LlvmType::Ptr, LlvmType::I64])
        .with_return_type(LlvmType::Ptr)
        .with_ownership(vec![ParamOwnership::Borrow, ParamOwnership::Copy])
        .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array_get", "declare i8* @shahin_array_get(i8*, i64)")
            .with_arabic_names(vec!["مصفوفه_احصل", "مصفوفة_احصل"])
            .with_sanitized_prefixes(vec!["w_x645x635x641x648x641x647_x627x636x641"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Borrow, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array_set", "declare void @shahin_array_set(i8*, i64, i8*)")
            .with_arabic_names(vec!["مصفوفه_عين", "مصفوفة_عين"])
            .with_sanitized_prefixes(vec!["w_x645x635x641x648x641x647_x639x649x646"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::MutBorrow, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array_length", "declare i64 @shahin_array_length(i8*)")
            .with_arabic_names(vec!["مصفوفه_طول", "مصفوفة_طول"])
            .with_sanitized_prefixes(vec!["w_x645x635x641x648x641x647_x637x648x644"])
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Borrow])
            .with_section(RuntimeAbiSection::Array),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array_push", "declare i8* @shahin_array_push(i8*, i8*)")
            .with_arabic_names(vec!["مصفوفه_اضف", "مصفوفة_اضف"])
            .with_sanitized_prefixes(vec!["w_x645x635x641x648x641x647_x62bx646x634x635x62fx62ax633x62fx647"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::MutBorrow, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::Array),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_new", "declare i8* @shahin_array2d_new(i64, i64)")
            .with_param_types(vec![LlvmType::I64, LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Array2d),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_get", "declare i64 @shahin_array2d_get(i8*, i64, i64)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::I64])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Borrow, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Array2d),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_set", "declare i64 @shahin_array2d_set(i8*, i64, i64, i64)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::I64, LlvmType::I64])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::MutBorrow, ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::Array2d),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_rows", "declare i64 @shahin_array2d_rows(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Borrow])
            .with_section(RuntimeAbiSection::Array2d),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_cols", "declare i64 @shahin_array2d_cols(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Borrow])
            .with_section(RuntimeAbiSection::Array2d),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_array2d_free", "declare void @shahin_array2d_free(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Move])
            .with_section(RuntimeAbiSection::Array2d),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_strlen", "declare i64 @shahin_strlen(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_substring", "declare i8* @shahin_string_substring(i8*, i64, i64)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64, LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_concat", "declare i8* @shahin_string_concat(i8*, i8*)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_empty", "declare i64 @shahin_string_empty(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_find", "declare i64 @shahin_string_find(i8*, i8*)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_replace", "declare i8* @shahin_string_replace(i8*, i8*, i8*)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_string_to_number", "declare i64 @shahin_string_to_number(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_number_to_string", "declare i8* @shahin_number_to_string(i64)")
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::String),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_dict_new", "declare i8* @shahin_dict_new()")
            .with_arabic_names(vec!["قاموس_جديد"])
            .with_sanitized_prefixes(vec!["w_x642x627x626x645x647_x62cx62fx64ax62f"])
            .with_param_types(vec![])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Dict),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_dict_add", "declare void @shahin_dict_add(i8*, i8*, i8*)")
            .with_arabic_names(vec!["قاموس_اضف"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::MutBorrow, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::Dict),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_dict_get", "declare i8* @shahin_dict_get(i8*, i8*)")
            .with_arabic_names(vec!["قاموس_احصل"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Borrow, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Dict),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_dict_contains", "declare i1 @shahin_dict_contains(i8*, i8*)")
            .with_arabic_names(vec!["قاموس_يحتوي"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::I1)
            .with_ownership(vec![ParamOwnership::Borrow, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Dict),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_dict_delete", "declare void @shahin_dict_delete(i8*, i8*)")
            .with_arabic_names(vec!["قاموس_احذف"])
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::MutBorrow, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::Dict),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_dict_count", "declare i64 @shahin_dict_count(i8*)")
            .with_arabic_names(vec!["قاموس_عدد"])
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Borrow])
            .with_section(RuntimeAbiSection::Dict),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_file_write", "declare i64 @shahin_file_write(i8*, i8*)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_state_mutation(true)
            .with_section(RuntimeAbiSection::File),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_file_read", "declare i8* @shahin_file_read(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::File),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_file_exists", "declare i64 @shahin_file_exists(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::File),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_get_time", "declare i64 @shahin_get_time()")
            .with_param_types(vec![])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Time),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_get_time_ms", "declare i64 @shahin_get_time_ms()")
            .with_param_types(vec![])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Time),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_time_sleep", "declare void @shahin_time_sleep(i64)")
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Time),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_math_sin", "declare double @shahin_math_sin(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_cos", "declare double @shahin_math_cos(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_tan", "declare double @shahin_math_tan(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_sqrt", "declare double @shahin_math_sqrt(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_abs", "declare double @shahin_math_abs(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_pow", "declare double @shahin_math_pow(double, double)")
            .with_param_types(vec![LlvmType::F64, LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_round", "declare double @shahin_math_round(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_floor", "declare double @shahin_math_floor(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_math_ceil", "declare double @shahin_math_ceil(double)")
            .with_param_types(vec![LlvmType::F64])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Math),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_random_seed", "declare void @shahin_random_seed(i64)")
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Random),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_random_float", "declare double @shahin_random_float()")
            .with_param_types(vec![])
            .with_return_type(LlvmType::Double)
            .with_ownership(vec![])
            .with_section(RuntimeAbiSection::Random),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_random_int", "declare i64 @shahin_random_int(i64, i64)")
            .with_param_types(vec![LlvmType::I64, LlvmType::I64])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Random),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_char_at", "declare i64 @shahin_char_at(i8*, i64)")
            .with_param_types(vec![LlvmType::Ptr, LlvmType::I64])
            .with_return_type(LlvmType::I64)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Char),
    );
    registry.register(
        RuntimeAbiFunction::new("shahin_char_to_string", "declare i8* @shahin_char_to_string(i64)")
            .with_param_types(vec![LlvmType::I64])
            .with_return_type(LlvmType::Ptr)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Char),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_bounds_check", "declare void @shahin_bounds_check(i64, i64, i8*)")
            .with_param_types(vec![LlvmType::I64, LlvmType::I64, LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Bounds),
    );

    registry.register(
        RuntimeAbiFunction::new("shahin_show_error", "declare void @shahin_show_error(i8*)")
            .with_param_types(vec![LlvmType::Ptr])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Other),
    );
    registry.register(
        RuntimeAbiFunction::new("exit", "declare void @exit(i32)")
            .with_param_types(vec![LlvmType::I32])
            .with_return_type(LlvmType::Void)
            .with_ownership(vec![ParamOwnership::Copy])
            .with_section(RuntimeAbiSection::Other),
    );

    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_registry_creation() {
        let registry = create_default_registry();
        assert!(!registry.is_empty());
        assert!(registry.get("shahin_array_set").is_some());
        assert!(registry.get("print_i64").is_some());
    }

    #[test]
    fn test_registry_verify() {
        let registry = create_default_registry();
        let errors = registry.verify_all();
        assert!(errors.is_empty(), "Registry verification failed: {:?}", errors);
    }

    #[test]
    fn test_verifier_ir_declarations() {
        let registry = create_default_registry();
        let verifier = RuntimeAbiVerifier::new(&registry);
        let ir_lines = vec![
            "declare void @print_i64(i64)".to_string(),
            "declare void @shahin_array_set(i8*, i64, i8*)".to_string(),
            "declare i8* @shahin_array_new(i64)".to_string(),
            "declare i8* @shahin_array_new_typed(i64, i64)".to_string(),
            "declare void @shahin_array_copy_out(i8*, i64, i8*, i64)".to_string(),
            "declare void @shahin_array_copy_in(i8*, i64, i8*, i64)".to_string(),
            "declare i8* @shahin_array_push_copy(i8*, i8*, i64)".to_string(),
            "declare i8* @shahin_array_element_ptr(i8*, i64)".to_string(),
            "declare i8* @shahin_array_get(i8*, i64)".to_string(),
            "declare i64 @shahin_array_length(i8*)".to_string(),
            "declare i8* @shahin_array_push(i8*, i8*)".to_string(),
            "declare i8* @shahin_array2d_new(i64, i64)".to_string(),
            "declare i64 @shahin_array2d_get(i8*, i64, i64)".to_string(),
            "declare i64 @shahin_array2d_set(i8*, i64, i64, i64)".to_string(),
            "declare i64 @shahin_array2d_rows(i8*)".to_string(),
            "declare i64 @shahin_array2d_cols(i8*)".to_string(),
            "declare void @shahin_array2d_free(i8*)".to_string(),
            "declare i64 @shahin_strlen(i8*)".to_string(),
            "declare i8* @shahin_string_substring(i8*, i64, i64)".to_string(),
            "declare i8* @shahin_string_concat(i8*, i8*)".to_string(),
            "declare i64 @shahin_string_empty(i8*)".to_string(),
            "declare i64 @shahin_string_find(i8*, i8*)".to_string(),
            "declare i8* @shahin_string_replace(i8*, i8*, i8*)".to_string(),
            "declare i64 @shahin_string_to_number(i8*)".to_string(),
            "declare i8* @shahin_number_to_string(i64)".to_string(),
            "declare i8* @shahin_dict_new()".to_string(),
            "declare void @shahin_dict_add(i8*, i8*, i8*)".to_string(),
            "declare i8* @shahin_dict_get(i8*, i8*)".to_string(),
            "declare i1 @shahin_dict_contains(i8*, i8*)".to_string(),
            "declare void @shahin_dict_delete(i8*, i8*)".to_string(),
            "declare i64 @shahin_dict_count(i8*)".to_string(),
            "declare i64 @shahin_file_write(i8*, i8*)".to_string(),
            "declare i8* @shahin_file_read(i8*)".to_string(),
            "declare i64 @shahin_file_exists(i8*)".to_string(),
            "declare i64 @shahin_get_time()".to_string(),
            "declare i64 @shahin_get_time_ms()".to_string(),
            "declare void @shahin_time_sleep(i64)".to_string(),
            "declare double @shahin_math_sin(double)".to_string(),
            "declare double @shahin_math_cos(double)".to_string(),
            "declare double @shahin_math_tan(double)".to_string(),
            "declare double @shahin_math_sqrt(double)".to_string(),
            "declare double @shahin_math_abs(double)".to_string(),
            "declare double @shahin_math_pow(double, double)".to_string(),
            "declare double @shahin_math_round(double)".to_string(),
            "declare double @shahin_math_floor(double)".to_string(),
            "declare double @shahin_math_ceil(double)".to_string(),
            "declare void @shahin_random_seed(i64)".to_string(),
            "declare double @shahin_random_float()".to_string(),
            "declare i64 @shahin_random_int(i64, i64)".to_string(),
            "declare i64 @shahin_char_at(i8*, i64)".to_string(),
            "declare i8* @shahin_char_to_string(i64)".to_string(),
            "declare void @shahin_bounds_check(i64, i64, i8*)".to_string(),
            "declare void @shahin_show_error(i8*)".to_string(),
            "declare void @exit(i32)".to_string(),
            "declare i64 @read_i64()".to_string(),
            "declare double @read_double()".to_string(),
            "declare i8* @read_str()".to_string(),
            "declare void @print_double(double)".to_string(),
            "declare void @print_str(i8*)".to_string(),
            "declare i8* @shahin_malloc(i64)".to_string(),
            "declare void @shahin_free(i8*)".to_string(),
            "declare void @shahin_copy_memory(i8*, i8*, i64)".to_string(),
            "declare i8* @shahin_strdup(i8*)".to_string(),
        ];
        let errors = verifier.verify_ir_declarations(&ir_lines);
        assert!(errors.is_empty(), "IR verification failed: {:?}", errors);
    }

    #[test]
    fn test_verifier_extern_declarations() {
        let registry = create_default_registry();
        let verifier = RuntimeAbiVerifier::new(&registry);
        let extern_decls = vec![
            ("مصفوفة_عين".to_string(), vec!["&مصفوفة".to_string(), "عدد".to_string(), "عدد".to_string()], "فارغ".to_string()),
        ];
        let errors = verifier.verify_extern_declarations(&extern_decls);
        assert!(errors.is_empty(), "Extern verification failed: {:?}", errors);
    }

    #[test]
    fn test_array_set_signature() {
        let registry = create_default_registry();
        let func = registry.get("shahin_array_set").unwrap();
        assert_eq!(func.param_count(), 3);
        assert!(func.is_void());
        assert!(func.mutates_state);
        assert_eq!(func.param_ownership[0], ParamOwnership::MutBorrow);
    }
}
